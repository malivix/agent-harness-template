//! Runs the units over one reading and judges their rows.
//!
//! Units run side by side, each on one thread and with its own answers. A unit that fails or
//! panics makes its own rows unknown and no other ones.

mod coverage;

use super::architecture;

use std::collections::BTreeMap;
use std::num::NonZero;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use super::{
    Answers, Crossing, Judged, MeasureId, Row, RowReport, RunWhen, UNITS, Unit, View, ViewParts,
};
use crate::engine::answer::{Claim, Coverage, Finding, Newness, Outcome, Reason, judge};
use crate::engine::facts::{Change, FactGroup, FactSet};
use crate::engine::{Limits, Work};
use coverage::Scopes;

/// The stack of a thread, as for the readers of the engine.
const STACK_BYTES: usize = 8 << 20;

/// The groups that exist only after the last step.
const LATE: &[FactGroup] = &[FactGroup::Evidence, FactGroup::Runs, FactGroup::Sessions];

/// True for a row that is due in the run `when`.
#[must_use]
pub fn is_due(row: &Row, when: RunWhen) -> bool {
    row.text.run <= when && !row.text.off
}

/// True for a row that is due in the run `when` and that the step `measures` can judge. The rows
/// that need the answers of programs or the results of this run come after the last step.
#[must_use]
pub fn is_due_in_step(row: &Row, when: RunWhen) -> bool {
    is_due(row, when) && !row.facts.has_any(LATE)
}

/// Answers `rows`, unit by unit, and judges them. The result is in the order of `rows` and does
/// not depend on the number of threads.
///
/// # Errors
///
/// [`Reason::NotBuilt`] for a row whose unit is not in [`UNITS`]. A unit that fails only makes
/// its own rows unknown.
pub fn run(parts: &ViewParts<'_>, rows: &[&Row], limits: &Limits) -> Result<Vec<Judged>, Reason> {
    let units: Vec<&dyn Unit> = UNITS.iter().map(|entry| entry.unit).collect();
    run_units(&units, parts, rows, limits)
}

/// As [`run`], with the units that answer.
///
/// # Errors
///
/// As [`run`].
pub(crate) fn run_units(
    units: &[&dyn Unit],
    parts: &ViewParts<'_>,
    rows: &[&Row],
    limits: &Limits,
) -> Result<Vec<Judged>, Reason> {
    let mut jobs = Vec::new();
    for &unit in units {
        let own = rows.iter();
        let own = own.filter(|row| row.unit == unit.name() && unit.builds(row.id));
        let own: Vec<&Row> = own.copied().collect();
        if !own.is_empty() {
            jobs.push((unit, own));
        }
    }
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        while let Some((unit, own)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
            done.extend(run_unit(*unit, parts, own, limits));
        }
        done
    };
    let mut reports: BTreeMap<MeasureId, RowReport> = on_threads(limits.threads, &work)
        .into_iter()
        .map(|report| (report.row, report))
        .collect();
    let scopes = Scopes::new(parts, limits);
    let mut overview = reports
        .contains_key(&architecture::ROW)
        .then(architecture::Overview::default);
    let judged = rows.iter().enumerate().map(|(index, row)| {
        // Nobody asked for the joins of a planned row, so its coverage would start them.
        let is_planned = |unit: &&dyn Unit| unit.name() == row.unit && !unit.builds(row.id);
        let (report, coverage) = if units.iter().any(is_planned) {
            let nothing = coverage::nothing(Reason::NotBuilt);
            (RowReport::silent(row.id), nothing)
        } else {
            let report = reports.remove(&row.id).ok_or(Reason::NotBuilt)?;
            let covered = scopes.of(row, &report);
            (report, covered)
        };
        let mut tally = architecture::Tally::default();
        let track = overview.is_some() && architecture::includes(row.id);
        let result = judged(
            row,
            report,
            &coverage,
            &parts.reading.sources.change,
            track.then_some(&mut tally),
        );
        if let Some(all) = &mut overview {
            all.keep(index, &result, &tally);
        }
        Ok(result)
    });
    let mut results = judged.collect::<Result<Vec<_>, Reason>>()?;
    if let Some(all) = overview {
        all.finish(&mut results);
    }
    Ok(results)
}

/// Runs one unit for its due rows.
fn run_unit(
    unit: &dyn Unit,
    parts: &ViewParts<'_>,
    rows: &[&Row],
    limits: &Limits,
) -> Vec<RowReport> {
    let facts = rows
        .iter()
        .fold(FactSet::default(), |all, row| all.with(row.facts));
    let steps = parts.reading.counts.tokens;
    let steps = steps.saturating_mul(limits.steps_per_token);
    let work = Work::new(steps.saturating_add(100_000), limits.deadline, facts);
    let view = View::new(*parts, work);
    // The answers of a unit that panicked are lost with it.
    let answered = catch_unwind(AssertUnwindSafe(|| {
        let mut answers = Answers::new(rows);
        let result = unit.run(&view, &mut answers);
        answers.finish(result, view.work())
    }));
    answered.unwrap_or_else(|_| Answers::new(rows).finish(Err(Reason::NotReported), view.work()))
}

fn exact_counts(sides: &crate::engine::answer::Sides) -> bool {
    use crate::engine::answer::{BaseValue, Bound, PairKind};
    sides.head.bound == Bound::Exact
        && !sides.bases.is_empty()
        && sides.bases.iter().all(|base| match base {
            BaseValue::Known { value, pair, .. } => {
                value.bound == Bound::Exact && *pair != PairKind::Guessed
            }
            BaseValue::Absent => true,
            BaseValue::Unknown(_) => false,
        })
}

/// Keep independent item gaps out of the list of unread lines. They cannot
/// hide other measurements even when both share one location in the file.
fn judge_items(
    row: &Row,
    mut answers: crate::engine::answer::RowAnswers,
    mut item_gaps: Vec<crate::engine::answer::Gap>,
    coverage: &Coverage,
) -> Outcome {
    // A validated function or independently matched operation stands on its own.
    // Keep source, revision and malformed report gaps in the ordinary judge.
    let independent = matches!(
        row.id.0,
        "mcdc-unique-cause"
            | "mcdc-masking"
            | "linearizability"
            | "dependency-fault-coverage"
            | "optional-became-critical"
            | "fault-visibility"
            | "cross-service-rule"
            | "operation-coverage"
            | "answers-off-contract"
            | "wrong-success-answers"
            | "claims-with-proof"
            | "copied-oracle"
            | "seen-red"
            | "right-code-lost"
    ) && !answers.findings.is_empty();
    if answers.values.is_empty() && !independent && !item_gaps.is_empty() {
        answers.gaps.append(&mut item_gaps);
    }
    let mut outcome = judge(row.text.claim, row.looks_at(), answers, coverage);
    if !item_gaps.is_empty() {
        if independent && let Outcome::Found { bound, .. } = &mut outcome {
            *bound = bound.with_part_missing();
        }
        if let Outcome::Unknown { why, .. } = &mut outcome {
            why.extend(item_gaps.iter().map(|g| g.reason));
            why.sort_unstable();
            why.dedup();
        }
        if let Outcome::Found { open, .. } | Outcome::Unknown { open, .. } = &mut outcome {
            open.append(&mut item_gaps);
        }
    }
    outcome
}

// The coverage target is absolute even after an earlier release fell short.
fn with_minimum(row: &Row, minimum: f64) -> super::Limit {
    let mut criterion = row.text.limit.clone();
    criterion.under = Some(minimum);
    if matches!(row.id.0, "slsa-level" | "goodput-under-overload")
        || criterion.kind == super::LimitKind::Declared
    {
        criterion.kind = super::LimitKind::Fixed;
    }
    criterion
}

// A type can report two independent quantities at the same place.
fn quantity(row: super::MeasureId, name: &str) -> &str {
    if matches!(row.0, "mpc-dac" | "dit-noc") {
        name.rsplit_once(' ').map_or(name, |(_, kind)| kind)
    } else {
        name
    }
}

fn compare_value(
    row: &Row,
    report: &RowReport,
    finding: &Finding,
    newness: &Newness,
    open: &[crate::engine::answer::Gap],
) -> Crossing {
    let limit = &row.text.limit;
    if row.id.0 == "calls-per-item" && !row.text.has_own_limit {
        return super::database_rig::calls_crossing(&finding.sides);
    }
    if limit.kind == super::LimitKind::New
        && let Some(&count) = report.newly_missing.get(&finding.place)
    {
        return if matches!(newness, Newness::New | Newness::Old) {
            limit.edge(crate::engine::answer::Value::count(count))
        } else {
            Crossing::NotComparable
        };
    }
    if let Some(&result) = report.declared_results.get(&finding.place) {
        return if finding.sides.head.bound == crate::engine::answer::Bound::Exact {
            result
        } else {
            Crossing::NotComparable
        };
    }
    if let Some(&minimum) = report.minimums.get(&finding.place) {
        return with_minimum(row, minimum).crossing(&finding.sides, &report.population);
    }
    let population = finding
        .place
        .name
        .as_deref()
        .and_then(|name| report.by_name.get(quantity(row.id, name)))
        .unwrap_or(&report.population);
    let upper = &report.upper_population;
    if !upper.is_empty() && (!open.is_empty() || upper.len() != population.len()) {
        return Crossing::NotComparable;
    }
    compare_populations(limit, finding, population, upper)
}

fn judged(
    row: &Row,
    mut report: RowReport,
    coverage: &Coverage,
    change: &Change,
    tally: Option<&mut architecture::Tally>,
) -> Judged {
    let mut outcome = judge_items(
        row,
        std::mem::take(&mut report.answers),
        std::mem::take(&mut report.item_gaps),
        coverage,
    );
    if (!report.notes.is_empty() || !report.newly_missing.is_empty())
        && let Outcome::Found { rows, open, .. } = &mut outcome
    {
        for (finding, newness) in rows {
            // Only a comparison of individual members can establish that a
            // gap is new when another gap disappears in the same change.
            if let Some(&count) = report.newly_missing.get(&finding.place)
                && open.is_empty()
                && exact_counts(&finding.sides)
            {
                *newness = if count > 0 {
                    Newness::New
                } else {
                    Newness::Old
                };
            }
            if let Some(text) = report.notes.remove(&finding.place) {
                finding.text = text;
            }
        }
    }
    let crossings = match &outcome {
        Outcome::Found {
            rows: found, open, ..
        } => {
            let limit = &row.text.limit;
            let crossing = |(finding, newness): &(Finding, Newness)| match row.text.claim {
                _ if report.informational.contains(&finding.place) => Crossing::NoMark,
                Claim::Value => compare_value(row, &report, finding, newness, open),
                Claim::Presence | Claim::Absence => match newness {
                    Newness::NotAsked if !can_be_of(change, finding) => Crossing::NotComparable,
                    Newness::NotAsked | Newness::New | Newness::Old | Newness::NotKnown(_) => {
                        limit.crossing_of_finding(newness)
                    }
                },
            };
            architecture::collect(found.iter().map(crossing), tally)
        }
        Outcome::Clear { .. }
        | Outcome::Unchanged { .. }
        | Outcome::NoneNew { .. }
        | Outcome::Unknown { .. }
        | Outcome::NotHere => Vec::new(),
    };
    Judged {
        row: row.id,
        level: row.level(),
        outcome,
        crossings,
        test_only: report.test_only,
        declared_breaks: report.declared_breaks,
        covered_by_default: report.covered_by_default,
        startup: report.startup,
        library_choices: report.library_choices,
        test_runs: report.test_runs,
    }
}

/// When the ranks have bounds, both must lead to the same decision.
fn compare_populations(
    limit: &super::Limit,
    finding: &Finding,
    population: &[f64],
    upper: &[f64],
) -> Crossing {
    let result = limit.crossing(&finding.sides, population);
    if upper.is_empty() || limit.crossing(&finding.sides, upper) == result {
        result
    } else {
        Crossing::NotComparable
    }
}

/// False for a finding in a file that the change does not touch, and for each one when nobody knows
/// the change. A row that does not look at the base cannot call it new then.
fn can_be_of(change: &Change, finding: &Finding) -> bool {
    let is_in = |path: &Arc<Path>| {
        let mut files = change.files.iter();
        files.any(|file| file.path == *path || file.old_path.as_ref() == Some(path))
    };
    change.bases.is_ok() && finding.place.path.as_ref().is_none_or(is_in)
}

/// Calls `work` on up to `threads` threads, and here when the system gives none. It takes its
/// tasks from a queue that all share.
fn on_threads(threads: usize, work: &(dyn Fn() -> Vec<RowReport> + Sync)) -> Vec<RowReport> {
    let cores = thread::available_parallelism().map_or(1, NonZero::get);
    thread::scope(|scope| {
        let start = |_| {
            let builder = thread::Builder::new().stack_size(STACK_BYTES);
            builder.spawn_scoped(scope, work).ok()
        };
        let started: Vec<_> = (0..threads.min(cores)).map_while(start).collect();
        if started.is_empty() {
            return work();
        }
        let ended = started.into_iter().filter_map(|own| own.join().ok());
        ended.flatten().collect()
    })
}

#[cfg(test)]
mod tests;
