//! The unit `coverage`. Its rows stand in `measures/coverage.toml`.
//!
//! The adapter says which lines ran. Here they meet the change and the functions of the project.
//! A line that the report calls "not run" is a finding. A function that the report does not know
//! is unknown and never 0 %: it can be built only elsewhere, or the report is not whole.

mod changed_code;
mod error_ends;
mod outside;
mod ran;

use std::collections::BTreeMap;
use std::sync::Arc;

use super::changed::change_of;
use super::shape::functions::{bases, is_new};
use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::Notes;
use crate::engine::answer::{
    Amount, BaseValue, Finding, Gap, LineRange, Place, Reason, Rests, Sides, Value,
};
use crate::engine::facts::{FileText, Function, FunctionFlags, PathClass, RowRef};
use changed_code::{ChangedCode, ChangedFunction};
use error_ends::{Code, error_ends};
use ran::Ran;

/// The unit.
pub(super) const UNIT: Coverage = Coverage;

const NAME: &str = "coverage";

const LINES: MeasureId = MeasureId("line-coverage");
const ERRORS: MeasureId = MeasureId("error-paths-tested");
const FUNCTIONS: MeasureId = MeasureId("function-coverage");
const BRANCHES: MeasureId = MeasureId("branch-coverage");
const CRAP: MeasureId = MeasureId("crap");

/// Joins coverage reports with the change.
#[derive(Clone, Copy, Debug)]
pub(super) struct Coverage;

/// One row: its name, and what it says about one changed file.
type Answer = for<'a> fn(&View<'a>, &mut Answers<'_>, &ChangedCode<'a>) -> Result<(), Reason>;

const ROWS: &[(MeasureId, Answer)] = &[
    (LINES, lines),
    (ERRORS, errors),
    (FUNCTIONS, |view, answers, code| {
        functions(view, answers, code);
        Ok(())
    }),
    (BRANCHES, branches),
    (CRAP, crap),
];

impl Unit for Coverage {
    fn name(&self) -> UnitName {
        UnitName(NAME)
    }

    fn read(&self, file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
        if changed_code::is_script(file.language) {
            outside::note(file, notes)?;
        }
        Ok(())
    }

    fn run(&self, view: &View<'_>, answers: &mut Answers<'_>) -> Result<(), Reason> {
        for &(row, answer) in ROWS {
            let Some(evidence) = super::tool_reports::evidence(view, answers, row, NAME) else {
                continue;
            };
            // What one report calls "not run" can stand in the one that is missing.
            if evidence.left_out_of(row.0).next().is_some() {
                continue;
            }
            let ran = match Ran::new(evidence, row) {
                Ok(ran) => ran,
                Err(reason) => {
                    answers.unknown(row, Gap::whole(reason));
                    continue;
                }
            };
            if row == CRAP {
                answers.population(CRAP, untouched(view));
            }
            for file in &view.change()?.files {
                match ChangedCode::of(view, file, &ran) {
                    Ok(Some(code)) => {
                        code.unread().for_each(|gap| answers.unknown(row, gap));
                        answer(view, answers, &code)?;
                    }
                    Ok(None) => {}
                    Err(gap) => answers.unknown(row, gap),
                }
            }
        }
        Ok(())
    }
}

/// Lines of the change that never ran. Those that follow each other are one finding.
fn lines<'a>(
    view: &View<'a>,
    answers: &mut Answers<'_>,
    code: &ChangedCode<'a>,
) -> Result<(), Reason> {
    let in_part = code.known_in_part(view, |line| code.is_changed(line))?;
    for own in code.functions() {
        if own.is_doubtful() || in_part.contains(&own.row) {
            answers.unknown(LINES, own.gap(code));
        }
    }
    let mut outside = code.outside().filter(|own| own.runs());
    if let Some(own) = outside.find(|own| code.ran_at(own.line).is_none()) {
        answers.unknown(LINES, code.gap_at(own.line, Reason::NotReported));
    }
    for run in code.never_ran(view)? {
        let count = run.lines.len();
        let words = if count == 1 { "line" } else { "lines" };
        let text = format!("{count} new or changed {words} that no test ran");
        answers.finding(
            LINES,
            Finding::new(code.place(run.range(), run.function), text),
        );
    }
    Ok(())
}

/// Error endings of the change that never ran.
fn errors<'a>(
    view: &View<'a>,
    answers: &mut Answers<'_>,
    code: &ChangedCode<'a>,
) -> Result<(), Reason> {
    for own in code.functions() {
        if own.lines.is_empty() && own.function.counts.error_exits > 0 {
            answers.unknown(ERRORS, own.gap(code));
        }
    }
    let runs = code.never_ran(view)?;
    // One stretch that never ran is one finding, also when several errors end in it.
    let mut open: BTreeMap<usize, (u32, Option<&Function>)> = BTreeMap::new();
    // Gives the first line that leaves a doubt.
    let mut judge = |ends: &mut dyn Iterator<Item = (u32, bool, bool)>, function| {
        let mut doubt = None;
        for (line, is_shared, is_passed) in ends {
            if !code.is_changed(line) {
                continue;
            }
            let at = runs.partition_point(|run| run.range().last < line);
            let is_open = runs.get(at).is_some_and(|run| run.lines.contains(&line));
            if is_open && !is_passed {
                open.entry(at).or_insert((line, function));
            } else if code.ran_at(line) != Some(true) || is_shared {
                // The line ran, which says nothing about its second half.
                doubt = doubt.or(Some(line));
            }
        }
        doubt
    };
    for own in code.kept(view)? {
        let Some(function) = view.head().function(own.row) else {
            continue;
        };
        if function.flags.has(FunctionFlags::TEST) {
            continue;
        }
        let result = function.result.map(|name| view.head().name(name));
        let ends = error_ends(Code::of_function(own), result);
        let mut ends = ends.iter();
        let mut ends = ends
            .by_ref()
            .map(|end| (end.line, end.is_shared, end.is_passed));
        // One gap says enough: a function in Rust can have a `?` in each line.
        if let Some(line) =
            judge(&mut ends, Some(function)).filter(|_| !own_is_absent(code, own.row))
        {
            let place = code.place(LineRange::one(line), Some(function));
            answers.unknown(ERRORS, place.gap(Reason::PartUnread));
        }
    }
    let outside = code.outside().filter(|own| own.is_error());
    let mut outside = outside.map(|own| (own.line, own.is_shared(), own.is_passed()));
    if let Some(line) = judge(&mut outside, None) {
        answers.unknown(ERRORS, code.gap_at(line, Reason::PartUnread));
    }
    for (line, function) in open.into_values() {
        let place = code.place(LineRange::one(line), function);
        answers.finding(
            ERRORS,
            Finding::new(place, "an error path that no test ran"),
        );
    }
    Ok(())
}

/// True when the whole function has its gap already.
fn own_is_absent(code: &ChangedCode<'_>, row: RowRef) -> bool {
    let function = code.record.functions.get(row.row as usize);
    function.is_some_and(|function| code.lines_of(function.lines).is_empty())
}

/// Functions that others can use, that the change wrote and that no test enters.
fn functions(view: &View<'_>, answers: &mut Answers<'_>, code: &ChangedCode<'_>) {
    for own in code.functions() {
        if !own.function.flags.has(FunctionFlags::PUBLIC) {
            continue;
        }
        match own.is_entered() {
            Some(true) => {}
            Some(false) => {
                let place = code.place(LineRange::one(own.function.lines.first), None);
                let place = place.named(view.head().name(own.function.name));
                let text = "a function that other files can use and that no test enters";
                answers.finding(FUNCTIONS, Finding::new(place, text));
            }
            None => answers.unknown(FUNCTIONS, own.gap(code)),
        }
    }
}

/// Decisions in changed lines that ran and always went the same way.
fn branches<'a>(
    view: &View<'a>,
    answers: &mut Answers<'_>,
    code: &ChangedCode<'a>,
) -> Result<(), Reason> {
    let Some(seen) = code.seen else { return Ok(()) };
    let in_part = code.known_in_part(view, |line| code.is_changed(line))?;
    let mut decisions = code.outside().filter(|own| own.is_decision());
    let is_unknown = |line| seen.branches.is_empty() || code.ran_at(line).is_none();
    if let Some(own) = decisions.find(|own| is_unknown(own.line)) {
        answers.unknown(BRANCHES, code.gap_at(own.line, Reason::NotReported));
    }
    for own in code.functions() {
        // Go and stable Rust write no branches at all.
        let is_silent =
            seen.branches.is_empty() || own.lines.is_empty() || in_part.contains(&own.row);
        if is_silent && own.function.counts.cyclomatic() > 1 {
            answers.unknown(BRANCHES, own.gap(code));
        }
    }
    let mut lines: BTreeMap<u32, (u32, u32)> = BTreeMap::new();
    for ((line, _), ran) in &seen.branches {
        let (taken, all) = lines.entry(*line).or_default();
        *taken += u32::from(*ran);
        *all += 1;
    }
    let mut owners = code.owners();
    for (line, (taken, all)) in lines {
        // That a line never ran is what another row says. V8 writes only the ways that ran less often,
        // so a decision can have a single one, which never ran.
        if taken == all || !code.is_changed(line) || code.ran_at(line) != Some(true) {
            continue;
        }
        let function = owners.at(line);
        if function.is_some_and(|own| own.flags.has(FunctionFlags::TEST)) {
            continue;
        }
        let missed = all - taken;
        let text = format!("{missed} of the {all} reported ways out of this decision never ran");
        let place = code.place(LineRange::one(line), function);
        answers.finding(BRANCHES, Finding::new(place, text));
    }
    Ok(())
}

/// `v^2 * (1 - share)^3 + v`, where `share` is that of the lines of the body that ran.
fn crap<'a>(
    view: &View<'a>,
    answers: &mut Answers<'_>,
    code: &ChangedCode<'a>,
) -> Result<(), Reason> {
    let in_part = code.known_in_part(view, |_| true)?;
    let bases = bases(view)?;
    for own in code.functions() {
        let Some(score) = own.crap().filter(|_| !in_part.contains(&own.row)) else {
            answers.unknown(CRAP, own.gap(code));
            continue;
        };
        let place = code.place(LineRange::one(own.function.lines.first), Some(own.function));
        let now = RowRef {
            file: code.record.file,
            row: u32::try_from(own.row).unwrap_or(u32::MAX),
        };
        // The reports are those of the head alone.
        let before = is_new(bases, now, code.source).map(|is_new| {
            if is_new {
                BaseValue::Absent
            } else {
                BaseValue::Unknown(Reason::NoBaseReport)
            }
        });
        let sides = Sides {
            head: Value::exact(Amount::Number(score)),
            bases: before.collect(),
        };
        answers.value(CRAP, place, sides, Rests::OnPlace);
    }
    Ok(())
}

/// The functions of the product that the change leaves alone, each with the least score that it can
/// have. They show that the row looked, also when the change touches no function.
fn untouched<'a>(view: &View<'a>) -> impl Iterator<Item = f64> + use<'a> {
    let set = view.sources();
    let records = view.head().records().iter();
    let files = records.filter_map(move |record| {
        let file = set.file(record.file)?;
        (file.class == PathClass::Product).then(|| (record, change_of(set, &file.path)))
    });
    files.flat_map(|(record, change)| {
        let own = record.functions.iter().filter(move |own| {
            !own.flags.has(FunctionFlags::NO_BODY)
                && !own.flags.has(FunctionFlags::TEST)
                && change.is_none_or(|change| !change.touches(own.lines))
        });
        own.map(|own| f64::from(own.counts.cyclomatic()))
    })
}

impl ChangedFunction<'_> {
    fn gap(&self, code: &ChangedCode<'_>) -> Gap {
        Place::lines(&code.file.path, self.function.lines).gap(Reason::NotReported)
    }

    fn crap(&self) -> Option<f64> {
        let is_entered = self.is_entered()?;
        let all = u32::try_from(self.body().len())
            .ok()
            .filter(|all| *all > 0)?;
        let ran = self.body().iter().filter(|(_, ran)| is_entered && *ran);
        let ran = ran.count();
        let missed = 1.0 - f64::from(u32::try_from(ran).ok()?) / f64::from(all);
        let paths = f64::from(self.function.counts.cyclomatic());
        Some(paths * paths * missed.powi(3) + paths)
    }
}

impl ChangedCode<'_> {
    /// What the reader could not read of the changed lines.
    fn unread(&self) -> impl Iterator<Item = Gap> + '_ {
        let is_ours = |gap: &&Gap| gap.lines.is_none_or(|own| self.file.touches(own));
        self.record.gaps.iter().filter(is_ours).cloned()
    }

    fn gap_at(&self, line: u32, reason: Reason) -> Gap {
        Place::lines(&self.file.path, LineRange::one(line)).gap(reason)
    }

    fn place(&self, lines: LineRange, function: Option<&Function>) -> Place {
        let place = Place::lines(&Arc::clone(&self.file.path), lines);
        match function {
            Some(function) => place.named(self.name(function)),
            None => place,
        }
    }
}

#[cfg(test)]
mod tests;
