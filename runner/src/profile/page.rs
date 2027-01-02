//! `profile.md`: the same for people, short.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use super::Results;
use super::json::level;
use super::line::{clean, plural};
use super::standing::{self, Standing, at, what};
use super::view::{self, settings_fault};
use crate::engine::answer::{Claim, Finding, Gap, Outcome, Reason};
use crate::measures::{Catalog, Crossing, Judged, Level, Row, architecture};
use crate::walk::path_text;

/// The most lines of the page.
const MOST: usize = 200;

/// The most lines for what got worse, for what can be worse, for unknown reasons and for the reasons of unread files. All of them, the
/// headings and one line for each of the 35 areas leave room for more than 60 values.
const WORSE: usize = 40;
const OPEN: usize = 10;
/// The most findings of one place.
const PARTS: usize = 9;
/// The most lines that one of them names.
const LINES: usize = 10;
const REASONS: usize = 10;
const FILES: usize = 10;
/// The most files that one reason names.
const NAMES: usize = 3;

/// The most characters of one cell or text.
const CELL: usize = 160;

/// A finding with its row.
type Shown<'a> = (&'a Row, &'a Judged, &'a Finding);

type Rows<'a> = [(&'a Row, &'a Judged)];

/// The lines of the page, at most 200.
pub(super) fn lines(rows: &Rows<'_>, results: Results<'_>) -> Vec<String> {
    let catalog = results.catalog;
    let mut all = head();
    all.extend(results.fault.map(|fault| escaped(&settings_fault(fault))));
    all.extend(worse(rows));
    all.extend(unknown(rows, results.unread));
    all.extend(areas(rows, catalog));
    all.extend(not_set_up(rows, catalog));
    if rows.iter().any(|(row, _)| row.id == architecture::ROW) && all.len() + 9 < MOST {
        all.extend(structure(rows));
    }
    if all.len() + 27 < MOST && rows.iter().any(|(row, _)| row.unit.0 == "people_records") {
        let work = work_records(rows);
        if all.len() + work.len() + 9 < MOST {
            all.extend(work);
        }
    }
    if all.len() + 20 < MOST {
        let summaries: Vec<_> = rows
            .iter()
            .filter_map(|(row, judged)| database_summary(row, judged))
            .collect();
        if !summaries.is_empty() {
            all.extend(heading("Database checks"));
            all.extend(summaries);
        }
    }
    for (row, judged) in rows {
        if row.id.0 == "bounded-proof" {
            if judged.test_runs.is_empty() {
                continue;
            }
            // Keep the numbers heading and room for the omission notices.
            let most = MOST.saturating_sub(
                all.len() + heading("Loop bounds").len() + heading("Numbers").len() + 9,
            );
            all.extend(heading("Loop bounds"));
            for (name, counts) in judged.test_runs.iter().take(most) {
                for (state, k) in counts {
                    let result = match *state {
                        "incomplete" => "loop unfinished",
                        "completed" => "check completed",
                        "refuted" => "assertion failed",
                        _ => continue,
                    };
                    all.push(format!("- {} at bound {k}, {result}", escaped(name)));
                }
            }
            all.extend(left_out(judged.test_runs.len(), most));
        }
    }
    let room = MOST.saturating_sub(all.len());
    all.extend(values(rows, room));
    all
}

fn work_records(rows: &Rows<'_>) -> Vec<String> {
    let mut lines = Vec::new();
    for (row, judged) in rows {
        if let Some(summary) = claim_summary(row, judged) {
            lines.extend(heading("Commit claims"));
            lines.push(summary);
        }
        let title = match row.id.0 {
            "owner-effort" => Some("Work per merged change"),
            "pass-at-k" => Some("Success on repeated attempts"),
            "reviewer-calibration" => Some("Blind review accuracy"),
            "faults-left-estimate" => Some("What two reviews may have missed"),
            "defect-removal-efficiency" => Some("Faults found before release"),
            _ => None,
        };
        if let Some(title) = title
            && let Outcome::Found {
                rows: observations, ..
            } = &judged.outcome
        {
            lines.extend(heading(title));
            for (finding, _) in observations.iter().take(2) {
                let item = finding.place.name.as_deref().unwrap_or_default();
                lines.push(format!(
                    "- {} {}. {}",
                    finding.sides.head,
                    escaped(item),
                    cell(&finding.text)
                ));
            }
        }
        if row.id.0 == "cache-false-reuse"
            && let Some(counts) = judged.test_runs.get("cache")
            && counts.get("paired") == Some(&0)
            && let (Some(hits), Some(steps)) = (counts.get("reused"), counts.get("steps"))
            && *steps > 0
        {
            lines.extend(heading("Cache hits and false reuse"));
            lines.push(format!(
                "- Reused {hits} of {steps} steps. No comparable pair of fresh runs."
            ));
        }
    }
    lines
}

fn claim_summary(row: &Row, judged: &Judged) -> Option<String> {
    if row.id.0 != "claims-with-proof" {
        return None;
    }
    let counts = judged.test_runs.get("claims")?;
    Some(format!(
        "- {} proven, {} contradicted, {} open.",
        counts.get("proven")?,
        counts.get("contradicted")?,
        counts.get("open")?
    ))
}

fn database_summary(row: &Row, judged: &Judged) -> Option<String> {
    match row.id.0 {
        "queries-off-schema" => {
            let counts = judged.test_runs.get("queries")?;
            let total = *counts.get("total")?;
            if total == 0 {
                return Some("- No queries in the test inventory.".into());
            }
            let checked = counts.get("readable")?;
            let broken = counts.get("broken")?;
            Some(format!(
                "- Checked {checked} of {total} queries, {broken} broken."
            ))
        }
        "constraint-coverage" => {
            let counts = judged.test_runs.get("constraints")?;
            let total = *counts.get("new")?;
            if total == 0 {
                return Some("- No new constraints.".into());
            }
            let covered = counts.get("covered")?;
            let open = counts.get("unresolved")?;
            Some(format!(
                "- {covered} of {total} new constraints rejected the right example, {open} unresolved."
            ))
        }
        _ => None,
    }
}

fn structure(results: &Rows<'_>) -> Vec<String> {
    let mut lines = heading("Structure");
    lines.push("| Observation | Level | Count | Source |".to_owned());
    lines.push("| --- | --- | ---: | --- |".to_owned());
    for (id, label) in architecture::SOURCES {
        let Some((_, source)) = results.iter().find(|(row, _)| row.id == id) else {
            lines.push(format!("| {label} | missing | — | `{id}` |"));
            continue;
        };
        let count = match &source.outcome {
            Outcome::NotHere => "not applicable".to_owned(),
            Outcome::Unknown { .. } | Outcome::NoneNew { .. } => "unknown".to_owned(),
            Outcome::Clear { .. } | Outcome::Unchanged { .. } => "0".to_owned(),
            Outcome::Found { rows, open, .. } => {
                if open.iter().any(|g| g.reason != Reason::Undefined)
                    || source.crossings.contains(&Crossing::NotComparable)
                {
                    "unknown".to_owned()
                } else if source.crossings.contains(&Crossing::TooFew) {
                    "too few modules".to_owned()
                } else if id.0 == "lines-of-code" {
                    rows.len().to_string()
                } else {
                    let total = source
                        .crossings
                        .iter()
                        .filter(|&&c| architecture::marked(c))
                        .count();
                    if open.is_empty() {
                        total.to_string()
                    } else {
                        format!("{total} known, incomplete")
                    }
                }
            }
        };
        lines.push(format!(
            "| {label} | {} | {count} | `{id}` |",
            level(source.level)
        ));
    }
    lines
}

fn head() -> Vec<String> {
    vec![
        "# Profile".to_owned(),
        String::new(),
        "What a reader can act on stands first, and mere numbers stand last. There is no total. Each \
         value with its trust and each finding is in `profile.json`."
            .to_owned(),
    ]
}

/// How many measures have which outcome.
fn outcomes(rows: &Rows<'_>, catalog: &Catalog) -> Vec<String> {
    let mut counts = Counts::default();
    for (_, judged) in rows {
        counts.add(&judged.outcome);
    }
    let not_due = catalog.rows().len().saturating_sub(rows.len());
    let parts = [
        (counts.found, "found something"),
        (counts.clear, "found nothing"),
        (
            counts.none_new,
            "found nothing new beside what was unclear before",
        ),
        (counts.unknown, "have no answer"),
        (counts.not_here, "have nothing to look at here"),
        (counts.not_set_up, "are not set up"),
        (not_due, "did not run"),
    ];
    let parts = parts.iter().filter(|(count, _)| *count > 0);
    let mut lines = vec![
        String::new(),
        format!("Of {} measures:", catalog.rows().len()),
        String::new(),
    ];
    lines.extend(parts.map(|(count, what)| format!("- {count} {what}")));
    lines
}

/// How many rows have which outcome.
#[derive(Clone, Copy, Debug, Default)]
struct Counts {
    worse: usize,
    found: usize,
    clear: usize,
    none_new: usize,
    unknown: usize,
    not_set_up: usize,
    not_here: usize,
}

impl Counts {
    /// It has more than rows that wait for something and rows without anything to look at.
    fn says_something(&self) -> bool {
        self.found + self.clear + self.none_new + self.unknown > 0
    }

    fn add(&mut self, outcome: &Outcome) {
        let count = match outcome {
            Outcome::Found { .. } => &mut self.found,
            Outcome::Clear { .. } | Outcome::Unchanged { .. } => &mut self.clear,
            Outcome::NoneNew { .. } => &mut self.none_new,
            Outcome::Unknown { .. } if standing::is_not_set_up(outcome) => &mut self.not_set_up,
            Outcome::Unknown { .. } => &mut self.unknown,
            Outcome::NotHere => &mut self.not_here,
        };
        *count += 1;
    }
}

fn worse(rows: &Rows<'_>) -> Vec<String> {
    let mut found: Vec<Shown<'_>> = Vec::new();
    let mut open: Vec<Shown<'_>> = Vec::new();
    let mut counted = 0;
    for (row, judged) in rows {
        for (finding, _, standing) in standing::findings(row, judged) {
            match standing {
                Standing::Worse => found.push((row, judged, finding)),
                Standing::Open => open.push((row, judged, finding)),
                Standing::Counted => counted += 1,
                Standing::Fine => {}
            }
        }
    }
    let mut lines = heading("What the change made worse");
    if found.is_empty() {
        lines.push("Nothing was found. What nobody knows is below.".to_owned());
    }
    lines.extend(places(found, WORSE));
    if counted > 0 {
        let counted = plural(counted, "finding");
        lines.extend([
            String::new(),
            format!("The last table has {counted} more, which are only counted."),
        ]);
    }
    if open.is_empty() {
        return lines;
    }
    lines.extend(heading(
        "Found, and nobody knows whether the change made it worse",
    ));
    // As on the screen. The weak ones are only counted.
    let all = open.len();
    open.retain(|(_, judged, _)| judged.level >= Level::Medium);
    let weak = all - open.len();
    lines.extend(places(open, OPEN));
    if weak > 0 {
        lines.push(format!(
            "- {} in `profile.json`",
            plural(weak, "finding of weak measures,")
        ));
    }
    lines
}

/// The findings by file and name, the strong ones first, in at most `most` lines and one for the rest.
/// So a reader goes to each place once.
fn places(findings: Vec<Shown<'_>>, most: usize) -> Vec<String> {
    let count = findings.len();
    let mut numbers: HashMap<_, usize> = HashMap::new();
    let mut all: Vec<Vec<Shown<'_>>> = Vec::new();
    for one in findings {
        let place = &one.2.place;
        let known = place.path.as_ref().map(|path| {
            let next = all.len();
            *numbers.entry((path, &place.name)).or_insert(next)
        });
        match known.and_then(|at| all.get_mut(at)) {
            Some(own) => own.push(one),
            None => all.push(vec![one]),
        }
    }
    all.sort_by_key(|own| Reverse(level_of(own)));
    let mut lines = Vec::new();
    let mut shown = 0;
    for own in all {
        let of_place = of_place(&own);
        if lines.len() + of_place.len() > most {
            break;
        }
        shown += own.len();
        lines.extend(of_place);
    }
    lines.extend(left_out(count, shown));
    lines
}

fn level_of(findings: &[Shown<'_>]) -> Level {
    let levels = findings.iter().map(|(_, judged, _)| judged.level);
    levels.max().unwrap_or(Level::Off)
}

/// One line for a finding that stands alone, else one for the place and one for each thing found there.
fn of_place(findings: &[Shown<'_>]) -> Vec<String> {
    let line_of = |finding: &Finding| finding.place.lines.map(|own| own.first);
    let first = findings.iter().min_by_key(|(.., own)| line_of(own));
    let Some((.., first)) = first else {
        return Vec::new();
    };
    let head = format!("- **{}** ", level(level_of(findings)));
    let place = cell(&at(&first.place));
    if let [one] = findings {
        let place = if place.is_empty() {
            place
        } else {
            format!("{place}: ")
        };
        return vec![format!("{head}{place}{}", of_finding(one, &[]))];
    }
    // The same words of one row are one line with all their places.
    let mut parts: Vec<(&Shown<'_>, Vec<u32>)> = Vec::new();
    for one in findings {
        let line = line_of(one.2);
        match parts.last_mut() {
            Some((own, lines))
                if own.0.id == one.0.id && what(own.0, own.2) == what(one.0, one.2) =>
            {
                lines.extend(line);
            }
            _ => parts.push((one, line.into_iter().collect())),
        }
    }
    let own_line: Vec<u32> = line_of(first).into_iter().collect();
    for (_, lines) in parts.iter_mut().filter(|(_, lines)| *lines == own_line) {
        // The place says it.
        lines.clear();
    }
    let more = left_out(parts.len(), PARTS).map(|more| format!("  {more}"));
    let parts = parts.iter().take(PARTS);
    let parts = parts.map(|(one, lines)| format!("  - {}", of_finding(one, lines)));
    std::iter::once(format!("{head}{place}"))
        .chain(parts)
        .chain(more)
        .collect()
}

/// What was found, with the lines where that is not the one of its place.
fn of_finding((row, _, finding): &Shown<'_>, lines: &[u32]) -> String {
    let limit = match standing::limit(row) {
        "" => String::new(),
        limit => format!(". Limit: {}.", cell(limit)),
    };
    let names: Vec<String> = lines.iter().take(LINES).map(u32::to_string).collect();
    let more = if lines.len() > LINES { " and more" } else { "" };
    let at = match lines {
        [] => String::new(),
        [one] => format!(", line {one}"),
        _ => format!(", lines {}{more}", names.join(", ")),
    };
    let what = cell(&what(row, finding));
    format!("{}{at}: {what}{limit}", cell(&row.text.name))
}

fn unknown(rows: &Rows<'_>, unread: &[Gap]) -> Vec<String> {
    let mut reasons: BTreeMap<Reason, Vec<&str>> = BTreeMap::new();
    // Their own reason says more than the one of a row about them.
    let mut files: BTreeMap<&Path, Reason> = BTreeMap::new();
    files.extend(unread.iter().map(|gap| (&*gap.path, gap.reason)));
    for (row, judged) in rows {
        let outcome = &judged.outcome;
        if let Outcome::Unknown { why, .. } = outcome
            && !standing::is_not_set_up(outcome)
        {
            for reason in why {
                reasons.entry(*reason).or_default().push(row.id.0);
            }
        }
        for gap in gaps(outcome) {
            files.entry(&gap.path).or_insert(gap.reason);
        }
    }
    if reasons.is_empty() && files.is_empty() {
        return Vec::new();
    }
    let mut lines = heading("Not known");
    for (reason, ids) in reasons.iter().take(REASONS) {
        lines.push(format!(
            "- {}, {reason}: {}",
            plural(ids.len(), "measure"),
            cell(&ids.join(", "))
        ));
    }
    lines.extend(left_out(reasons.len(), REASONS));
    // One reason can hold for each file of a project.
    let mut by_reason: BTreeMap<Reason, Vec<&Path>> = BTreeMap::new();
    for (path, reason) in files {
        by_reason.entry(reason).or_default().push(path);
    }
    for (reason, paths) in by_reason.iter().take(FILES) {
        let names: Vec<String> = paths
            .iter()
            .take(NAMES)
            .map(|own| cell(&path_text(own)))
            .collect();
        let names = names.join(", ");
        lines.push(match paths.len() {
            count if count > NAMES => {
                let more = count - NAMES;
                format!("- {names} and {more} more: {reason}")
            }
            _ => format!("- {names}: {reason}"),
        });
    }
    lines.extend(left_out(by_reason.len(), FILES));
    lines
}

/// The gaps that name a file.
fn gaps(outcome: &Outcome) -> impl Iterator<Item = &Gap> {
    let open: &[Gap] = match outcome {
        Outcome::Found { open, .. } | Outcome::Unknown { open, .. } => open,
        // It was unclear before the change too, and `profile.json` has it.
        Outcome::NoneNew { .. }
        | Outcome::Clear { .. }
        | Outcome::Unchanged { .. }
        | Outcome::NotHere => &[],
    };
    open.iter().filter(|gap| !gap.path.as_os_str().is_empty())
}

fn areas(rows: &Rows<'_>, catalog: &Catalog) -> Vec<String> {
    let mut areas: BTreeMap<&str, Counts> = BTreeMap::new();
    for (row, judged) in rows {
        let counts = areas.entry(&row.text.area).or_default();
        counts.add(&judged.outcome);
        counts.worse += view::worse(row, judged);
    }
    let all = areas.len();
    areas.retain(|_, own| own.says_something());
    let mut lines = heading("Areas");
    lines
        .push("| Area | Made worse | Found | Nothing found | Nothing new | Not known |".to_owned());
    lines.push("| --- | --- | --- | --- | --- | --- |".to_owned());
    lines.extend(areas.iter().map(|(area, counts)| {
        format!(
            "| {} | {} | {} | {} | {} | {} |",
            cell(area),
            counts.worse,
            counts.found,
            counts.clear,
            counts.none_new,
            counts.unknown,
        )
    }));
    let count = all - areas.len();
    if count > 0 {
        let has = if count == 1 { "has" } else { "have" };
        let silent = plural(count, "area");
        lines.extend([
            String::new(),
            format!("- {silent} {has} nothing set up or nothing to look at"),
        ]);
    }
    lines.extend(outcomes(rows, catalog));
    lines
}

/// One line for each row that only counts and found something, and for each row with a value that the
/// change moved: its first finding that got worse, else its first other one.
fn values(rows: &Rows<'_>, room: usize) -> Vec<String> {
    let mut found: Vec<(&Row, &Judged, &Finding, usize)> = Vec::new();
    let mut equal = 0;
    for (row, judged) in rows {
        let mut all: Vec<_> = standing::findings(row, judged).collect();
        if row.text.claim != Claim::Value {
            all.retain(|(.., standing)| *standing == Standing::Counted);
            if let Some((finding, ..)) = all.first() {
                found.push((row, judged, finding, all.len() - 1));
            }
            continue;
        }
        let mut worst = all.iter();
        let worst =
            worst.find(|(.., standing)| matches!(standing, Standing::Worse | Standing::Counted));
        let moved = || {
            let mut all = all.iter();
            all.find(|(finding, ..)| standing::before(finding) != finding.sides.head.to_string())
        };
        if let Some((finding, ..)) = worst.or_else(moved) {
            found.push((row, judged, finding, all.len() - 1));
        } else if !all.is_empty() {
            equal += 1;
        }
    }
    // Weak ones stand last in their area.
    found.sort_by_key(|(row, judged, ..)| (&row.text.area, Reverse(judged.level)));
    let mut lines = heading("Numbers");
    lines.push(
        "Size, shape and what else is only counted. Nobody has to act on a line here.".to_owned(),
    );
    lines.push(String::new());
    lines.push("| Area | Measure | Now | Before | Limit | Level | Place |".to_owned());
    lines.push("| --- | --- | --- | --- | --- | --- | --- |".to_owned());
    // Three lines stay free for the numbers of those that are left out.
    let most = room.saturating_sub(lines.len() + 3);
    for (row, judged, finding, others) in found.iter().take(most) {
        let more = if *others == 0 {
            String::new()
        } else {
            format!(" (and {others} more)")
        };
        let now = if row.id.0 == "reach-acd" {
            cell(&format!("{} ({})", finding.sides.head, what(row, finding)))
        } else if row.id.0 == "cache-false-reuse" || finding.question.is_some() {
            cell(&what(row, finding))
        } else if matches!(row.id.0, "missed-by-fast-check" | "false-stops") {
            cell(&format!("{} · {}", finding.sides.head, finding.text))
        } else if row.text.claim == Claim::Value {
            finding.sides.head.to_string()
        } else {
            cell(&finding.text)
        };
        lines.push(format!(
            "| {} | {} | {now}{more} | {} | {} | {} | {} |",
            cell(&row.text.area),
            cell(&row.text.name),
            cell(&standing::before(finding)),
            cell(standing::limit(row)),
            level(judged.level),
            cell(&at(&finding.place)),
        ));
    }
    let equal = (equal > 0).then(|| {
        let has = if equal == 1 { "has" } else { "have" };
        let equal = plural(equal, "measure");
        format!("- {equal} {has} the value of before")
    });
    let more: Vec<String> = left_out(found.len(), most)
        .into_iter()
        .chain(equal)
        .collect();
    if !more.is_empty() {
        lines.push(String::new());
        lines.extend(more);
    }
    lines
}

fn not_set_up(rows: &Rows<'_>, catalog: &Catalog) -> Vec<String> {
    let mut missing: BTreeMap<Reason, usize> = BTreeMap::new();
    for (_, judged) in rows {
        if let Outcome::Unknown { why, .. } = &judged.outcome
            && standing::is_not_set_up(&judged.outcome)
        {
            for reason in why {
                *missing.entry(*reason).or_default() += 1;
            }
        }
    }
    let mut lines = heading("Not set up");
    lines.extend(
        missing
            .iter()
            .map(|(reason, count)| format!("- {reason}: {}", plural(*count, "measure"))),
    );
    lines.push(format!(
        "- {} measures of the list cannot be measured honestly. `profile.json` has the reasons.",
        catalog.not_built().len()
    ));
    lines
}

fn heading(text: &str) -> Vec<String> {
    vec![String::new(), format!("## {text}"), String::new()]
}

fn left_out(count: usize, most: usize) -> Option<String> {
    let more = count.checked_sub(most).filter(|more| *more > 0)?;
    Some(format!("- {more} more in `profile.json`"))
}

/// Text of the project in one cell. It cannot end the cell, start a line or be a tag.
fn cell(text: &str) -> String {
    let mut cut: String = text.chars().take(CELL).collect();
    if text.chars().nth(CELL).is_some() {
        cut.push_str("...");
    }
    escaped(&cut)
}

fn escaped(text: &str) -> String {
    clean(text)
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('|', "&#124;")
}
