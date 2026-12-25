//! `harness verify` with no tier: the one local command.
//!
//! It runs the steps of `[[fast]]` and the built-in checks of `[[full]]`, without those that wait
//! for CI, and names what only CI runs. `harness verify <step>...` runs the named steps of any
//! tier. Both run as the fast tier of a gates file made for the run, so its records, its reuse of
//! passes and its deadline are those of that tier. Named steps have only their own time limits.

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use super::plan_files;
use super::{
    ExitCode, HarnessError, Inputs, Level, Options, PlannedStep, Report, Selection, StepTime, Tier,
    Verdict, render, usage,
};
use crate::checks::CHECKS;
use crate::config::gates::{Action, GatesFile, PassReuse, Step};
use crate::verify::plan::Baseline;

/// A local run should take less time than this.
const TARGET: Duration = Duration::from_secs(60);

/// How the command line names the steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Form {
    /// `verify fast|full|scheduled`, for CI and older projects.
    Tier,
    /// `verify [<step>...]`.
    One,
}

/// True for a word that names a step. A step that has the name of a tier needs `--step`.
pub(super) fn is_step(form: Form, word: &str) -> bool {
    form == Form::One && !word.starts_with('-') && Tier::parse(word).is_none()
}

/// Refuses the options of CI jobs, which name their tier.
pub(super) fn check(options: &Options) -> Result<(), HarnessError> {
    let for_ci = options.ci || options.level == Level::FromBase || options.shard.is_some();
    if options.form == Form::One && for_ci {
        return Err(usage(
            "`--ci`, `--from-base` and `--shard` need a tier first: `verify fast --ci` or \
             `verify full --ci`",
        ));
    }
    Ok(())
}

/// Which steps a made-up gates file takes.
#[derive(Clone, Copy)]
enum Take {
    /// What a plain run starts here.
    Local,
    /// What CI runs and a plain run can leave out.
    Ci,
    /// Every step, for a run that names some. The caller asked for them, so none waits for CI.
    Any,
}

impl Take {
    fn takes(self, tier: Tier, step: &Step) -> bool {
        let check = matches!(step.action, Action::Check(_));
        let local = !step.defer_to_ci && (tier == Tier::Fast || check);
        match self {
            Self::Any => true,
            Self::Local => tier != Tier::Scheduled && local,
            Self::Ci => tier != Tier::Scheduled && (!local || skips(step)),
        }
    }
}

/// True for a step that skips some files here. CI ignores such a `!` glob.
fn skips(step: &Step) -> bool {
    step.when_changed.iter().any(|glob| glob.starts_with('!'))
}

/// Marks the full step whose ID a different fast step has. An ID counts once in a run.
const SECOND: &str = " of [[full]]";

/// The full steps that [`made`] leaves out because a different fast step has the same ID.
fn second_steps(file: &GatesFile) -> impl Iterator<Item = Step> + '_ {
    let differs = |full: &&Step| {
        let mut fast = file.fast.iter().filter(|step| step.id == full.id);
        fast.next().is_some_and(|step| step != *full)
    };
    file.full.iter().filter(differs).map(|step| {
        let mut step = step.clone();
        step.id.push_str(SECOND);
        step.defer_to_ci = false;
        step
    })
}

/// `file` with the steps that `take` wants as its fast tier. The first step of an ID counts.
fn made(file: &GatesFile, take: Take) -> GatesFile {
    let mut seen = BTreeSet::new();
    let mut fast = Vec::new();
    for tier in [Tier::Fast, Tier::Full, Tier::Scheduled] {
        for step in tier
            .steps(file)
            .iter()
            .filter(|step| take.takes(tier, step))
        {
            if !seen.insert(&step.id) {
                continue;
            }
            let mut step = step.clone();
            if tier == Tier::Scheduled {
                // It looks at things outside the checkout.
                step.reuse = PassReuse::Never;
            }
            if !matches!(take, Take::Local) {
                step.defer_to_ci = false;
            }
            match take {
                Take::Local => {}
                Take::Ci => step.when_changed.retain(|glob| !glob.starts_with('!')),
                // Else a named step that no changed file selects gives a pass of nothing.
                Take::Any => step.when_changed.clear(),
            }
            fast.push(step);
        }
    }
    GatesFile {
        default_branch: file.default_branch.clone(),
        fast,
        full: Vec::new(),
        scheduled: Vec::new(),
    }
}

/// Plans a run with no tier.
pub(super) fn plan(
    root: &Path,
    inputs: &Inputs,
    options: &Options,
) -> Result<Vec<PlannedStep>, HarnessError> {
    let make = |file: &GatesFile| match (options.names_steps(), options.selection) {
        (true, _) => made(file, Take::Any),
        (false, Selection::Tier) => made(file, Take::Local),
        (false, Selection::PreCommit) => file.clone(),
    };
    let default;
    let baseline = match inputs.copy.baseline() {
        Baseline::Default(file) => {
            default = make(file);
            Baseline::Default(&default)
        }
        Baseline::Mismatch(file) => {
            default = make(file);
            Baseline::Mismatch(&default)
        }
        other @ (Baseline::Scaffold | Baseline::NoRef) => other,
    };
    let branch = make(&inputs.branch);
    let files = (&branch, baseline, CHECKS);
    plan_files((root, inputs, options), files, &options.filter)
}

/// The line that names the steps that this change needs and a plain run leaves out, in the order
/// of the gates file. `None` for a run of some steps. Without CI nobody else runs them, so the line
/// gives the command; `protected-diff` reads approvals on a forge and has no use there.
pub(super) fn left_out(
    root: &Path,
    inputs: &Inputs,
    options: &Options,
    planned: &[PlannedStep],
) -> Result<Option<String>, HarnessError> {
    if options.partial() && !options.names_steps() {
        return Ok(None);
    }
    let has_ci = inputs.snapshot.is_none() && inputs.project.forge.kind != "none";
    let mut file = made(&inputs.branch, Take::Ci);
    if options.names_steps() {
        file.fast.clear();
    }
    let named = |step: &Step| {
        let id = step.id.trim_end_matches(SECOND);
        !options.names_steps() || planned.iter().any(|entry| entry.step.id == id)
    };
    file.fast.extend(second_steps(&inputs.branch).filter(named));
    let files = (&file, Baseline::Default(&file), &[][..]);
    let rest = plan_files((root, inputs, options), files, &[])?;
    // A step that the branch moved to CI is in the plan as removed, and did not run. CI also runs
    // a step that skips the changed files here.
    let here = |id: &str| {
        let mut local = planned.iter().filter(|entry| entry.step.id == id);
        local.any(|entry| match entry.verdict {
            Verdict::Removed => false,
            Verdict::Run | Verdict::Lost(_) => true,
            Verdict::Skip(_) | Verdict::Defer | Verdict::CiUnavailable => !has_ci,
        })
    };
    let forge_only =
        |step: &Step| matches!(&step.action, Action::Check(id) if id == "protected-diff");
    let ids: Vec<String> = rest
        .into_iter()
        .filter(|entry| matches!(entry.verdict, Verdict::Run | Verdict::Lost(_)))
        .filter(|entry| has_ci || !forge_only(&entry.step))
        .map(|entry| entry.step.id)
        .filter(|id| !here(id))
        .collect();
    if ids.is_empty() {
        return Ok(None);
    }
    if !has_ci && ids.iter().any(|id| id.ends_with(SECOND)) {
        return Ok(Some(format!(
            "Not run, and this project has no CI: {}. Run `harness verify full`.",
            ids.join(", ")
        )));
    }
    if has_ci {
        return Ok(Some(format!("Only CI runs: {}.", ids.join(", "))));
    }
    let words = ids.iter().map(|id| match Tier::parse(id) {
        Some(_) => format!(" --step {id}"),
        None => format!(" {id}"),
    });
    Ok(Some(format!(
        "Not run, and this project has no CI: run `harness verify{}`.",
        words.collect::<String>()
    )))
}

/// Puts the scorecard before the line that counts the rows. Without room for more lines, it goes
/// into that line.
pub(super) fn add_scorecard(
    report: &mut Report,
    wall: Duration,
    steps: &[StepTime],
    left_out: Option<String>,
) {
    let result = if report.code == ExitCode::Success {
        "PASS"
    } else {
        "FAIL"
    };
    let limit = TARGET.as_secs();
    let target = if wall > TARGET {
        format!("over the {limit} s target")
    } else {
        format!("target {limit} s")
    };
    // Of equal times the first counts.
    let slowest = steps.iter().rev().max_by_key(|step| step.wall_ms);
    let slowest = slowest.map_or_else(String::new, |slowest| {
        let ms = u64::try_from(slowest.wall_ms).unwrap_or(u64::MAX);
        let seconds = Duration::from_millis(ms).as_secs_f64();
        format!(" Slowest: {} {seconds:.1} s.", slowest.step)
    });
    let wall = wall.as_secs_f64();
    let mut lines = vec![format!("{result} in {wall:.1} s, {target}.{slowest}")];
    lines.extend(left_out);
    let Some(total) = report.lines.pop() else {
        report.lines = lines;
        return;
    };
    if report.lines.len() + lines.len() < render::RUN_MAX {
        report.lines.append(&mut lines);
        report.lines.push(total);
    } else {
        report.lines.push(format!("{} {total}", lines.join(" ")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(lines: usize, code: ExitCode) -> Report {
        Report {
            lines: (0..lines).map(|line| format!("line {line}")).collect(),
            code,
        }
    }

    fn step(id: &str, wall_ms: u128) -> StepTime {
        StepTime {
            step: id.to_owned(),
            wall_ms,
            reused: false,
            deadline_before_start: false,
        }
    }

    #[test]
    fn the_scorecard_stands_before_the_counts() {
        let steps = [step("lint", 900), step("test", 12_340), step("doc", 12_340)];
        let mut passed = report(1, ExitCode::Success);
        let ci = Some("Only CI runs: heavy, audit.".to_owned());
        add_scorecard(&mut passed, Duration::from_millis(15_600), &steps, ci);
        assert_eq!(
            passed.lines,
            [
                "PASS in 15.6 s, target 60 s. Slowest: test 12.3 s.",
                "Only CI runs: heavy, audit.",
                "line 0"
            ]
        );
        let mut slow = report(1, ExitCode::Failed);
        add_scorecard(&mut slow, Duration::from_secs(75), &[], None);
        assert_eq!(slow.lines[0], "FAIL in 75.0 s, over the 60 s target.");
    }

    /// QM-102: a failing run prints at most [`render::RUN_MAX`] lines.
    #[test]
    fn a_full_page_keeps_its_length() {
        let mut full = report(render::RUN_MAX, ExitCode::Failed);
        let ci = Some("Only CI runs: heavy.".to_owned());
        add_scorecard(&mut full, Duration::from_secs(1), &[], ci);
        assert_eq!(full.lines.len(), render::RUN_MAX);
        let last = full.lines.last().unwrap();
        assert!(
            last.starts_with("FAIL in 1.0 s") && last.ends_with("line 39"),
            "{last}"
        );
    }
}
