//! `harness verify` with no tier: the one local command.
//!
//! It runs the steps of `[[fast]]` and the built-in checks of `[[full]]`, without those that wait
//! for CI, and names what only CI runs. `harness verify <step>...` runs the named steps of any
//! tier. Both run as the fast tier of a gates file made for the run, so its records, its reuse of
//! passes and its deadline are those of that tier. Named steps have only their own time limits.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Duration;

use super::{
    CrateScope, ExitCode, HarnessError, Inputs, Level, Options, PlannedStep, Report, Row, RowKind,
    Rows, RunInput, Selection, StepRecord, StepTime, Tier, Verdict, asking, render, usage,
};
use super::{plan_files, read_inputs_no_vcs};
use crate::checks::change_view::{View, one_line};
use crate::checks::measures::{self as measures_step, AfterRun, judge_after};
use crate::checks::{self, CHECKS};
use crate::commands::problem_line;
use crate::config::gates::{Action, GatesFile, Overlap, PassReuse, PreCommit, Step};
use crate::measures::{self, Judged};
use crate::profile::{self, Line};
use crate::record::Finding;
use crate::verify::plan::{Baseline, History};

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

/// Refuses two different steps with one ID. A tier can tell them apart, and a run over all tiers
/// cannot: one would hide the other, or a built-in check that always runs would hide both.
pub(crate) fn check_ids(file: &GatesFile) -> Result<(), HarnessError> {
    let mut seen: BTreeMap<&str, Step> = BTreeMap::new();
    for tier in [Tier::Fast, Tier::Full, Tier::Scheduled] {
        for step in tier.steps(file) {
            let same = judged(step);
            let own = matches!(&step.action, Action::Check(id) if *id == step.id);
            let built_in = checks::find(CHECKS, &step.id).is_some_and(|entry| entry.harness);
            let other = if built_in && !own {
                "a built-in check"
            } else if seen.get(step.id.as_str()).is_some_and(|old| *old != same) {
                "a different step"
            } else {
                seen.insert(&step.id, same);
                continue;
            };
            return Err(HarnessError::Config {
                path: Path::new("harness").join("gates.toml"),
                line: None,
                message: format!(
                    "a step in [[{}]] has the ID `{}` of {other}, and `cargo xtask verify` runs \
                     an ID once; fix: give the step its own ID, here and in harness/quality.toml",
                    tier.name(),
                    step.id
                ),
            });
        }
    }
    Ok(())
}

/// `step` without the keys that say only when, where or how long it runs.
fn judged(step: &Step) -> Step {
    Step {
        defer_to_ci: false,
        ci_env: BTreeMap::new(),
        shard_args: Vec::new(),
        pre_commit: PreCommit::default(),
        timeout_s: None,
        overlap: Overlap::Never,
        reuse: PassReuse::Never,
        ..step.clone()
    }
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
    if options.selection == Selection::Tier {
        check_ids(&inputs.branch)?;
    }
    let branch = make(&inputs.branch);
    let files = (&branch, baseline, CHECKS);
    plan_files((root, inputs, options), files, &options.filter)
}

/// True when `verify` always names a step here that waits for CI, because no CI runs it. Such a
/// repo has no Git. A gates file that does not load gets a run, which says why.
pub(super) fn waits_for_ci(root: &Path, options: &Options) -> bool {
    let waits = |step: &Step| step.defer_to_ci && !forge_only(step);
    let whole = !options.names_steps() && options.selection == Selection::Tier;
    whole
        && GatesFile::load(root).map_or(true, |file| file.fast.iter().chain(&file.full).any(waits))
}

/// True for the check that reads approvals on a forge.
fn forge_only(step: &Step) -> bool {
    matches!(&step.action, Action::Check(id) if id == "protected-diff")
}

/// The named steps that examined nothing or did not finish, each with the reason. The rows decide,
/// since a check can skip itself after it started. A caller who names a step must not read a pass
/// of nothing. A gate run fails on some of these rows, and those need no second line.
pub(super) fn not_run(options: &Options, planned: &[PlannedStep], rows: &[Row]) -> Option<String> {
    if !options.names_steps() {
        return None;
    }
    let of = |row: &Row, id: &str| {
        let rest = row.id.strip_prefix(id);
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('@'))
    };
    let mut seen = BTreeSet::new();
    let mut steps = Vec::new();
    for id in options.filter.iter().filter(|id| seen.insert(*id)) {
        let idle =
            |row: &Row| matches!(row.kind, RowKind::Skip | RowKind::Defer | RowKind::GateDiff);
        let open = |row: &&Row| {
            let open = row.did_not_finish || row.kind == RowKind::Unknown;
            of(row, id) && open && (options.rows == Rows::ReportOnly || !row.kind.fails())
        };
        let unfinished = rows.iter().find(open);
        let mut own = rows.iter().filter(|row| of(row, id));
        if unfinished.is_none() && own.any(|row| !idle(row)) {
            continue;
        }
        let removed =
            |entry: &PlannedStep| entry.step.id == *id && entry.verdict == Verdict::Removed;
        let skipped = || {
            let mut rows = rows.iter();
            rows.find(|row| of(row, id) && row.kind == RowKind::Skip)
        };
        let shown = unfinished.or_else(skipped);
        let why = if let Some(line) = shown.and_then(|row| row.lines.first()) {
            line.as_str()
        } else if planned.iter().any(removed) {
            "this branch removed it"
        } else if options.selection == Selection::PreCommit {
            "`--pre-commit` leaves it out"
        } else {
            "this run left it out"
        };
        steps.push(format!("{id} ({why})"));
    }
    (!steps.is_empty()).then(|| format!("Not run: {}.", steps.join(", ")))
}

/// Selects every unit when the change selects none, for a run of named steps. The caller asked
/// for them, as with `when_changed`.
pub(super) fn select_units(options: &Options, inputs: &mut Inputs) {
    if options.names_steps() && inputs.packages.is_empty() {
        let names = |lib: bool| {
            let units = inputs.workspace.iter().filter(|unit| unit.has_lib || !lib);
            units.map(|unit| unit.name.clone()).collect()
        };
        (inputs.packages, inputs.lib_packages) = (names(false), names(true));
    }
}

/// The start of the line that tells what to run when no CI does.
pub(super) const NO_CI: &str = "Not run, and no CI runs them: run ";

/// The line that names the steps that this change needs and this run leaves out, in the order of
/// the gates file. `None` for a run of named steps. Without CI, or while `ci_is_down`, nobody else
/// runs them, so the line gives the command; `protected-diff` reads approvals on a forge and has
/// no use there. Without Git nothing records which of them saw this change, so it names each.
pub(super) fn left_out(
    root: &Path,
    inputs: &Inputs,
    options: &Options,
    (planned, ci_is_down): (&[PlannedStep], bool),
) -> Result<Option<String>, HarnessError> {
    if options.names_steps() || options.selection != Selection::Tier {
        return Ok(None);
    }
    let has_git = inputs.snapshot.is_none();
    let has_ci = has_git && !ci_is_down && inputs.project.forge.kind != "none";
    let mut file = made(&inputs.branch, Take::Ci);
    let default = match inputs.copy.baseline() {
        Baseline::Default(old) | Baseline::Mismatch(old) => made(old, Take::Ci),
        Baseline::Scaffold | Baseline::NoRef => file.clone(),
    };
    // The file holds none of the `--skip` steps that run here, and would refuse their IDs.
    let mut all = Options {
        skip: Vec::new(),
        ..options.clone()
    };
    let every;
    let inputs = if has_git {
        inputs
    } else {
        for step in &mut file.fast {
            step.when_changed.clear();
        }
        all.crates = CrateScope::AllUnits;
        let project = inputs.project.clone();
        every = read_inputs_no_vcs(root, &all, project, inputs.place)?;
        &every
    };
    let files = (&file, Baseline::Default(&default), &[][..]);
    let rest = plan_files((root, inputs, &all), files, &[])?;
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
    let ids: Vec<String> = rest
        .into_iter()
        .filter(|entry| matches!(entry.verdict, Verdict::Run | Verdict::Lost(_)))
        .filter(|entry| has_ci || !forge_only(&entry.step))
        .map(|entry| entry.step.id)
        .filter(|id| !here(id) && !options.skip.contains(id))
        .collect();
    if ids.is_empty() {
        return Ok(None);
    }
    if has_ci {
        return Ok(Some(format!("Only CI runs: {}.", ids.join(", "))));
    }
    let words = ids.iter().map(|id| match Tier::parse(id) {
        Some(_) => format!(" --step {id}"),
        None => format!(" {id}"),
    });
    let words = words.collect::<String>();
    Ok(Some(format!("{NO_CI}`cargo xtask verify{words}`.")))
}

/// The last lines of a run and its profile. A plain run says what the change made worse. After a
/// failed step only the place of the profile is shown: the failure comes first. A finding that the
/// list has leaves the row of its step. Each other step keeps its row, because nobody knows whether
/// the change caused what it says. It never changes how a row counts.
pub(super) fn last_lines(
    run: &RunInput<'_>,
    inputs: &Inputs,
    options: &Options,
    (records, rows): (&[StepRecord], &mut [Row]),
) -> Vec<String> {
    let after = judge_after(run.context, records);
    let results = after.as_ref().map(AfterRun::results);
    if let Some(results) = results {
        let steps = rows.iter_mut().filter(|row| row.id == measures_step::ID);
        let steps = steps.filter(|row| row.kind == RowKind::Report);
        steps.for_each(|row| row.report_findings = Some(profile::made_worse(results)));
    }
    let finish = |view: Option<&[Line]>| profile::finish(results, run.run_dir, view);
    let is_failed = rows.iter().any(|row| row.kind.fails());
    if options.form != Form::One || is_failed || options.selection != Selection::Tier {
        return finish(None);
    }
    if let Some(results) = results {
        // What an adapter found stands in the list when its row does. A weak row is only counted.
        let asks = |record: &&StepRecord| {
            let own = run.planned.iter().find(|own| own.step.id == record.step);
            own.is_some_and(|own| asking::is_question(&own.step))
        };
        let asked = records.iter().filter(asks);
        asked.for_each(|record| {
            leave_to_list(record, rows, |finding| is_listed(results.judged, finding));
        });
    }
    if options.names_steps() {
        return finish(Some(&[]));
    }
    match change_view(run, inputs, records) {
        Ok(Some(view)) => {
            let held = records.iter().filter(|record| view.holds(record));
            held.for_each(|record| leave_to_list(record, rows, |_| true));
            finish(Some(&view.findings()))
        }
        Ok(None) => finish(Some(&[])),
        Err(why) => {
            let what = match results {
                // The rows go on without them.
                Some(_) => "The older checks of the change",
                None => "What this change made worse",
            };
            let mut lines = vec![format!("{what}: not measured, {why}")];
            lines.extend(finish(Some(&[])));
            lines
        }
    }
}

/// True for a finding of an adapter whose row has lines of its own in the list. The parser `facts`
/// starts each message with the name of the row.
fn is_listed(judged: &[Judged], finding: &Finding) -> bool {
    let name = finding.message.split(':').next();
    let mut rows = judged
        .iter()
        .filter(|own| own.level >= measures::Level::Medium);
    rows.any(|own| Some(own.row.0) == name)
}

/// Takes the findings of `record` that the list has out of its row. The row keeps what no list has:
/// each other finding, that the step did not finish, or which files it did not read, with the place
/// of its log.
fn leave_to_list(record: &StepRecord, rows: &mut [Row], is_listed: impl Fn(&Finding) -> bool) {
    let missed = record.expected.is_some_and(|all| all > record.examined);
    let is_whole = record.unread.is_empty() && !missed && record.findings.iter().all(&is_listed);
    for row in rows.iter_mut().filter(|row| row.id == record.step) {
        if row.did_not_finish || row.kind.fails() {
            continue;
        }
        if is_whole {
            row.lines.truncate(1);
            continue;
        }
        let findings = record.findings.iter().filter(|one| is_listed(one));
        let listed: Vec<String> = findings.map(|one| problem_line(&row.id, one)).collect();
        row.lines.retain(|line| !listed.contains(line));
    }
}

/// Puts the last lines before the line that counts the rows. The report of a failed run can be
/// full: its rows count more, and the profile is written anyway.
pub(super) fn add_view(report: &mut Report, view: Vec<String>) {
    let last = report.lines.len().saturating_sub(1);
    let fits = report.lines.len() + view.len() < render::RUN_MAX;
    if fits || report.code == ExitCode::Success {
        report.lines.splice(last..last, view);
    }
}

/// What the checks before the engine found, or why nobody can say it. `None` at the tip of the
/// default branch, where no change is.
fn change_view(
    run: &RunInput<'_>,
    inputs: &Inputs,
    records: &[StepRecord],
) -> Result<Option<View>, String> {
    if let Some(why) = &inputs.first_run {
        return Err(why.clone());
    }
    let base = match (&inputs.merge_base, inputs.history) {
        (Some(base), _) => base,
        (None, History::LocalTip) => "HEAD",
        (None, History::DefaultTip) => return Ok(None),
        (None, History::AsFound) => return Err("no merge base".to_owned()),
        (None, History::Snapshot | History::RecoverSnapshot) => {
            return Err("no version control".to_owned());
        }
    };
    let view = View::read(run.context, base, records);
    view.map(Some).map_err(|error| one_line(&error.to_string()))
}

/// Puts the scorecard before the line that counts the rows. Without room for more lines, it goes
/// into that line.
pub(super) fn add_scorecard(
    report: &mut Report,
    wall: Duration,
    steps: &[StepTime],
    (not_run, left_out): (Option<String>, Option<String>),
) {
    let result = match (report.code, &not_run) {
        (ExitCode::Success, None) => "PASS",
        (ExitCode::Success, Some(_)) => "INCOMPLETE",
        _ => "FAIL",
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
    lines.extend(not_run);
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
        add_scorecard(
            &mut passed,
            Duration::from_millis(15_600),
            &steps,
            (None, ci),
        );
        assert_eq!(
            passed.lines,
            [
                "PASS in 15.6 s, target 60 s. Slowest: test 12.3 s.",
                "Only CI runs: heavy, audit.",
                "line 0"
            ]
        );
        let mut slow = report(1, ExitCode::Failed);
        add_scorecard(&mut slow, Duration::from_secs(75), &[], (None, None));
        assert_eq!(slow.lines[0], "FAIL in 75.0 s, over the 60 s target.");
    }

    /// A medium row has its lines in the list, and a weak one only a number.
    #[test]
    fn the_row_of_an_adapter_keeps_what_the_list_only_counts() {
        let finding = |row: &str| Finding {
            qm: "QM-01".to_owned(),
            path: Some("a.py".into()),
            line: Some(1),
            value: None,
            limit: None,
            message: format!("{row}: F841: never used"),
            fix: "fix the cause".to_owned(),
        };
        let judged = [
            ("strong-one", measures::Level::Medium),
            ("weak-one", measures::Level::Weak),
        ];
        let judged = judged.map(|(row, level)| Judged {
            row: measures::MeasureId(row),
            level,
            outcome: crate::engine::answer::Outcome::NotHere,
            crossings: Vec::new(),
        });
        let left = |names: &[&str]| {
            let record = StepRecord {
                findings: names.iter().map(|name| finding(name)).collect(),
                ..StepRecord::new("lint", crate::record::StepState::Ok)
            };
            let lines = record.findings.iter().map(|one| problem_line("lint", one));
            let first = std::iter::once("summary".to_owned());
            let mut rows = [Row {
                lines: first.chain(lines).collect(),
                id: "lint".to_owned(),
                kind: RowKind::Report,
                report_findings: None,
                did_not_finish: false,
            }];
            leave_to_list(&record, &mut rows, |one| is_listed(&judged, one));
            let [row] = rows;
            row.lines
        };
        assert_eq!(left(&["strong-one"]), ["summary"]);
        let weak = problem_line("lint", &finding("weak-one"));
        assert_eq!(left(&["strong-one", "weak-one"]), ["summary", &weak]);
    }

    /// QM-102: a failing run prints at most [`render::RUN_MAX`] lines.
    #[test]
    fn a_full_page_keeps_its_length() {
        let mut full = report(render::RUN_MAX, ExitCode::Failed);
        let ci = Some("Only CI runs: heavy.".to_owned());
        add_scorecard(&mut full, Duration::from_secs(1), &[], (None, ci));
        assert_eq!(full.lines.len(), render::RUN_MAX);
        let last = full.lines.last().unwrap();
        assert!(
            last.starts_with("FAIL in 1.0 s") && last.ends_with("line 39"),
            "{last}"
        );
    }
}
