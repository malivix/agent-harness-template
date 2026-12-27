//! `profile.md`: the same for people, short.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::path::Path;

use super::Results;
use super::json::level;
use super::line::{clean, plural};
use super::standing::{self, Standing, at, what};
use super::view::{self, settings_fault};
use crate::engine::answer::{Claim, Finding, Gap, Outcome, Reason};
use crate::measures::{Catalog, Judged, Level, Row};
use crate::walk::path_text;

/// The most lines of the page.
const MOST: usize = 200;

/// The most lines for what got worse, for what can be worse, for unknown reasons and for unread files. All of them, the
/// headings and one line for each of the 35 areas leave room for more than 60 values.
const WORSE: usize = 40;
const OPEN: usize = 10;
const REASONS: usize = 10;
const FILES: usize = 10;

/// The most characters of one cell or text.
const CELL: usize = 160;

type Rows<'a> = [(&'a Row, &'a Judged)];

/// The lines of the page, at most 200.
pub(super) fn lines(rows: &Rows<'_>, results: Results<'_>) -> Vec<String> {
    let catalog = results.catalog;
    let mut all = head(rows, catalog);
    all.extend(results.fault.map(|fault| escaped(&settings_fault(fault))));
    all.extend(worse(rows));
    all.extend(unknown(rows, results.unread));
    all.extend(areas(rows));
    let end = not_set_up(rows, catalog);
    let room = MOST.saturating_sub(all.len() + end.len());
    all.extend(values(rows, room));
    all.extend(end);
    all
}

fn head(rows: &Rows<'_>, catalog: &Catalog) -> Vec<String> {
    let mut counts = Counts::default();
    for (_, judged) in rows {
        counts.add(&judged.outcome);
    }
    let not_due = catalog.rows().len().saturating_sub(rows.len());
    vec![
        "# Profile".to_owned(),
        String::new(),
        format!(
            "{} measures: {} found something, {} found nothing, {} found nothing new \
             beside what was unclear before, {} have no answer, {} are not \
             set up, {} have nothing to look at here, {not_due} did not run.",
            catalog.rows().len(),
            counts.found,
            counts.clear,
            counts.none_new,
            counts.unknown,
            counts.not_set_up,
            counts.not_here,
        ),
        "There is no total. Each value with its trust and each finding is in `profile.json`."
            .to_owned(),
    ]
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
    let mut found: Vec<(&Row, &Judged, &Finding)> = Vec::new();
    let mut open: Vec<(&Row, &Judged, &Finding)> = Vec::new();
    for (row, judged) in rows {
        for (finding, _, standing) in standing::findings(row, judged) {
            match standing {
                Standing::Worse => found.push((row, judged, finding)),
                Standing::Open => open.push((row, judged, finding)),
                Standing::Fine => {}
            }
        }
    }
    for part in [&mut found, &mut open] {
        part.sort_by_key(|(_, judged, _)| Reverse(judged.level));
    }
    let mut lines = heading("What the change made worse");
    if found.is_empty() {
        lines.push("Nothing was found. What nobody knows is below.".to_owned());
    }
    lines.extend(found.iter().take(WORSE).map(of_finding));
    lines.extend(left_out(found.len(), WORSE));
    if open.is_empty() {
        return lines;
    }
    lines.extend(heading(
        "Found, and nobody knows whether the change made it worse",
    ));
    // As on the screen. The weak ones are only counted.
    let shown = open
        .iter()
        .filter(|(_, judged, _)| judged.level >= Level::Medium);
    let shown: Vec<String> = shown.take(OPEN).map(of_finding).collect();
    let more = open.len() - shown.len();
    lines.extend(shown);
    if more > 0 {
        lines.push(format!(
            "- {more} more have `\"worse\": \"not known\"` in `profile.json`"
        ));
    }
    lines
}

fn of_finding((row, judged, finding): &(&Row, &Judged, &Finding)) -> String {
    let place = at(&finding.place);
    let place = if place.is_empty() {
        "the project"
    } else {
        &place
    };
    format!(
        "- **{}** {}: {} ({}). Limit: {}.",
        level(judged.level),
        cell(&row.text.name),
        cell(&what(row, finding)),
        cell(place),
        cell(row.text.threshold.trim_end_matches('.')),
    )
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
    for (path, reason) in files.iter().take(FILES) {
        lines.push(format!("- {}: {reason}", cell(&path_text(path))));
    }
    lines.extend(left_out(files.len(), FILES));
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

fn areas(rows: &Rows<'_>) -> Vec<String> {
    let mut areas: BTreeMap<&str, Counts> = BTreeMap::new();
    for (row, judged) in rows {
        let counts = areas.entry(&row.text.area).or_default();
        counts.add(&judged.outcome);
        counts.worse += view::worse(row, judged);
    }
    let mut lines = heading("Areas");
    lines.push(
        "| Area | Made worse | Found | Nothing found | Nothing new | Not known | Not set up | Not here |"
            .to_owned(),
    );
    lines.push("| --- | --- | --- | --- | --- | --- | --- | --- |".to_owned());
    lines.extend(areas.iter().map(|(area, counts)| {
        format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} |",
            cell(area),
            counts.worse,
            counts.found,
            counts.clear,
            counts.none_new,
            counts.unknown,
            counts.not_set_up,
            counts.not_here
        )
    }));
    lines
}

/// One line for each row with a value: its first one that got worse, else its first.
fn values(rows: &Rows<'_>, room: usize) -> Vec<String> {
    let mut found: Vec<(&Row, &Judged, &Finding, usize)> = Vec::new();
    let with_value = rows
        .iter()
        .filter(|(row, _)| row.text.claim == Claim::Value);
    for (row, judged) in with_value {
        let all: Vec<_> = standing::findings(row, judged).collect();
        let worst = all
            .iter()
            .find(|(.., standing)| *standing == Standing::Worse);
        if let Some((finding, ..)) = worst.or(all.first()) {
            found.push((row, judged, finding, all.len() - 1));
        }
    }
    // Weak ones stand last in their area.
    found.sort_by_key(|(row, judged, ..)| (&row.text.area, Reverse(judged.level)));
    let mut lines = heading("Values");
    lines.push("| Area | Measure | Now | Before | Limit | Level | Place |".to_owned());
    lines.push("| --- | --- | --- | --- | --- | --- | --- |".to_owned());
    // Two lines stay free for the number of those that are left out.
    let most = room.saturating_sub(lines.len() + 2);
    for (row, judged, finding, others) in found.iter().take(most) {
        let more = if *others == 0 {
            String::new()
        } else {
            format!(" (and {others} more)")
        };
        lines.push(format!(
            "| {} | {} | {}{more} | {} | {} | {} | {} |",
            cell(&row.text.area),
            cell(&row.text.name),
            finding.sides.head,
            cell(&standing::before(finding)),
            cell(&row.text.threshold),
            level(judged.level),
            cell(&at(&finding.place)),
        ));
    }
    if let Some(more) = left_out(found.len(), most) {
        lines.extend([String::new(), more]);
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
