//! What is known about each changed line of code: a test ran it, a change of it was tried, a proof
//! covers it, somebody read it. The four kinds stay apart, and one without a report is unknown.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::NAME;
use crate::engine::Notes;
use crate::engine::answer::{Finding, Gap, LineRange, Place, Reason};
use crate::engine::facts::{FileText, PathClass, SideSet};
use crate::measures::changed::change_of;
use crate::measures::{Answers, MeasureId, PastRuns, UnitName, View, is_changed};
use crate::mutants::MutantState;
use crate::walk::path_text;

pub(super) const ROW: MeasureId = MeasureId("unknown-share");

/// The adapter that says what ran, and its row about lines.
const COVERAGE: [&str; 2] = ["coverage", "line-coverage"];

/// Writes down the lines with code of a changed file. A line of a comment has no token.
pub(super) fn note(file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    let own = file.file;
    let is_asked =
        own.class == PathClass::Product && own.side.has(SideSet::HEAD) && is_changed(own);
    if !is_asked {
        return Ok(());
    }
    let mut last = 0;
    for start in &file.tokens.start {
        // The end of the file has a token too.
        let line = file.tokens.line_of(*start);
        if line != last && (*start as usize) < file.text.len() {
            notes.add(0, line, None, 0)?;
            last = line;
        }
    }
    Ok(())
}

/// By file and line whether a test ran it, and whether a change of it was tried.
type Bits = BTreeMap<(String, u32), bool>;

fn ran(past: &PastRuns) -> Result<Bits, Reason> {
    let mut bits = Bits::new();
    let [adapter, row] = COVERAGE;
    let coverage = past.evidence.iter().find(|own| own.adapter == adapter);
    let is_whole = coverage.is_some_and(|own| own.left_out_of(row).next().is_none());
    for fact in coverage
        .iter()
        .filter(|_| is_whole)
        .flat_map(|own| own.facts_of(row))
    {
        let (Some(path), Some(first)) = (&fact.path, fact.line) else {
            continue;
        };
        let has_run = match fact.unit.as_deref() {
            Some("ran") => true,
            Some("missed") => false,
            _ => continue,
        };
        for line in (first..).take_while(|own| f64::from(own - first) < fact.value) {
            *bits.entry((path.clone(), line)).or_default() |= has_run;
        }
    }
    if let Ok(report) = &past.mutants {
        for own in &report.mutants {
            let reached = match own.state {
                MutantState::Unreached => false,
                MutantState::NotTried if own.reached_by.is_empty() => continue,
                MutantState::Noticed
                | MutantState::Slow
                | MutantState::Survived
                | MutantState::NotTried
                | MutantState::Equal => true,
            };
            *bits.entry((own.path.clone(), own.line)).or_default() |= reached;
        }
    } else if !is_whole {
        return Err(Reason::ToolAbsent);
    }
    Ok(bits)
}

fn tried(past: &PastRuns) -> Result<Bits, Reason> {
    let report = past.mutants.as_ref().map_err(|reason| *reason)?;
    let own = report.mutants.iter();
    Ok(own
        .map(|own| ((own.path.clone(), own.line), own.state.is_tried()))
        .fold(Bits::new(), |mut all, (line, is_tried)| {
            *all.entry(line).or_default() |= is_tried;
            all
        }))
}

/// The lines of code that no known kind covers.
pub(super) fn answer(
    view: &View<'_>,
    past: &PastRuns,
    out: &mut Answers<'_>,
) -> Result<(), Reason> {
    // No tool of a proof has a report yet.
    out.unknown(ROW, Gap::whole(Reason::NothingDeclared));
    // A review is about all files of a state. The last state has the open edits.
    let now = past.states.last().map(|(_, tree)| tree);
    if past.reviews.is_empty() {
        out.unknown(ROW, Gap::whole(Reason::NoReview));
    } else if past.reviews.iter().any(|(tree, _)| Some(tree) == now) {
        return Ok(());
    }
    let set = view.sources();
    view.change()?.bases.as_ref().map_err(|reason| *reason)?;
    let (ran, tried) = (ran(past), tried(past));
    if let Err(reason) = &tried {
        out.unknown(ROW, Gap::whole(*reason));
    }
    let ran = ran?;
    let tried = tried.unwrap_or_default();
    let (mut all, mut known, mut has_run, mut was_tried) = (0_u64, 0, 0, 0);
    let mut found: Vec<(Place, LineRange)> = Vec::new();
    for record in view.head().records() {
        let Some(file) = set.file(record.file) else {
            continue;
        };
        let Some(change) = change_of(set, &file.path) else {
            continue;
        };
        let path = path_text(&file.path);
        let is_new = |line: u32| {
            change
                .added
                .iter()
                .any(|own| own.first <= line && line <= own.last)
        };
        let notes = record.notes.iter().filter(|own| own.unit == UnitName(NAME));
        for line in notes.map(|own| own.line).filter(|line| is_new(*line)) {
            all += 1;
            let at = (path.clone(), line);
            let was = tried.get(&at) == Some(&true);
            was_tried += u64::from(was);
            let Some(one) = ran.get(&at) else {
                continue;
            };
            known += 1;
            has_run += u64::from(*one);
            if *one || was {
                continue;
            }
            match found.last_mut() {
                Some((place, last))
                    if last.last + 1 == line && place.path.as_ref() == Some(&file.path) =>
                {
                    last.last = line;
                }
                _ => found.push((
                    Place::lines(&Arc::clone(&file.path), LineRange::one(line)),
                    LineRange::one(line),
                )),
            }
        }
    }
    out.looked(ROW, all);
    if known < all {
        out.unknown(ROW, Gap::whole(Reason::NotReported));
    }
    for (place, lines) in found {
        let place = Place {
            lines: Some(lines),
            ..place
        };
        let text = format!(
            "no test ran it and no change of it was tried; of {all} changed lines of code {has_run} ran and {was_tried} were tried"
        );
        out.finding(ROW, Finding::new(place, text));
    }
    Ok(())
}
