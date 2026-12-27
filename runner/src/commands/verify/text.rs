//! What a run says ([`crate::message`]), from the rows of its steps.

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use super::{ExitCode, Form, Options, Row, RowKind, Rows, Selection, StepTime, Tier};
use crate::message::{Block, CHANGE, Ending, Level, Problem, RunText, Verdict, count};
use crate::profile::Finished;
use crate::verify::render::{Shown, short_path};

/// A longer run names its slowest checks.
const LONG: Duration = Duration::from_secs(60);

/// How many of them.
const SLOWEST: usize = 3;

/// The rows that no step of the project made. Nobody can run them again by name.
const MADE_UP: [&str; 2] = ["staged", "code"];

/// The name of the merge-base run when nobody knows which of its checks failed. The name of its
/// branch follows.
pub(super) const OTHER_CHECKS: &str = "the checks of";

const REPAIR: &str = "repair them, or say in the pull request why they stay";

/// The reason of a step that compares with the default branch and cannot.
const NO_BASE: &str = "no merge base";

/// And when the default branch is not known.
const NO_REF: &str = "no default-branch ref";

/// What the measures say at the end of a run.
#[derive(Debug, Default)]
pub(super) struct Measured {
    pub(super) finished: Finished,
    /// How many findings of the change block nothing.
    pub(super) count: usize,
    /// Why nobody can say what the change made worse.
    pub(super) unknown: Option<String>,
}

/// The configured name of a step, without the unit.
fn base(id: &str) -> &str {
    id.split_once('@').map_or(id, |(id, _)| id)
}

/// True when a step that needs a commit to compare with says that there is none.
pub(super) fn is_told(rows: &[Row]) -> bool {
    let reasons = [NO_BASE, NO_REF, crate::vcs::NO_VCS];
    let mut skipped = rows.iter().filter(|row| row.kind == RowKind::Skip);
    skipped.any(|row| {
        let mut lines = row.lines.iter();
        lines.any(|line| reasons.iter().any(|reason| line.contains(reason)))
    })
}

/// A reason in the words of the screen. `first_run` says why there is nothing to compare with.
pub(super) fn reason(text: &str, first_run: Option<&str>) -> String {
    let same = match text {
        NO_BASE | NO_REF => {
            return first_run.map_or_else(
                || "nothing to compare with".to_owned(),
                |why| format!("nothing to compare with: {why}"),
            );
        }
        "no changed path matches" => "no matching file changed",
        "no unit selected" => "no part of the project changed",
        "another step covers it" => "another check covers it",
        crate::vcs::NO_VCS => "no version control",
        other => other,
    };
    same.replace(NO_BASE, "nothing to compare with")
}

/// The words that name the steps `ids` on a command line.
pub(super) fn words<'a>(ids: impl IntoIterator<Item = &'a str>) -> String {
    let word = |id: &str| match Tier::parse(id) {
        Some(_) => format!(" --step {id}"),
        None => format!(" {id}"),
    };
    ids.into_iter().map(word).collect()
}

/// The problems of `row`, or `None` when it has none.
fn block(row: &Row, level: Level) -> Option<Block> {
    let Shown {
        problems,
        notes,
        helps,
        log,
        ..
    } = row.shown.clone();
    (!problems.is_empty()).then(|| Block {
        level,
        problems,
        log,
        notes,
        helps,
        ..Block::default()
    })
}

fn label(row: &Row) -> (String, String) {
    let result = if row.shown.result.is_empty() {
        "failed"
    } else {
        &row.shown.result
    };
    (row.id.clone(), result.to_owned())
}

/// The text of a run with `rows`. `not_run` has the steps that somebody asked for and that have no
/// result, each with the reason, and `first_run` says why there is nothing to compare with.
pub(super) fn of_rows(
    run_dir: &Path,
    options: &Options,
    rows: &[Row],
    (not_run, first_run): (&[(String, String)], Option<&str>),
) -> RunText {
    let is_core = |row: &Row| options.core_reports.contains(&row.id);
    let mut text = RunText {
        folder: Some(short_path(run_dir)),
        ..RunText::default()
    };
    let verdict = &mut text.verdict;
    if options.rows == Rows::ReportOnly {
        verdict.ending = Ending::OnlyReported;
    }
    verdict.not_run = not_run.iter().map(|(id, _)| id.clone()).collect();
    let mut warnings = Vec::new();
    for row in rows {
        let is_open = verdict.not_run.iter().any(|id| id == base(&row.id));
        match row.kind {
            RowKind::Fail | RowKind::Unknown if !is_core(row) => {
                verdict.failed.push(label(row));
                text.blocks.extend(block(row, Level::Error));
                continue;
            }
            RowKind::Fail | RowKind::Unknown => {
                verdict.warned.push(label(row));
                let own = block(row, Level::Warning);
                warnings.extend(own.map(|mut own| {
                    own.notes.push(OF_BRANCH.to_owned());
                    own
                }));
                continue;
            }
            // The merge-base run has said what this step finds.
            RowKind::Pass | RowKind::Report if is_core(row) => continue,
            RowKind::Pass | RowKind::Report => {}
            RowKind::Skip => {
                add_skip(&mut text.not_run, &row.id, row_reason(row), first_run);
                continue;
            }
            RowKind::Defer => {
                text.only_ci.push(row.id.clone());
                continue;
            }
            RowKind::GateDiff => continue,
        }
        if !is_open && !row.did_not_finish {
            verdict.passed += 1;
        }
        if !row.shown.result.is_empty() {
            verdict.warned.push(label(row));
        }
        if let Some(own) = block(row, Level::Warning) {
            warnings.push(own);
        } else {
            let notes = row.shown.notes.iter();
            let notes = notes.map(|note| format!("{}: {note}", row.id));
            text.notes.extend(notes);
        }
    }
    text.blocks.append(&mut warnings);
    text.blocks.sort_by_key(|block| {
        let first = block.problems.first().and_then(|one| one.check.as_deref());
        (block.level == Level::Warning, first != Some("secrets"))
    });
    for (id, why) in not_run {
        let is_said = |(_, ids): &(String, Vec<String>)| ids.iter().any(|own| base(own) == id);
        let has_block = rows
            .iter()
            .any(|row| base(&row.id) == id && row.did_not_finish);
        if !text.not_run.iter().any(is_said) && !has_block {
            add_skip(&mut text.not_run, id, why, first_run);
        }
    }
    text
}

/// Adds how to run only the failed checks again, before every other help.
pub(super) fn add_again(text: &mut RunText, options: &Options) {
    text.helps.splice(0..0, again(options, &text.verdict));
}

const OF_BRANCH: &str = "only the check as this branch has it says so; the one that counts passed";

fn row_reason(row: &Row) -> &str {
    row.lines.first().map_or("no reason given", String::as_str)
}

fn add_skip(groups: &mut Vec<(String, Vec<String>)>, id: &str, why: &str, first_run: Option<&str>) {
    let why = reason(why, first_run);
    match groups.iter_mut().find(|(own, _)| *own == why) {
        Some((_, ids)) => ids.push(id.to_owned()),
        None => groups.push((why, vec![id.to_owned()])),
    }
}

/// How to run only the failed checks again.
fn again(options: &Options, verdict: &Verdict) -> Option<String> {
    let mut seen = BTreeSet::new();
    let failed = verdict.failed.iter().map(|(id, _)| base(id));
    let failed: Vec<&str> = failed
        .filter(|id| !MADE_UP.contains(id) && !id.starts_with(OTHER_CHECKS))
        .filter(|id| seen.insert(*id))
        .collect();
    if failed.is_empty() {
        return None;
    }
    let these = if failed.len() == 1 {
        "this check"
    } else {
        "these checks"
    };
    let staged = if options.staged { " --staged" } else { "" };
    let words = words(failed);
    Some(format!(
        "run only {these} again: `cargo xtask verify{words}{staged}`"
    ))
}

/// Adds what the measures found. `step` is the ID of their step when the run has it.
pub(super) fn add_measures(text: &mut RunText, measured: Measured, step: Option<&str>) {
    let Measured {
        finished,
        count: number,
        unknown,
    } = measured;
    let check = step.map(str::to_owned);
    let profile = finished.profile.as_deref().map(short_path);
    if number > 0 {
        let name = check.clone().unwrap_or_else(|| CHANGE.to_owned());
        text.verdict.warned.push((name, count(number, "finding")));
    }
    let repair = if finished.found.len() == 1 {
        "repair it, or say in the pull request why it stays"
    } else {
        REPAIR
    };
    let problem = |line: &crate::profile::Line| Problem {
        check: check.clone(),
        fact: line.fact(),
        helps: vec![repair.to_owned()],
        ..Problem::default()
    };
    if !finished.found.is_empty() {
        let (worse, open) = (finished.worse, finished.found.len() - finished.worse);
        let together = match (worse, open) {
            (0, open) => format!(
                "{}, and nobody knows whether this change made it worse",
                count(open, "finding")
            ),
            (worse, 0) => format!("this change made {} worse", count(worse, "place")),
            (worse, open) => format!(
                "this change made {} worse, and {open} more can be old",
                count(worse, "place")
            ),
        };
        text.blocks.push(Block {
            level: Level::Warning,
            problems: finished.found.iter().map(problem).collect(),
            together: Some(together),
            log: finished.log.as_deref().map(short_path),
            is_close: true,
            ..Block::default()
        });
    }
    let see = profile
        .as_ref()
        .map_or_else(String::new, |at| format!("; more: {at}"));
    let doubt = finished.doubt.map(|doubt| {
        let doubt = doubt.replace(NO_BASE, "nothing to compare with");
        format!("{doubt}{see}")
    });
    text.notes.extend(doubt);
    let unknown = unknown.map(|why| format!("what this change made worse is not known: {why}"));
    text.notes.extend(unknown);
    text.warnings.extend(finished.faults);
    text.warned_at = match &text.verdict.warned[..] {
        [(name, _)] if number > 0 && (name == CHANGE || name == super::one::MEASURES) => profile,
        [(name, _)] => {
            let of = |block: &&Block| {
                block.problems.first().and_then(|one| one.check.as_ref()) == Some(name)
            };
            text.blocks
                .iter()
                .find(of)
                .and_then(|block| block.log.clone())
        }
        _ => None,
    };
}

/// The slowest checks of a long run that passed, and that a named run is only a part.
pub(super) fn add_end(text: &mut RunText, options: &Options, code: ExitCode, steps: &[StepTime]) {
    if code != ExitCode::Success || options.rows == Rows::ReportOnly {
        return;
    }
    if options.form == Form::One && text.verdict.wall > LONG {
        let mut steps: Vec<&StepTime> = steps.iter().collect();
        steps.sort_by_key(|step| std::cmp::Reverse(step.wall_ms));
        let named = steps.iter().take(SLOWEST);
        let named = named.map(|step| format!("{} {} s", step.step, step.wall_ms.div_ceil(1000)));
        let named: Vec<String> = named.collect();
        text.notes
            .push(format!("slowest checks: {}", named.join(", ")));
    }
    if options.names_steps() && options.selection == Selection::Tier {
        let these = match options.filter.iter().collect::<BTreeSet<_>>().len() {
            1 => "this check".to_owned(),
            number => format!("these {number} checks"),
        };
        let note = format!("only {these} ran; before you hand over: `cargo xtask verify`");
        text.notes.push(note);
    }
}

#[cfg(test)]
mod tests;
