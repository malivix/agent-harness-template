//! Plans a verify run: which steps run, which are skipped or deferred, and which the branch
//! removed or changed against the default branch (harness.md).
//!
//! The steps come from the branch's `harness/gates.toml`, in branch form (option B of
//! harness.md). A step the branch changed against the default branch's copy runs
//! in its branch version, marked `gate_diff`. A step the branch removed does not run; it is
//! planned as [`Verdict::Removed`], marked `gate_diff`, so the run prints its `GATE-DIFF` row.
//! With no gates file on the default branch, every branch step is marked. The harness checks
//! of the registry come first, once each, in their branch form.
//!
//! The core checks ([`CORE_CHECKS`]) are the exception (design D-7 item 5, ruling R-28): a
//! core step of the default copy always runs in its default form, so a branch that deletes,
//! renames or weakens it is still judged by it. A project that installs the runner has no
//! merge-base build, so this is what keeps its judges; in the first project the merge-base build
//! runs them
//! first and the branch pass only reports them.
//!
//! The merge-base run of a CI pull request (`--from-base`) passes the default copy as the
//! branch file, so it plans the default-branch steps as before.
//!
//! The planner fails closed without history. A CI run with no default-branch ref or no merge
//! base is a config error. A local run with no merge base counts every crate as changed and
//! every `when_changed` glob as matched.

use std::path::{Path, PathBuf};

use crate::checks::{self, CheckEntry};
use crate::config::gates::{
    Action, GatesFile, Overlap, PackageFilter, PassReuse, PreCommit, Scope, Step,
};
use crate::config::project::Project;
use crate::exit::HarnessError;
use crate::message;
use crate::verify::packages::{expands_units, has_library, step_dir, unit_folders};
use crate::verify::uses::{SWITCHED_OFF, Uses, lost, uses};
use crate::walk;

mod crate_scope;
pub use crate_scope::CrateScope;

mod place;
pub use place::Place;

mod verdict;
pub use verdict::Verdict;

mod baseline;
pub use baseline::Baseline;

mod planned_step;
pub use planned_step::PlannedStep;

mod plan_input;
pub use plan_input::PlanInput;

mod selection;
pub use selection::Selection;

mod history;
pub use history::History;

/// The placeholder whose file holds `git diff <merge-base>`. A step that names it needs a
/// merge base.
const DIFF_FILE: &str = "{diff_file}";

/// A tier of `harness/gates.toml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    /// `verify fast`.
    Fast,
    /// `verify full`.
    Full,
    /// `verify scheduled`.
    Scheduled,
}

impl Tier {
    /// The tier named `name`, as the command line gives it.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "fast" => Some(Self::Fast),
            "full" => Some(Self::Full),
            "scheduled" => Some(Self::Scheduled),
            _ => None,
        }
    }

    /// The tier's name.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Fast => "fast",
            Self::Full => "full",
            Self::Scheduled => "scheduled",
        }
    }

    /// The steps of this tier in `file`.
    #[must_use]
    pub fn steps(self, file: &GatesFile) -> &[Step] {
        match self {
            Self::Fast => &file.fast,
            Self::Full => &file.full,
            Self::Scheduled => &file.scheduled,
        }
    }
}

/// The suffix of a branch-added step that names a harness check under the check's own ID. The
/// renamed report is judged by the rows of its base ID.
pub const BRANCH_SUFFIX: &str = "-branch";

/// Plans the run.
///
/// # Errors
///
/// Returns [`HarnessError::Usage`] for a `--step` ID that names no step,
/// [`HarnessError::Environment`] when git cannot run, and [`HarnessError::Config`] for a CI run without history, as [`check_history`] says. A run on
/// the default-branch tip ([`History::DefaultTip`]) has its history, so it is never refused.
pub fn plan(input: &PlanInput<'_>) -> Result<Vec<PlannedStep>, HarnessError> {
    plan_for_project(input, &crate::config::project::DEFAULTS)
}

/// Also apply the project's shared build inputs to steps in its units.
pub(crate) fn plan_for_project(
    input: &PlanInput<'_>,
    project: &Project,
) -> Result<Vec<PlannedStep>, HarnessError> {
    if input.history == History::AsFound {
        check_history(input.place, input.baseline, input.merge_base)?;
    }
    let selected_dirs = all_unit_dirs(input, project)?;
    let candidates = harness_first(input.registry, merged(input));
    // A step the branch removed is known too: a `[[ci.jobs]]` row names it with `--step`
    // and the `full` job with `--skip` (R-331), and the row job prints its `GATE-DIFF` row.
    let removed_steps = removed(input);
    let known: Vec<&str> = candidates
        .iter()
        .map(|(step, _)| step.id.as_str())
        .chain(removed_steps.iter().map(|step| step.id.as_str()))
        .collect();
    check_filter(input.filter, &known)?;
    check_filter(input.skip, &known)?;
    let mut planned = Vec::new();
    for (step, gate_diff) in candidates {
        if (!input.filter.is_empty() && !input.filter.contains(&step.id))
            || input.skip.contains(&step.id)
            || !pre_commit_keeps(input, &step)
        {
            continue;
        }
        let verdict = match uses(input.root, &step) {
            Uses::Yes => verdict(input, &step, &selected_dirs),
            Uses::No(reason) => {
                let gone = input
                    .uses_base
                    .map(|base| lost(input.root, base, step.dir.as_deref(), &step.uses));
                match gone.transpose()?.flatten() {
                    Some(gone) => Verdict::Lost(gone),
                    None => Verdict::Skip(switched_off_by_uses(input, &step).unwrap_or(reason)),
                }
            }
            Uses::Covered if input.filter.is_empty() => continue,
            Uses::Covered => Verdict::Skip("another step covers it".to_owned()),
        };
        planned.push(PlannedStep {
            step,
            verdict,
            gate_diff,
        });
    }
    let named = |step: &Step| {
        !input.skip.contains(&step.id)
            && (input.filter.is_empty() || input.filter.contains(&step.id))
            && pre_commit_keeps(input, step)
    };
    planned.extend(
        removed_steps
            .into_iter()
            .filter(named)
            .map(|step| PlannedStep {
                step,
                verdict: Verdict::Removed,
                gate_diff: true,
            }),
    );
    Ok(planned)
}

/// The checks that judge commits already made. A hook before a commit has nothing to say on them.
const HISTORY_CHECKS: &[&str] = &["commits"];

/// The checks that compare with `HEAD` when it is the merge base. Before the first commit of a
/// branch, and on the default branch, they judge the uncommitted change as `harness check` does.
/// `commits` is not one of them: there is no commit to judge yet.
const HEAD_CHECKS: &[&str] = &[
    "duplicates",
    "protected-diff",
    "test-integrity",
    "test-lists",
];

/// True for a check that judges uncommitted work against `HEAD`.
pub(crate) fn compares_with_head(id: &str) -> bool {
    HEAD_CHECKS.contains(&id)
}

/// True unless the run is `--pre-commit` and `step` is a program step without
/// `pre_commit = true` (R-336), or a check of [`HISTORY_CHECKS`] (R-345).
fn pre_commit_keeps(input: &PlanInput<'_>, step: &Step) -> bool {
    input.selection == Selection::Tier
        || step.pre_commit == PreCommit::Run
        || matches!(&step.action, Action::Check(id) if !HISTORY_CHECKS.contains(&id.as_str()))
}

/// Refuses a CI run with no default-branch ref or no merge base. Both come from a shallow
/// or single-branch checkout.
///
/// # Errors
///
/// Returns [`HarnessError::Config`] with the fix `fetch the full history`.
pub fn check_history(
    place: Place,
    baseline: Baseline<'_>,
    merge_base: Option<&str>,
) -> Result<(), HarnessError> {
    let missing = match (baseline, merge_base) {
        (Baseline::NoRef, _) => "no default-branch ref",
        (_, None) if place == Place::CiDefaultTip => return Ok(()),
        (_, None) => "no merge base",
        (Baseline::Default(_) | Baseline::Mismatch(_) | Baseline::Scaffold, Some(_)) => {
            return Ok(());
        }
    };
    match place {
        Place::Local => Ok(()),
        Place::Ci | Place::CiPullRequest | Place::CiDefaultTip => Err(HarnessError::Config {
            path: Path::new("harness").join("gates.toml"),
            line: None,
            message: format!(
                "this CI run has {missing}; fix: fetch the full history \
                 (actions/checkout with fetch-depth: 0)"
            ),
        }),
    }
}

/// The harness checks that judge a change (design D-7 item 5, ruling R-28): the test
/// checks, the protected paths and the secrets (R-391). This is code, not config, so a
/// branch cannot shrink it.
pub const CORE_CHECKS: &[&str] = &["test-integrity", "test-lists", "protected-diff", "secrets"];

/// True when `step` runs one of [`CORE_CHECKS`].
fn is_core_step(step: &Step) -> bool {
    matches!(&step.action, Action::Check(id) if CORE_CHECKS.contains(&id.as_str()))
}

/// The tier's branch steps in branch order, each with its gate-diff mark: set when the
/// default copy holds a different step under the same ID, or when the run has no trusted
/// default copy. An added step is not marked.
///
/// A core step of the default copy ([`CORE_CHECKS`]) is never removed or weakened by the
/// branch (ruling R-28). When the branch changed it, its default form runs in its place;
/// when the branch dropped or renamed it, its default form runs after the branch steps. Both
/// keep the gate-diff mark. A branch may add a core step the default copy lacks.
fn merged(input: &PlanInput<'_>) -> Vec<(Step, bool)> {
    let branch = input.tier.steps(input.branch);
    let (default, mark_all) = match input.baseline {
        Baseline::Default(file) => (input.tier.steps(file), false),
        Baseline::Mismatch(file) => (input.tier.steps(file), true),
        Baseline::Scaffold | Baseline::NoRef => {
            return branch.iter().map(|step| (step.clone(), true)).collect();
        }
    };
    let core_default = |id: &str| default.iter().find(|old| old.id == id && is_core_step(old));
    let mut steps: Vec<(Step, bool)> = branch
        .iter()
        .map(|new| {
            if let Some(old) = core_default(&new.id)
                && old != new
            {
                return (old.clone(), true);
            }
            let changed = default.iter().any(|old| old.id == new.id && old != new);
            (new.clone(), mark_all || changed)
        })
        .collect();
    steps.extend(
        default
            .iter()
            .filter(|old| is_core_step(old) && !branch.iter().any(|new| new.id == old.id))
            .map(|old| (old.clone(), true)),
    );
    steps
}

/// Each default-branch step of the tier whose ID the branch no longer has, in default order.
/// It does not run, since the branch gates its own steps. A core step is never in it: it runs
/// from the default copy ([`merged`]).
fn removed(input: &PlanInput<'_>) -> Vec<Step> {
    let branch = input.tier.steps(input.branch);
    match input.baseline {
        Baseline::Default(file) | Baseline::Mismatch(file) => input
            .tier
            .steps(file)
            .iter()
            .filter(|old| !is_core_step(old) && !branch.iter().any(|new| new.id == old.id))
            .cloned()
            .collect(),
        Baseline::Scaffold | Baseline::NoRef => Vec::new(),
    }
}

/// Puts each harness check of `registry` first, once. It runs in the branch form of the step
/// under the check's own ID, else as a plain check step. A step that names a harness check
/// under another ID runs after it as a report, so it adds no second gate of that check.
pub(crate) fn harness_first(
    registry: &[CheckEntry],
    steps: Vec<(Step, bool)>,
) -> Vec<(Step, bool)> {
    let harness_of = |step: &Step| match &step.action {
        Action::Check(id) => checks::find(registry, id).filter(|entry| entry.harness),
        Action::Program { .. } => None,
    };
    let mut front: Vec<(Step, bool)> = Vec::new();
    let mut rest = Vec::new();
    for (step, gate_diff) in steps {
        let named = harness_of(&step).map(|entry| entry.id);
        match named {
            Some(id) if step.id == id && !front.iter().any(|(s, _)| runs_check(s, id)) => {
                front.push((step, gate_diff));
            }
            // A plain copy of the harness step, such as each check step of a first scaffold,
            // only repeats the front step, so it does not run twice.
            Some(id) if is_plain_copy(&step, id) => {}
            Some(_) => {
                let mut report = step;
                report.report_only = true;
                rest.push((report, gate_diff));
            }
            None => rest.push((step, gate_diff)),
        }
    }
    for entry in registry.iter().filter(|entry| entry.harness) {
        if !front.iter().any(|(step, _)| runs_check(step, entry.id)) {
            front.push((harness_step(entry.id), false));
        }
    }
    front.sort_by_key(|(step, _)| registry.iter().position(|entry| runs_check(step, entry.id)));
    for (step, _) in &mut rest {
        if front.iter().any(|(first, _)| first.id == step.id) {
            step.id = format!("{}{BRANCH_SUFFIX}", step.id);
        }
    }
    front.extend(rest);
    front
}

/// True when `step` is the plain harness step of the check `id` under its own ID, `report_only`
/// aside: the front step already runs the check, and a report copy of it adds nothing.
fn is_plain_copy(step: &Step, id: &str) -> bool {
    let mut plain = step.clone();
    plain.report_only = false;
    plain == harness_step(id)
}

fn runs_check(step: &Step, id: &str) -> bool {
    matches!(&step.action, Action::Check(name) if name == id)
}

/// The plain step of a harness check: no skip rule, no time limit, not a report.
fn harness_step(id: &str) -> Step {
    Step {
        id: id.to_owned(),
        action: Action::Check(id.to_owned()),
        tool: None,
        env: std::collections::BTreeMap::new(),
        ci_env: std::collections::BTreeMap::new(),
        shard_args: Vec::new(),
        env_passthrough: Vec::new(),
        scope: Scope::Workspace,
        packages: PackageFilter::All,
        when_changed: Vec::new(),
        timeout_s: None,
        defer_to_ci: false,
        report_only: false,
        pre_commit: PreCommit::Skip,
        reuse: PassReuse::Allowed,
        overlap: Overlap::Never,
        parse: crate::config::gates::ParseSpec::NONE,
        dir: None,
        uses: Vec::new(),
    }
}

/// Refuses a `--step` or `--skip` ID that names no candidate or removed step.
fn check_filter(filter: &[String], known: &[&str]) -> Result<(), HarnessError> {
    for id in filter {
        if !known.contains(&id.as_str()) {
            let mut helps = Vec::new();
            if let Some(near) = message::near(id, known.iter().copied()) {
                let option = if Tier::parse(near).is_some() {
                    "--step "
                } else {
                    ""
                };
                helps.push(format!(
                    "a check with a similar name exists: `cargo xtask verify {option}{near}`"
                ));
            }
            helps.push(if known.is_empty() {
                "harness/gates.toml has no check that can run here".to_owned()
            } else {
                "see all checks of this project: `cargo xtask verify --list`".to_owned()
            });
            let fact = format!("no such check: `{id}`");
            return Err(HarnessError::Usage(message::wrong_command(&fact, &helps)));
        }
    }
    Ok(())
}

/// True when the step reads the merge base: a check that says so, a program that names
/// `{diff_file}`, or a program whose parser declares it ([`crate::parsers::MERGE_BASE_STEPS`]).
fn needs_merge_base(registry: &[CheckEntry], step: &Step) -> bool {
    match &step.action {
        Action::Check(id) => checks::find(registry, id).is_some_and(|entry| entry.needs_merge_base),
        Action::Program { args, .. } => {
            args.iter().any(|arg| arg == DIFF_FILE)
                || crate::parsers::needs_merge_base(step.parse.parser_of(&step.id))
        }
    }
}

/// A shared build input or an explicit request selects the programs of every unit.
/// Keep the real change set for workspace checks and the next snapshot.
fn all_unit_dirs(input: &PlanInput<'_>, project: &Project) -> Result<Vec<PathBuf>, HarnessError> {
    let shared = || {
        input.changed_files.iter().any(|path| {
            any_matches(&project.scope.build_inputs, std::slice::from_ref(path))
                && crate::verify::crates::shapes_builds(path)
                && !project.units.iter().any(|unit| unit.owns(path))
        })
    };
    if !project.units.is_empty() && (input.crates == CrateScope::AllUnits || shared()) {
        let folders = unit_folders(input.root, project)?;
        Ok(folders.into_iter().map(|(_, dir)| dir).collect())
    } else {
        Ok(Vec::new())
    }
}

fn verdict(input: &PlanInput<'_>, step: &Step, selected_dirs: &[PathBuf]) -> Verdict {
    if step.defer_to_ci && input.place == Place::Local {
        return Verdict::Defer;
    }
    if step.packages == PackageFilter::Lib
        && !has_library(input.root, step, || !input.lib_packages.is_empty())
    {
        return Verdict::Skip("no changed crate has a library target".to_owned());
    }
    // An empty expansion would run the program once without a package argument.
    if input.packages.is_empty()
        && (expands_units(step)
            || (input.crates == CrateScope::AllUnits && step.scope == Scope::ChangedCrates))
    {
        return Verdict::Skip("no unit selected".to_owned());
    }
    if matches!(input.history, History::Snapshot | History::RecoverSnapshot) {
        if needs_merge_base(input.registry, step) {
            return Verdict::Skip(crate::vcs::NO_VCS.to_owned());
        }
        if input.history == History::RecoverSnapshot {
            return Verdict::Run;
        }
    } else if input.merge_base.is_none() {
        // check_history already refused a CI run without history, so this is a local run or
        // a run on the default-branch tip: fail closed.
        let reads_head = input.history == History::LocalTip
            && matches!(&step.action, Action::Check(id) if compares_with_head(id));
        if needs_merge_base(input.registry, step) && !reads_head {
            return Verdict::Skip("no merge base".to_owned());
        }
        if input.history != History::LocalTip {
            return Verdict::Run;
        }
    }
    if step.scope == Scope::ChangedCrates
        && input.crates == CrateScope::Changed
        && input.packages.is_empty()
    {
        return Verdict::Skip("no crate changed".to_owned());
    }
    let selected = matches!(step.action, Action::Program { .. })
        && ((input.crates == CrateScope::AllUnits && step.scope == Scope::ChangedCrates)
            || step_dir(step).is_some_and(|dir| selected_dirs.iter().any(|unit| unit == dir)));
    if !step.when_changed.is_empty()
        && !selected
        && !any_matches(&step.when_changed, input.changed_files)
    {
        let why = switched_off_by_paths(input, step);
        return Verdict::Skip(why.unwrap_or_else(|| "no changed path matches".to_owned()));
    }
    Verdict::Run
}

/// The step `step` as the default branch has it.
fn before<'a>(input: &PlanInput<'a>, step: &Step) -> Option<&'a Step> {
    match input.baseline {
        Baseline::Default(file) | Baseline::Mismatch(file) => {
            input.tier.steps(file).iter().find(|old| old.id == step.id)
        }
        Baseline::Scaffold | Baseline::NoRef => None,
    }
}

/// The reason when the change gave `step` a `uses` that nothing here fulfills.
fn switched_off_by_uses(input: &PlanInput<'_>, step: &Step) -> Option<String> {
    let old = before(input, step).filter(|old| old.uses != step.uses)?;
    (uses(input.root, old) == Uses::Yes)
        .then(|| format!("{SWITCHED_OFF}: `uses` in harness/gates.toml names nothing that is here"))
}

/// The reason when the change gave `step` a `when_changed` that no file of the project matches.
fn switched_off_by_paths(input: &PlanInput<'_>, step: &Step) -> Option<String> {
    let old = before(input, step).filter(|old| old.when_changed != step.when_changed)?;
    let files = walk::files(input.root, &["**"]).ok()?;
    let is_nothing = |globs: &[String]| !any_matches(globs, &files);
    let was_on = old.when_changed.is_empty() || !is_nothing(&old.when_changed);
    (was_on && is_nothing(&step.when_changed))
        .then(|| format!("{SWITCHED_OFF}: `when_changed` in harness/gates.toml matches no file"))
}

fn any_matches(globs: &[String], changed: &[PathBuf]) -> bool {
    changed.iter().any(|path| {
        let text = crate::walk::path_text(path);
        walk::selects(globs, &text)
    })
}

#[cfg(test)]
mod tests;
