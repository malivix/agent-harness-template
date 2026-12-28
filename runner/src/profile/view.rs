//! What the end of `verify` says about the measures.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;
use std::sync::Arc;

use super::line::{self, Line};
use super::standing::{self, Standing};
use super::{Finished, Results};
use crate::engine::answer::{Finding, Gap, Outcome, Place, Reason};
use crate::engine::facts::SourceLanguage;
use crate::exit::HarnessError;
use crate::measures::{Catalog, Judged, Level, Row};
use crate::walk::path_text;

/// The rows whose answer the view of the change gives too, from the same reading. The list has the
/// line of the view, which says where a reason goes, and what is not known the view says itself.
const SAID_BY_VIEW: &[&str] = &["fix-without-test"];

/// The most reasons in the line about what is not known.
const REASONS: usize = 3;

/// Gives what the end of a run says, and writes the profile into `folder`. `results` is `None` when
/// no row was judged: then there is no profile. `view` holds the findings of the checks that ran
/// before the engine, or `None` when a step failed or a tier ran: then no finding is given, only
/// what limits all rows and the place of the profile.
#[must_use]
pub fn finish(results: Option<Results<'_>>, folder: &Path, view: Option<&[Line]>) -> Finished {
    let shown = match (view, results) {
        (Some(view), _) => findings(view, results),
        (None, Some(results)) => Ok(Finished {
            doubt: Doubt::of(results).line(),
            ..Finished::default()
        }),
        (None, None) => Ok(Finished::default()),
    };
    let mut done = shown.unwrap_or_else(|error| Finished {
        faults: vec![format!("the measures are not shown: {error}")],
        ..Finished::default()
    });
    if !done.found.is_empty() {
        // The profile does not have the findings of the older checks.
        let log = folder.join("change-view.log");
        match line::write_all(&done.found, &log) {
            Ok(()) => done.log = Some(log),
            Err(error) => done
                .faults
                .push(format!("cannot write {}: {error}", log.display())),
        }
    }
    if let Some(results) = results {
        done.faults.extend(results.fault.map(settings_fault));
        match super::write_profile(results, folder) {
            Ok(()) => done.profile = Some(folder.join("profile.md")),
            Err(error) => done
                .faults
                .push(format!("the profile is not written: {error}")),
        }
    }
    done
}

/// The line about a file of settings with a fault. The levels in it do not count, so it must be
/// seen.
pub(super) fn settings_fault(fault: &str) -> String {
    // The reader of the format draws the place below its first line.
    let first = fault.lines().next().unwrap_or_default();
    format!("The settings of the measures do not count: {first}")
}

/// How many findings the change made worse, over all levels.
pub(crate) fn made_worse(results: Results<'_>) -> usize {
    let rows = rows(results.judged, results.catalog).unwrap_or_default();
    rows.into_iter()
        .map(|(row, judged)| worse(row, judged))
        .sum()
}

/// How many findings of the medium and strong rows the change made worse. The weak ones are only in
/// the profile, and those that the view of the change has are its own.
pub(crate) fn shown_worse(results: Results<'_>) -> usize {
    let rows = rows(results.judged, results.catalog).unwrap_or_default();
    let strong = rows
        .into_iter()
        .filter(|(row, own)| own.level >= Level::Medium && !SAID_BY_VIEW.contains(&row.id.0));
    strong.map(|(row, judged)| worse(row, judged)).sum()
}

/// How many findings of one row the change made worse.
pub(super) fn worse(row: &Row, judged: &Judged) -> usize {
    let findings = standing::findings(row, judged);
    findings
        .filter(|(.., standing)| *standing == Standing::Worse)
        .count()
}

/// The findings of the older checks that no row speaks about, with the level of their row. A row
/// speaks about its own older name in the languages that it reads, but not in a file of `aside`, and
/// about the same words at the same place. A weak row is only counted, so it takes no line away.
fn older(view: &[Line], answers: &[(&Row, &Judged)], aside: &[Arc<Path>]) -> Vec<Line> {
    let aside: HashSet<&Path> = aside.iter().map(|path| &**path).collect();
    let mut said = BTreeSet::new();
    for (row, judged) in answers {
        if judged.level < Level::Medium {
            continue;
        }
        let findings = standing::findings(row, judged);
        said.extend(findings.map(|(finding, ..)| {
            let place = standing::at(&finding.place);
            format!("{place} {}", finding.text).trim().to_owned()
        }));
    }
    let mut left = Vec::new();
    for line in view.iter().filter(|line| !said.contains(&line.text)) {
        let own = answers.iter().find(|(row, _)| row.id.0 == line.row);
        let is_open = own.is_none_or(|(row, judged)| {
            judged.level < Level::Medium
                || SAID_BY_VIEW.contains(&row.id.0)
                || line.source.as_deref().is_some_and(|file| {
                    let is_read =
                        SourceLanguage::of(file).is_some_and(|language| row.reads(language));
                    !is_read || aside.contains(file)
                })
                || matches!(
                    judged.outcome,
                    Outcome::Unknown { .. } | Outcome::NoneNew { .. } | Outcome::NotHere
                )
        });
        let level = own.map_or(line.level, |(_, judged)| judged.level.min(line.level));
        if is_open && level > Level::Off {
            let line = line.clone();
            left.push(Line { level, ..line });
        }
    }
    left
}

fn findings(view: &[Line], results: Option<Results<'_>>) -> Result<Finished, HarnessError> {
    let answers = results.map_or(Ok(Vec::new()), |own| rows(own.judged, own.catalog))?;
    let aside = results.map_or(&[][..], |own| own.aside);
    let mut found = older(view, &answers, aside);
    let is_said = |row: &Row| SAID_BY_VIEW.contains(&row.id.0);
    let answers: Vec<_> = answers
        .into_iter()
        .filter(|(row, _)| !is_said(row))
        .collect();
    add(&mut found, &answers, Standing::Worse);
    let mut open = Vec::new();
    add(&mut open, &answers, Standing::Open);
    for part in [&mut found, &mut open] {
        part.sort_by_key(|line| Reverse(line.level));
    }
    let worse_count = found.len();
    found.append(&mut open);

    let mut doubt = results.map_or_else(Doubt::default, Doubt::of);
    let (weak, strong): (Vec<_>, Vec<_>) = answers
        .into_iter()
        .partition(|(_, judged)| judged.level < Level::Medium);
    for (row, judged) in strong {
        doubt.add(row, judged);
    }
    let weak = weak.into_iter().map(|(row, judged)| worse(row, judged));
    Ok(Finished {
        found,
        worse: worse_count,
        weak: weak.sum(),
        doubt: doubt.line(),
        ..Finished::default()
    })
}

/// Adds the findings of the medium and strong rows that stand to the change as `wanted` says.
fn add(lines: &mut Vec<Line>, answers: &[(&Row, &Judged)], wanted: Standing) {
    let mut places: BTreeMap<&Place, usize> = BTreeMap::new();
    let rows = answers.iter();
    for (row, judged) in rows.filter(|(_, judged)| judged.level >= Level::Medium) {
        for (finding, _, standing) in standing::findings(row, judged) {
            if standing != wanted {
                continue;
            }
            // Several rows at one place are one line. Two findings of one row stay two.
            let place = &finding.place;
            let first = places.get(place).map(|&at| &mut lines[at]);
            if let Some(first) = first
                && place.path.is_some()
                && first.row != row.id.0
            {
                first.level = first.level.max(judged.level);
                first.text = format!("{}; also {}", first.text, row.text.name);
                continue;
            }
            places.entry(place).or_insert(lines.len());
            lines.push(Line {
                level: judged.level,
                row: row.id.0.to_owned(),
                source: None,
                text: text(row, finding),
                hint: match standing::limit(row) {
                    _ if wanted == Standing::Open => " (not known if new)".to_owned(),
                    "" => String::new(),
                    limit => format!(" (limit: {limit})"),
                },
            });
        }
    }
}

fn text(row: &Row, finding: &Finding) -> String {
    let what = standing::what(row, finding);
    let place = standing::at(&finding.place);
    let at = if place.is_empty() { "" } else { " at " };
    format!("{}: {what}{at}{place}", row.text.name)
}

/// Each result with its row.
pub(super) fn rows<'a>(
    results: &'a [Judged],
    catalog: &'a Catalog,
) -> Result<Vec<(&'a Row, &'a Judged)>, HarnessError> {
    let known: BTreeMap<&str, &Row> = catalog.rows().iter().map(|row| (row.id.0, row)).collect();
    let find = |judged: &'a Judged| {
        let row = known.get(judged.row.0).ok_or_else(|| {
            HarnessError::Usage(format!("the catalog has no row `{}`", judged.row))
        })?;
        Ok((*row, judged))
    };
    results.iter().map(find).collect()
}

/// What the medium and strong rows do not know, and the source files that no row could read. It
/// must not read as "nothing got worse".
#[derive(Debug, Default)]
struct Doubt<'a> {
    rows: Vec<&'a str>,
    files: BTreeSet<&'a Path>,
    reasons: BTreeSet<Reason>,
}

impl<'a> Doubt<'a> {
    fn of(results: Results<'a>) -> Self {
        let mut all = Self::default();
        all.add_files(results.unread);
        all
    }

    fn add(&mut self, row: &'a Row, judged: &'a Judged) {
        match &judged.outcome {
            Outcome::Unknown { .. } if standing::is_not_set_up(&judged.outcome) => {}
            Outcome::Unknown { why, open, .. } => {
                self.rows.push(&row.text.name);
                self.reasons.extend(why);
                self.add_files(open);
            }
            Outcome::Found { open, .. } => self.add_files(open),
            Outcome::Clear { .. }
            | Outcome::Unchanged { .. }
            | Outcome::NoneNew { .. }
            | Outcome::NotHere => {}
        }
    }

    fn add_files(&mut self, gaps: &'a [Gap]) {
        for gap in gaps.iter().filter(|gap| !gap.path.as_os_str().is_empty()) {
            self.files.insert(&gap.path);
            self.reasons.insert(gap.reason);
        }
    }

    fn line(&self) -> Option<String> {
        let row = self.rows.first().map(|row| (*row).to_owned());
        let file = self.files.first().map(|file| path_text(file));
        let parts = [
            (
                self.rows.len(),
                "quality measure",
                ["has", "have"],
                "no answer",
                row,
            ),
            (
                self.files.len(),
                "file",
                ["was", "were"],
                "not read in full",
                file,
            ),
        ];
        let mut named = Vec::new();
        for (count, what, verbs, state, first) in parts {
            if let Some(first) = first {
                let (such, verb) = if count == 1 {
                    (":", verbs[0])
                } else {
                    (", such as", verbs[1])
                };
                let what = crate::message::count(count, what);
                named.push(format!("{what} {verb} {state}{such} {first}"));
            }
        }
        if named.is_empty() {
            return None;
        }
        let shown = self.reasons.iter().take(REASONS);
        let mut shown: Vec<&str> = shown.map(|reason| reason.text()).collect();
        if self.reasons.len() > REASONS {
            shown.push("and more");
        }
        Some(format!("{} ({})", named.join("; "), shown.join(", ")))
    }
}
