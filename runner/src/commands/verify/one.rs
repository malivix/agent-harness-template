//! `harness verify` with no tier: the one local command, and with `--ci` the one CI job.
//!
//! It runs the steps of `[[fast]]` and the built-in checks of `[[full]]`, without those that wait
//! for CI, and names what only CI runs. `harness verify <step>...` runs the named steps of any
//! tier. Both run as the fast tier of a gates file made for the run, so its records, its reuse of
//! passes and its deadline are those of that tier. Named steps have only their own time limits.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::text::Measured;
use super::{
    CrateScope, DefaultCopy, HarnessError, Inputs, Level, Options, PlannedStep, Row, RowKind,
    RunInput, Selection, StepRecord, Tier, Verdict, asking, usage,
};
use super::{plan_files, read_inputs_no_vcs};
use crate::checks::change_view::{View, one_line};
use crate::checks::measures::{self as measures_step, AfterRun, judge_after};
use crate::checks::{self, CHECKS, mutants};
use crate::commands::problem_line;
use crate::config::gates::{Action, GatesFile, Overlap, PassReuse, PreCommit, Step};
use crate::exit::ExitCode;
use crate::measures::{self, Judged};
use crate::mutants::Tries;
use crate::profile::{self, Line};
use crate::record::Finding;
use crate::verify::plan::{Baseline, History};
use crate::verify::render::{problem_of, result_of};

/// The step that judges the measures.
pub(super) const MEASURES: &str = measures_step::ID;

/// How the command line names the steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Form {
    /// `verify fast|full|scheduled`, for CI and older projects.
    Tier,
    /// `verify [<step>...]`.
    One,
    /// `verify --ci`: each step of `[[fast]]` and then of `[[full]]`, once. They run as the fast
    /// tier of a gates file made for the run, as with [`Form::One`].
    Whole,
}

/// True for a word that names a step. A step that has the name of a tier needs `--step`.
pub(super) fn is_step(form: Form, word: &str) -> bool {
    form == Form::One && !word.starts_with('-') && Tier::parse(word).is_none()
}

/// Refuses the options of CI jobs in a local run.
pub(super) fn check(options: &Options) -> Result<(), HarnessError> {
    let for_ci = options.level == Level::FromBase || options.shard.is_some();
    if options.form == Form::One && for_ci {
        return Err(usage("`--from-base` and `--shard` need `--ci`"));
    }
    if imports(options)
        && (!options.names_steps()
            || options.filter.len() != 1
            || options.selection != Selection::Tier
            || options.staged)
    {
        return Err(usage(
            "run `cargo xtask verify fetch-lists` by itself before measuring",
        ));
    }
    if options.tries == Tries::WholeChange && !(names_mutants(options) && options.names_steps()) {
        return Err(usage(
            "`--no-limit` belongs to one check: `cargo xtask verify mutants --no-limit`",
        ));
    }
    Ok(())
}

fn imports(options: &Options) -> bool {
    options.filter.iter().any(|id| id == checks::FETCH_LISTS)
}

fn names_mutants(options: &Options) -> bool {
    options.filter.iter().any(|id| id == mutants::ID)
}

/// Which steps a made-up gates file takes.
#[derive(Clone, Copy)]
enum Take {
    /// What a plain run starts here.
    Local,
    /// What CI runs and a plain run leaves out.
    Ci,
    /// What CI runs.
    Whole,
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
            Self::Ci => tier != Tier::Scheduled && !local,
            Self::Whole => tier != Tier::Scheduled,
        }
    }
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
            if !seen.insert(step.id.as_str()) {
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
            if matches!(take, Take::Any) {
                // Else a named step that no changed file selects gives a pass of nothing.
                step.when_changed.clear();
            }
            fast.push(step);
        }
    }
    if matches!(take, Take::Any) && !seen.contains(mutants::ID) {
        // A project whose gates file has none can name it too.
        fast.push(Step::report_of(mutants::ID));
    }
    if matches!(take, Take::Any) && !seen.contains(checks::FETCH_LISTS) {
        fast.push(Step {
            report_only: false,
            ..Step::report_of(checks::FETCH_LISTS)
        });
    }
    if matches!(take, Take::Whole) {
        // The checks of the runner take seconds, so their faults come before a build starts.
        fast.sort_by_key(|step| !matches!(&step.action, Action::Check(id) if id != "test-lists"));
    }
    GatesFile {
        default_branch: file.default_branch.clone(),
        fast,
        full: Vec::new(),
        scheduled: Vec::new(),
    }
}

/// Makes the steps of CI the fast tier of each gates file that the run compares.
pub(super) fn select_whole(options: &Options, inputs: &mut Inputs) -> Result<(), HarnessError> {
    if options.form != Form::Whole {
        return Ok(());
    }
    check_ids(&inputs.branch)?;
    inputs.branch = made(&inputs.branch, Take::Whole);
    inputs.tree_file = inputs
        .tree_file
        .as_ref()
        .map(|file| made(file, Take::Whole));
    if let DefaultCopy::Found(file) | DefaultCopy::Mismatch(file) = &mut inputs.copy {
        *file = made(file, Take::Whole);
    }
    Ok(())
}

/// Leaves out a step that runs the tests of an earlier one again. Older projects run the tests of
/// the changed crates in `[[fast]]` and of all crates in `[[full]]`. A push to the default branch
/// changes no crate more than another, so there the first of them runs all.
pub(super) fn skip_repeats(planned: &mut [PlannedStep]) {
    for at in 1..planned.len() {
        let (before, rest) = planned.split_at_mut(at);
        let own = &mut rest[0];
        let ran = before.iter().find(|old| {
            matches!(old.verdict, Verdict::Run | Verdict::Skip(_)) && repeats(&own.step, &old.step)
        });
        if let (Verdict::Run, Some(ran)) = (&own.verdict, ran) {
            own.verdict = Verdict::Skip(format!("`{}` runs these tests", ran.step.id));
        }
    }
}

/// True when `step` is `old` for all packages instead of the changed ones.
fn repeats(step: &Step, old: &Step) -> bool {
    let (
        Action::Program { program, args },
        Action::Program {
            program: first,
            args: some,
        },
    ) = (&step.action, &old.action)
    else {
        return false;
    };
    let whole: Vec<&String> = args.iter().filter(|arg| *arg != "--workspace").collect();
    let part: Vec<&String> = some.iter().filter(|arg| *arg != "{packages}").collect();
    program == first
        && step.dir == old.dir
        && whole.len() < args.len()
        && part.len() < some.len()
        && whole == part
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
    let planned = plan_files((root, inputs, options), files, &options.filter)?;
    // A core check from the default branch can replace a step when the
    // planner merges both files. Verify what would actually run.
    if imports(options)
        && !matches!(planned.as_slice(), [item]
        if matches!(&item.step.action, Action::Check(id) if id == checks::FETCH_LISTS)
            && item.verdict == Verdict::Run)
    {
        return Err(usage(
            "rename the project step `fetch-lists` before using the built-in import",
        ));
    }
    Ok(planned)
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
pub(super) fn forge_only(step: &Step) -> bool {
    matches!(&step.action, Action::Check(id) if id == "protected-diff")
}

/// The named steps that examined nothing or did not finish, each with the reason. The rows decide,
/// since a check can skip itself after it started. A caller who names a step must not read a pass
/// of nothing. A row that fails says so itself.
pub(super) fn not_run(
    options: &Options,
    planned: &[PlannedStep],
    rows: &[Row],
) -> Vec<(String, String)> {
    if !options.names_steps() {
        return Vec::new();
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
        let open = |row: &&Row| of(row, id) && row.did_not_finish && !row.kind.fails();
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
        steps.push((id.clone(), why.to_owned()));
    }
    steps
}

/// What a caller can name before the selection, including implicit checks and reports.
pub(super) fn candidates(file: &GatesFile) -> impl Iterator<Item = Step> + use<> {
    let steps = made(file, Take::Any)
        .fast
        .into_iter()
        .map(|step| (step, false));
    crate::verify::plan::harness_first(CHECKS, steps.collect())
        .into_iter()
        .map(|(step, _)| step)
}

/// Use the actual planned step when available, including a removed step from the base.
pub(super) fn unanswered(
    inputs: &Inputs,
    planned: &[PlannedStep],
    not_run: &[(String, String)],
) -> bool {
    let mut unfiltered = None;
    not_run.iter().any(|(id, _)| {
        let selected = planned
            .iter()
            .map(|plan| &plan.step)
            .find(|step| step.id == *id);
        if let Some(step) = selected {
            return !crate::verify::render::only_reports(step, &inputs.quality);
        }
        // A selection such as `--pre-commit` can leave a named step out of the plan.
        let all = unfiltered.get_or_insert_with(|| {
            let mut steps: Vec<_> = candidates(&inputs.branch).collect();
            if let Baseline::Default(file) | Baseline::Mismatch(file) = inputs.copy.baseline() {
                steps.extend(candidates(file));
            }
            steps
        });
        all.iter()
            .find(|step| step.id == *id)
            .is_none_or(|step| !crate::verify::render::only_reports(step, &inputs.quality))
    })
}

/// A missing tool already has its own exit code. Keep that and any actual failure.
pub(super) fn gate_code(rows: &[Row], verdict: &crate::message::Verdict) -> ExitCode {
    let code = crate::verify::render::code_of(rows);
    if code == ExitCode::Success && verdict.required_unanswered {
        ExitCode::Failed
    } else {
        code
    }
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

/// What a run leaves out that the change needs.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum LeftOut {
    /// CI runs these.
    ForCi(Vec<String>),
    /// Nobody else runs these.
    ForNobody(Vec<String>),
}

/// Plan the checks outside a local run, keeping reasons for the preview.
pub(super) fn ci_plan(
    root: &Path,
    inputs: &Inputs,
    options: &Options,
) -> Result<Vec<PlannedStep>, HarnessError> {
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
    let inputs = if inputs.snapshot.is_none() {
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
    plan_files((root, inputs, &all), files, &[])
}

/// The steps that this change needs and this run leaves out, in the order of the gates file. `None`
/// for a run of named steps. Without CI, or while `ci_is_down`, nobody else runs them;
/// `protected-diff` reads approvals on a forge and has no use there. Without Git nothing records
/// which of them saw this change, so it names each.
pub(super) fn left_out(
    root: &Path,
    inputs: &Inputs,
    options: &Options,
    (planned, ci_is_down): (&[PlannedStep], bool),
) -> Result<Option<LeftOut>, HarnessError> {
    if options.names_steps() || options.selection != Selection::Tier {
        return Ok(None);
    }
    let has_git = inputs.snapshot.is_none();
    let has_ci = has_git && !ci_is_down && inputs.project.forge.kind != "none";
    let rest = ci_plan(root, inputs, options)?;
    // A step that the branch moved to CI is in the plan as removed, and did not run.
    let here = |id: &str| {
        let mut local = planned.iter().filter(|entry| entry.step.id == id);
        local.any(|entry| match entry.verdict {
            Verdict::Removed => false,
            Verdict::Run | Verdict::Lost(_) | Verdict::Broken(_) | Verdict::Missing(_) => true,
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
    Ok(Some(if has_ci {
        LeftOut::ForCi(ids)
    } else {
        LeftOut::ForNobody(ids)
    }))
}

/// What the measures say, and the profile. A plain run says what the change made worse. After a
/// failed step it is only counted: the failure comes first. A finding that the
/// list has leaves the row of its step. Each other step keeps its row, because nobody knows whether
/// the change caused what it says. It never changes how a row counts.
pub(super) fn measured(
    run: &RunInput<'_>,
    inputs: &Inputs,
    options: &Options,
    (records, rows): (&[StepRecord], &mut [Row]),
) -> Measured {
    let after = judge_after(run.context, records);
    let results = after.as_ref().map(AfterRun::results);
    if let Some(results) = results {
        let steps = rows.iter_mut().filter(|row| row.id == measures_step::ID);
        let steps = steps.filter(|row| row.kind == RowKind::Report);
        steps.for_each(|row| row.report_findings = Some(profile::made_worse(results)));
    }
    let finish = |view: Option<&[Line]>| {
        let finished = profile::finish(results, run.run_dir, view);
        let count = match view {
            Some(_) => finished.found.len(),
            None => results.map_or(0, profile::shown_worse),
        };
        Measured {
            finished,
            count,
            unknown: None,
        }
    };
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
        Err(why) => Measured {
            unknown: (!super::text::is_told(rows)).then_some(why),
            ..finish(Some(&[]))
        },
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
            row.shown.result.clear();
            row.shown.problems.clear();
            continue;
        }
        let findings = record.findings.iter().filter(|one| is_listed(one));
        let lines: Vec<String> = findings.map(|one| problem_line(&row.id, one)).collect();
        row.lines.retain(|line| !lines.contains(line));
        let (listed, left): (Vec<_>, Vec<_>) =
            record.findings.iter().partition(|one| is_listed(one));
        let problems: Vec<_> = listed.iter().map(|one| problem_of(&row.id, one)).collect();
        row.shown.problems.retain(|one| !problems.contains(one));
        let is_count =
            row.shown.result.ends_with("finding") || row.shown.result.ends_with("findings");
        if is_count {
            row.shown.result = result_of(&left, record.examined);
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::count;
    use crate::verify::render::Shown;

    #[test]
    fn fetch_lists_is_an_explicit_step_only() {
        let header = "version = 1\n[repo]\ndefault_branch = 'main'\n";
        let file = GatesFile::from_toml(header).unwrap();
        let selects = |take| made(&file, take).fast.iter().any(|s| s.id == "fetch-lists");
        assert!(!selects(Take::Local) && !selects(Take::Whole) && !selects(Take::Ci));
        assert!(selects(Take::Any));
        for tier in ["fast", "full", "scheduled"] {
            let text = format!("{header}[[{tier}]]\nid='alias'\ncheck='fetch-lists'\n");
            GatesFile::from_toml(&text).unwrap_err();
        }
    }

    /// A medium row has its lines in the list, and a weak one only a number.
    #[test]
    fn the_row_of_an_adapter_keeps_what_the_list_only_counts() {
        let finding = |row: &str| Finding {
            promoted_warning: false,
            test_id: None,
            columns: None,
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
            test_only: Vec::new(),
            declared_breaks: Vec::new(),
            covered_by_default: Vec::new(),
            startup: None,
            library_choices: vec![],
            test_runs: crate::measures::TestRuns::new(),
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
                shown: Shown {
                    result: count(names.len(), "finding"),
                    problems: record
                        .findings
                        .iter()
                        .map(|one| problem_of("lint", one))
                        .collect(),
                    ..Shown::default()
                },
            }];
            leave_to_list(&record, &mut rows, |one| is_listed(&judged, one));
            let [row] = rows;
            (row.lines, row.shown)
        };
        let (lines, shown) = left(&["strong-one"]);
        assert_eq!(lines, ["summary"]);
        assert_eq!(shown, Shown::default());
        let weak = problem_line("lint", &finding("weak-one"));
        let (kept, stays) = left(&["strong-one", "weak-one"]);
        assert_eq!(kept, ["summary", &weak]);
        assert_eq!(stays.result, "1 finding");
        assert_eq!(stays.problems, [problem_of("lint", &finding("weak-one"))]);
    }
}
