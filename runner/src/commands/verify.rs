//! `cargo xtask verify [<step>...]`, the one local command (`one`), and
//! `cargo xtask verify <fast|full|scheduled>`, one tier for CI and older projects (harness.md).
//!
//! It parses the flags, loads the branch's and the default branch's `harness/gates.toml` and
//! `harness/quality.toml`, plans, runs each step and renders one row per step. A program step
//! with no parser is a config error before any step runs.
//!
//! A finding gates by the stage of the default-branch quality row, or of the branch row when
//! that one is stricter, so a branch cannot demote the row that judges its own change. Only a
//! first scaffold or a run with no default-branch ref reads the branch copy alone.
//!
//! The default branch is the one `refs/remotes/origin/HEAD` names. Else, on a CI push or
//! schedule run, it is the name GitHub gives; on a local run it is the branch file's
//! `[repo] default_branch`. A CI run with no default-branch ref or no merge base is a config
//! error, except a push or schedule run at the default branch tip. A program step whose
//! `tool` is set needs the pinned copy under `.harness/tools/bin` of the main checkout, where
//! `tools install` puts it, else the run exits 4 with the install command (`pins.rs`). A
//! linked worktree reads the same copies. A local run may opt out with
//! `HARNESS_ALLOW_UNPINNED_TOOLS=1`. Each such row then says `UNPINNED`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use crate::checks::{self, CHECKS, CheckContext, ParseContext, ParserFn, ReadingCell};
use crate::commands::Report;
use crate::config::gates::{Action, GatesFile, Step};
use crate::config::project::{Project, Vcs};
use crate::config::quality::QualityFile;
use crate::exit::{ExitCode, HarnessError};
use crate::parsers::{self, PARSERS};
use crate::record::StepRecord;
use crate::verify::plan::{
    self, CrateScope, History, Place, PlanInput, PlannedStep, Selection, Tier, Verdict,
};
use crate::verify::render::{self, Ending, Row, RowKind, StepEnd};
use crate::verify::run_step::{self, ProgramSpec};
use crate::verify::{GateRecord, base, build_folder, crates, logs, packages};
use crate::{git, repo, snapshot};

mod asking;
mod base_run;

mod builtin;

mod base_locks;
use base_locks::BaseLocks;

mod ci_approval;

mod event_file;

mod default_branch;
pub use default_branch::DefaultCopy;
use default_branch::effective_merge_base;
use default_branch::{DefaultPolicy, config, default_name};

mod event;
mod pr_inputs;
mod preview;
use pr_inputs::PrInputs;

mod expansion;
pub use expansion::{Expansion, expand, step_expansion};
use expansion::{PackageInputs, expansion};

mod head_policy;
use head_policy::HeadPolicy;

mod junit;
mod link_locations;
pub(super) mod one;
use one::Form;

mod pins;
pub use pins::Unpinned;

mod record_paths;
use record_paths::RecordPaths;

mod run_input;
pub use run_input::RunInput;
mod reports;
pub use reports::Reports;
mod reuse;
pub use reuse::Reuse;

mod run_lock;

mod schedule;
use schedule::{Ended, Turn, run_steps_in};

pub(crate) mod runner_pin;

mod step_log;
mod step_results;
mod step_time;
pub use step_time::StepTime;

mod outcome;
use outcome::Outcome;

mod run_result;
pub use run_result::RunResult;

mod ledger_rows;

mod unchecked;

mod per_unit;

mod workspace;

/// The usage line of `verify`.
pub(super) const USAGE: &str = "usage: cargo xtask verify [<step>...] [--staged] [--pre-commit] \
                     [--step <id>... | --skip <id>...] [--all-units | --all-crates] \
                     [--report-only] [--rerun]";

/// The verdict note of a run with no version control.
const NO_VCS_NOTE: &str = "advisory: no VCS";

/// How many log lines a failure with no parsed diagnostic prints.
const TAIL_LINES: usize = 20;

/// The kill limit of a program step with no `timeout_s`. The loader requires one, so this is
/// only a floor for the type.
const MAX_TIMEOUT: Duration = Duration::from_secs(3600);

/// How the rows of a run count: `--report-only` makes every row a `REPORT`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rows {
    /// Rows fail the run as their kind says.
    Gate,
    /// Every row prints as `REPORT`, and the run exits 0 unless the config fails to load.
    ReportOnly,
}

/// What a recorded pass of a step on the same inputs does ([`reuse`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Passes {
    /// It stands in for the step in a local run.
    Reuse,
    /// `--rerun`: every step runs.
    Ignore,
}

/// Which level of a CI pull request run this is: `--from-base` marks the merge-base run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Level {
    /// The run the CI job starts. On a pull request event it starts the merge-base run.
    Top,
    /// The merge-base run itself. It starts no further run.
    FromBase,
}

/// The parsed command line.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Options {
    /// The tier to run. The steps of [`Form::One`] run as the fast tier.
    tier: Tier,
    form: Form,
    staged: bool,
    ci: bool,
    filter: Vec<String>,
    /// The `--skip` IDs: every step of the tier but these runs. Another CI job runs them.
    skip: Vec<String>,
    /// `--pre-commit` plans the in-process checks but `commits`, and the steps marked `pre_commit`.
    selection: Selection,
    /// `--shard <k>/<n>`: this run is shard `k` of `n`, and each planned program step with
    /// `shard_args` gets them ([`with_shard`]).
    shard: Option<(u32, u32)>,
    crates: CrateScope,
    rows: Rows,
    passes: Passes,
    level: Level,
    /// The core step IDs the merge-base run already ran, in the branch pass after it. Their
    /// rows print as `REPORT`, and their records go to `target/quality-report/`, so the
    /// merge-base records in `target/quality/` stay. Empty on every other run; no flag sets it.
    core_reports: Vec<String>,
    /// Leave room for failure details when the branch passes after a base failure.
    base_result: Option<ExitCode>,
    /// Resolved from Git and the event for a single-repository CI pull request.
    pr: Option<PrInputs>,
}

impl Options {
    /// True for `verify <step>...`: only the named steps, from any tier.
    fn names_steps(&self) -> bool {
        self.form == Form::One && !self.filter.is_empty()
    }

    /// True when the run covers only part of its tier: `--step`, `--skip` or `--shard`.
    fn partial(&self) -> bool {
        !self.filter.is_empty()
            || !self.skip.is_empty()
            || self.shard.is_some()
            || self.selection != Selection::Tier
    }

    fn check_pr(&self, root: &Path) -> Result<(), HarnessError> {
        if let Some(pr) = &self.pr {
            pr.check(root)?;
        }
        Ok(())
    }
}

fn usage(text: &str) -> HarnessError {
    HarnessError::Usage(format!("{text}\n{USAGE}"))
}

fn parse_options(args: &[String]) -> Result<Options, HarnessError> {
    let named = args
        .split_first()
        .and_then(|(word, rest)| Some((Tier::parse(word)?, rest)));
    let (form, tier, rest) = match named {
        Some((tier, rest)) => (Form::Tier, tier, rest),
        None => (Form::One, Tier::Fast, args),
    };
    let mut options = Options {
        tier,
        form,
        staged: false,
        ci: false,
        filter: Vec::new(),
        skip: Vec::new(),
        selection: Selection::Tier,
        shard: None,
        crates: CrateScope::Changed,
        rows: Rows::Gate,
        passes: Passes::Reuse,
        level: Level::Top,
        core_reports: Vec::new(),
        base_result: None,
        pr: None,
    };
    let mut rest = rest.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--staged" => options.staged = true,
            "--pre-commit" => options.selection = Selection::PreCommit,
            "--ci" => options.ci = true,
            "--all-units" => options.crates = CrateScope::AllUnits,
            "--all-crates" => {
                if options.crates == CrateScope::Changed {
                    options.crates = CrateScope::All;
                }
            }
            "--report-only" => options.rows = Rows::ReportOnly,
            "--rerun" => options.passes = Passes::Ignore,
            "--from-base" => options.level = Level::FromBase,
            "--step" => match rest.next() {
                Some(id) if !id.starts_with('-') => options.filter.push(id.clone()),
                Some(_) | None => return Err(usage("`--step` needs a step ID")),
            },
            "--skip" => match rest.next() {
                Some(id) if !id.starts_with('-') => options.skip.push(id.clone()),
                Some(_) | None => return Err(usage("`--skip` needs a step ID")),
            },
            "--shard" => match rest.next().and_then(|value| parse_shard(value)) {
                Some(shard) if options.shard.is_none() => options.shard = Some(shard),
                _ => {
                    return Err(usage(
                        "`--shard` needs one `<k>/<n>` with 1 <= k <= n <= 64",
                    ));
                }
            },
            step if one::is_step(form, step) => options.filter.push(step.to_owned()),
            other => return Err(usage(&format!("unknown argument `{other}`"))),
        }
    }
    if !options.filter.is_empty() && !options.skip.is_empty() {
        return Err(usage("use `--step` or `--skip`, not both"));
    }
    one::check(&options)?;
    Ok(options)
}

/// `k/n` with `1 <= k <= n <= 64`.
fn parse_shard(value: &str) -> Option<(u32, u32)> {
    let (shard, shards) = value.split_once('/')?;
    let (shard, shards): (u32, u32) = (shard.parse().ok()?, shards.parse().ok()?);
    ((1..=shards).contains(&shard) && shards <= 64).then_some((shard, shards))
}

/// `planned` with the `shard_args` of each program step added to its arguments, `{shard}`
/// and `{shards}` replaced, when the run is one shard. A shard run in which no planned step
/// has `shard_args` is a usage error: each shard would run the same steps.
fn with_shard(
    mut planned: Vec<PlannedStep>,
    shard: Option<(u32, u32)>,
) -> Result<Vec<PlannedStep>, HarnessError> {
    let Some((shard, shards)) = shard else {
        return Ok(planned);
    };
    let mut found = false;
    for entry in &mut planned {
        let step = &mut entry.step;
        if step.shard_args.is_empty() {
            continue;
        }
        if let Action::Program { args, .. } = &mut step.action {
            found = true;
            args.extend(step.shard_args.iter().map(|arg| {
                arg.replace("{shards}", &shards.to_string())
                    .replace("{shard}", &shard.to_string())
            }));
        }
    }
    if found {
        Ok(planned)
    } else {
        Err(usage(
            "`--shard` needs a planned step with `shard_args` in harness/gates.toml",
        ))
    }
}

/// Runs `verify` on the current checkout. The deadline clock starts once the run holds the
/// checkout lock, so a wait never turns into `timeout` rows.
pub(super) fn run(args: &[String]) -> Result<Report, HarnessError> {
    crate::verify::cancellation::check()?;
    if let Some(root) = std::env::current_dir()
        .ok()
        .and_then(|here| crate::workspace::root_of(&here))
    {
        return workspace::run(&root, args);
    }
    let mut options = parse_options(args)?;
    let root = repo::toplevel()?;
    // A local run waits for another local run in this checkout, because both rebuild the
    // same test fixtures under `target/`. CI runs never share a checkout, and the CI
    // merge-base run starts a nested `verify`, so CI takes no lock.
    let _lock = if options.ci {
        None
    } else {
        Some(run_lock::acquire(&root)?)
    };
    let vars: Vec<(OsString, OsString)> = std::env::vars_os().collect();
    if options.ci && event::is_pull_request(&vars) {
        let pr = PrInputs::read(&root, &vars, options.level)?;
        pr.check_pin(&root)?;
        options.pr = Some(pr);
    } else if options.ci {
        let base = event::base_ref(&vars);
        runner_pin::check_root(&root, base.as_deref(), runner_pin::RUNNING)?;
    }
    let started = Instant::now();
    if options.level == Level::Top
        && let Some(pr) = &options.pr
    {
        return base_run::run(&root, &options, pr, &vars, started);
    }
    run_recorded(&root, &options, &vars, started).map(|done| done.report)
}

/// What the run reads before it plans.
#[derive(Debug)]
struct Inputs {
    /// The no-VCS snapshot taken at the start of the run, or `None` in a git checkout. A
    /// green run writes it, so the next run's change set starts there.
    snapshot: Option<snapshot::Snapshot>,
    /// All available packages, including the ones this change did not select.
    workspace: Vec<crates::Crate>,
    project: Project,
    branch: GatesFile,
    quality: QualityFile,
    name: String,
    copy: DefaultCopy,
    merge_base: Option<String>,
    /// Keep the reviewed revision even when HEAD equals the base and scope expands.
    deadline_base: Option<String>,
    /// A local checkout at the trusted tip can still lose a configured input.
    /// Keep its commit for `uses` only. Scope selection must still cover every crate.
    local_tip: Option<String>,
    history: History,
    place: Place,
    changed: Vec<PathBuf>,
    packages: Vec<String>,
    lib_packages: Vec<String>,
    /// True for the merge-base run of a CI pull request: `branch` is the default copy.
    from_base: bool,
    /// The working tree's own `harness/gates.toml` in a merge-base run, when this build can
    /// load it and the branch changed it since the merge base. It tells a `--step` ID the
    /// branch added from an unknown one. The branch pass runs that step.
    tree_file: Option<GatesFile>,
    /// Why a local run is a first run against an empty base (ruling R-16), or `None`.
    first_run: Option<String>,
}

impl Inputs {
    fn limit(
        &self,
        root: &Path,
        options: &Options,
        policy: &Project,
    ) -> Result<Option<Duration>, HarnessError> {
        // A named step can come from the full tier, which has no deadline.
        if options.tier != Tier::Fast || options.names_steps() {
            return Ok(None);
        }
        let seconds = match (self.merge_base.as_ref(), self.deadline_base.as_deref()) {
            (None, Some(base)) => {
                Project::load_trusted(root, Some(base), &self.project)?.fast_deadline_s()
            }
            _ => policy.fast_deadline_s(),
        };
        Ok(Some(Duration::from_secs(u64::from(seconds))))
    }

    /// What judges the open edits when `HEAD` is the merge base, else `None`.
    fn head_policy(&self, root: &Path) -> Result<Option<HeadPolicy>, HarnessError> {
        let base = self.deadline_base.as_deref();
        let head = base.filter(|_| self.history == History::LocalTip);
        head.map(|head| HeadPolicy::read(root, head, &self.project))
            .transpose()
    }

    /// The reason each `GATE-DIFF` row prints: the first run's, else the default copy's.
    fn gate_diff_reason(&self) -> String {
        match &self.first_run {
            Some(why) => format!("first run: {why}; the branch copy ran"),
            None => self.copy.reason(&self.name),
        }
    }
}

/// Reads the gate files, the default branch and the change set. A CI run without history
/// stops here, before `cargo metadata` runs.
///
/// A run plans from the branch's own `harness/gates.toml`, in branch form, and reads the
/// default branch's copy only to mark each step the branch removed or changed (option B of
/// harness.md). The merge-base run of a CI pull request (`--from-base`) plans
/// from the default branch's copy alone. A step the branch adds then runs only in the branch
/// pass, and a branch file this build cannot load, such as one that names a newer check, does
/// not stop that run.
fn read_inputs(
    root: &Path,
    options: &Options,
    vars: &[(OsString, OsString)],
) -> Result<Inputs, HarnessError> {
    let project = Project::load(root)?;
    let place = place(options, env_var(vars, "GITHUB_EVENT_NAME"));
    if !crate::vcs::is_git(root, &project) {
        return read_inputs_no_vcs(root, options, project, place);
    }
    let from_base = options.level == Level::FromBase && place == Place::CiPullRequest;
    // A merge-base run may skip any load error of the branch file, not only an unknown check.
    // It plans from the default copy, and `run_filter` drops no `--step` ID without the branch
    // file. When the branch changed the file, the branch pass loads it again with its own
    // build and fails the run on any error. When it did not, the file is the merge base's own
    // copy, which this build loads.
    let loaded = match GatesFile::load(root) {
        Ok(file) => Some(file),
        Err(_) if from_base => None,
        Err(error) => return Err(error),
    };
    let (policy, mut first_run) =
        default_of(root, options, (place, vars), &project, loaded.as_ref())?;
    let quality = QualityFile::load(root)?;
    if let Some(gates) = &loaded {
        quality.check_report_steps(gates)?;
    }
    let quality = policy.effective_quality(root, quality)?;
    let check_tip = first_run.is_none();
    let found = merge_base_of(root, options, place, &policy, &mut first_run)?;
    // A trusted root commit can match HEAD even when there is no merge base.
    let tip = if check_tip {
        policy.matching_tip(root)?
    } else {
        None
    };
    let DefaultPolicy { name, copy, .. } = policy;
    let (branch, tree_file) = match (from_base, &copy, loaded) {
        (true, DefaultCopy::Found(file) | DefaultCopy::Mismatch(file), tree_file) => {
            (file.clone(), tree_file)
        }
        (_, _, Some(file)) => (file, None),
        (_, _, None) => (GatesFile::load(root)?, None),
    };
    let at_tip = tip.is_some();
    // A tip with a merge base is `History::DefaultTip` below. A root-commit tip has no merge
    // base, so only `Place::CiDefaultTip` lets that run pass `check_history`.
    let place = if place == Place::Ci && at_tip && found.is_none() {
        Place::CiDefaultTip
    } else {
        place
    };
    plan::check_history(place, copy.baseline(), found.as_deref())?;
    let merge_base = effective_merge_base(root, found.clone(), options.pr.as_ref())?;
    let changed = changed_of(root, options, first_run.as_deref(), merge_base.as_deref())?;
    let bases = (found.as_deref(), merge_base.as_deref());
    let (history, change_base) = history_of(place, bases, tip.as_deref(), &changed);
    // An unchanged tree file is the merge base's copy. A step it holds that the default tip
    // removed is no branch-added step.
    let gates_path = Path::new("harness").join("gates.toml");
    let tree_file = tree_file.filter(|_| changed.contains(&gates_path));
    let workspace = packages::workspace_packages(root, &project)?;
    let packages = select_packages(
        (root, &workspace),
        options.crates,
        change_base,
        &changed,
        &project,
    );
    let lib_packages = workspace
        .iter()
        .filter(|krate| krate.has_lib && packages.contains(&krate.name))
        .map(|krate| krate.name.clone())
        .collect();
    Ok(Inputs {
        snapshot: None,
        workspace,
        project,
        branch,
        quality,
        name,
        copy,
        merge_base,
        deadline_base: found.or_else(|| tip.clone()),
        local_tip: if place == Place::Local { tip } else { None },
        history,
        place,
        changed,
        packages,
        lib_packages,
        from_base,
        tree_file,
        first_run,
    })
}

/// The history of a run, and the commit that `changed` is a complete change of. A merge base
/// that `found` holds and `merge_base` lacks is `HEAD`.
///
/// Uncommitted work on a branch with no commit yet is a complete change set. A clean tree
/// names no change, so it runs every step. Only `HEAD` at the default branch commit counts as
/// the tip. A `HEAD` behind the tip also equals its merge base, but a CI run there is refused
/// (fail closed).
fn history_of<'a>(
    place: Place,
    (found, merge_base): (Option<&'a str>, Option<&'a str>),
    tip: Option<&str>,
    changed: &[PathBuf],
) -> (History, Option<&'a str>) {
    let on_base = found.is_some() && merge_base.is_none();
    if on_base && place == Place::Local && !changed.is_empty() {
        (History::LocalTip, found)
    } else if on_base && tip.is_some() {
        (History::DefaultTip, None)
    } else {
        (History::AsFound, merge_base)
    }
}

/// The default branch of a git run, its copy, and why the run is a first run (ruling R-16).
/// A local run takes the name from `[workspace] default_branch` of `harness/project.toml`,
/// else from `[repo] default_branch` of the gates file. A first run trusts no default copy.
fn default_of(
    root: &Path,
    options: &Options,
    (place, vars): (Place, &[(OsString, OsString)]),
    project: &Project,
    loaded: Option<&GatesFile>,
) -> Result<(DefaultPolicy, Option<String>), HarnessError> {
    if let Some(pr) = &options.pr {
        let mut policy = DefaultPolicy::load(root, pr.branch.clone(), pr.target.clone())?;
        // The event names the target, so its copy can name another default branch, as in a pull
        // request onto the branch of another one.
        if let DefaultCopy::Mismatch(file) = policy.copy {
            policy.copy = DefaultCopy::Found(file);
        }
        return Ok((policy, None));
    }
    let from_file = project
        .workspace
        .default_branch
        .clone()
        .unwrap_or_else(|| loaded.map_or_else(String::new, |file| file.default_branch.clone()));
    let target = default_name(root, &from_file, place, vars)?;
    let commit = git::branch_tip(root, target.name())?;
    let first_run = default_branch::first_run_reason(root, &target, commit.as_ref())?;
    let name = target.name().to_owned();
    let policy = if first_run.is_some() {
        DefaultPolicy::no_ref(name)
    } else {
        DefaultPolicy::load(root, name, commit)?
    };
    Ok((policy, first_run))
}

/// The merge base for this policy, or `None`. A first run has none, and a local run with no merge
/// base becomes a first run (ruling R-16).
fn merge_base_of(
    root: &Path,
    options: &Options,
    place: Place,
    policy: &DefaultPolicy,
    first_run: &mut Option<String>,
) -> Result<Option<String>, HarnessError> {
    if first_run.is_some() {
        return Ok(None);
    }
    let found = match &options.pr {
        Some(pr) => pr.base().map(|base| base.as_str().to_owned()),
        None => git::merge_base_at(root, policy.commit.as_ref())?,
    };
    if place == Place::Local && found.is_none() {
        *first_run = Some(format!("no merge base with {}", policy.name));
    }
    Ok(found)
}

/// The changed files of a git run. A first run compares with an empty base, so every file
/// counts as changed (ruling R-16).
fn changed_of(
    root: &Path,
    options: &Options,
    first_run: Option<&str>,
    merge_base: Option<&str>,
) -> Result<Vec<PathBuf>, HarnessError> {
    let changes = if options.staged {
        git::Changes::Staged
    } else {
        git::Changes::WorkingTree
    };
    git::checkout_changes(root, compared_with(first_run, merge_base), changes)
}

/// What the change of a git run is compared with, `None` for `HEAD`.
fn compared_with<'a>(first_run: Option<&str>, merge_base: Option<&'a str>) -> Option<&'a str> {
    if first_run.is_some() {
        Some(git::EMPTY_TREE)
    } else {
        merge_base
    }
}

/// Reads the inputs of a checkout with no version control (design D-4): the gates and quality
/// files as they stand (there is no default branch to compare with, so no step is a
/// `GATE-DIFF`), and the change set of the snapshot of the last green run.
fn read_inputs_no_vcs(
    root: &Path,
    options: &Options,
    project: Project,
    place: Place,
) -> Result<Inputs, HarnessError> {
    let branch = GatesFile::load(root)?;
    let quality = QualityFile::load(root)?;
    quality.check_report_steps(&branch)?;
    let snapshot::Selection {
        changed,
        taken,
        recover,
    } = snapshot::change_set_for(root, options.tier)?;
    let workspace = packages::workspace_packages(root, &project)?;
    let packages = if recover || options.crates != CrateScope::Changed {
        workspace.iter().map(|krate| krate.name.clone()).collect()
    } else {
        packages::changed_packages(root, &project, &workspace, &changed)
    };
    let lib_packages = workspace
        .iter()
        .filter(|krate| krate.has_lib && packages.contains(&krate.name))
        .map(|krate| krate.name.clone())
        .collect();
    Ok(Inputs {
        snapshot: Some(taken),
        workspace,
        project,
        name: branch.default_branch.clone(),
        copy: DefaultCopy::Found(branch.clone()),
        branch,
        quality,
        merge_base: None,
        deadline_base: None,
        local_tip: None,
        history: if recover {
            History::RecoverSnapshot
        } else {
            History::Snapshot
        },
        place,
        changed,
        packages,
        lib_packages,
        from_base: false,
        tree_file: None,
        first_run: None,
    })
}

/// True when the local caller says that CI is down.
fn ci_is_down(location: Place, vars: &[(OsString, OsString)]) -> bool {
    location == Place::Local && env_var(vars, "HARNESS_CI_UNAVAILABLE") == Some("1")
}

/// A local report can flag a confirmed outage. CI still executes its own steps.
fn mark_unavailable(planned: &mut [PlannedStep], location: Place, vars: &[(OsString, OsString)]) {
    if ci_is_down(location, vars) {
        for entry in planned {
            if entry.verdict == Verdict::Defer {
                entry.verdict = Verdict::CiUnavailable;
            }
        }
    }
}

/// Plans the run from what [`read_inputs`] found.
fn plan_run(
    root: &Path,
    inputs: &Inputs,
    options: &Options,
    filter: &[String],
) -> Result<Vec<PlannedStep>, HarnessError> {
    match options.form {
        Form::Tier => plan_files(
            (root, inputs, options),
            (&inputs.branch, inputs.copy.baseline(), CHECKS),
            filter,
        ),
        Form::One => one::plan(root, inputs, options),
    }
}

/// Plans the tier's steps of one gates file against its trusted copy.
fn plan_files(
    (root, inputs, options): (&Path, &Inputs, &Options),
    (branch, baseline, registry): (&GatesFile, plan::Baseline<'_>, &[checks::CheckEntry]),
    filter: &[String],
) -> Result<Vec<PlannedStep>, HarnessError> {
    plan::plan_for_project(
        &PlanInput {
            root,
            uses_base: inputs
                .merge_base
                .as_deref()
                .or(inputs.local_tip.as_deref())
                .filter(|_| !inputs.from_base),
            tier: options.tier,
            branch,
            baseline,
            registry,
            filter,
            skip: &options.skip,
            selection: options.selection,
            changed_files: &inputs.changed,
            packages: &inputs.packages,
            lib_packages: &inputs.lib_packages,
            merge_base: inputs.merge_base.as_deref(),
            history: inputs.history,
            crates: options.crates,
            place: inputs.place,
        },
        &inputs.project,
    )
}

/// Runs `verify` on the checkout at `root`, with `vars` as the process environment and the
/// deadline counted from `started`.
fn run_in(
    root: &Path,
    options: &Options,
    vars: &[(OsString, OsString)],
    started: Instant,
) -> Result<Report, HarnessError> {
    run_with_main(root, options, vars, started, &mut None).map(|done| done.report)
}

/// Keep the resolved checkout for the error record even when a step fails.
/// The separate PR dispatcher handles its own errors without these records.
fn run_recorded(
    root: &Path,
    options: &Options,
    vars: &[(OsString, OsString)],
    started: Instant,
) -> Result<Outcome, HarnessError> {
    let mut main = None;
    let done = if options.rows == Rows::ReportOnly {
        run_with_main(root, options, vars, started, &mut None)
    } else {
        run_with_main(root, options, vars, started, &mut main).inspect_err(|error| {
            ledger_rows::record_error(root, main.as_deref(), options.tier, error, vars);
        })
    };
    done.map(|mut done| {
        done.report.lines.splice(0..0, crate::jj::warning(root));
        done
    })
}

/// The inputs of the run, with the units that `options` asks for.
fn selected_inputs(
    root: &Path,
    options: &Options,
    vars: &[(OsString, OsString)],
) -> Result<Inputs, HarnessError> {
    let mut inputs = read_inputs(root, options, vars)?;
    one::select_units(options, &mut inputs);
    Ok(inputs)
}

fn no_base_step() -> Outcome {
    let (lines, code) = (vec![NO_BASE_STEP.to_owned()], ExitCode::Success);
    let (report, not_run) = (Report { lines, code }, None);
    Outcome { report, not_run }
}

fn run_with_main(
    source: &Path,
    options: &Options,
    vars: &[(OsString, OsString)],
    started: Instant,
    main: &mut Option<PathBuf>,
) -> Result<Outcome, HarnessError> {
    options.check_pr(source)?;
    let staged = (options.staged && source.join(".git").exists())
        .then(|| git::staged::Snapshot::new(source))
        .transpose()?;
    let root = staged.as_ref().map_or(source, |view| view.root(source));
    let inputs = selected_inputs(root, options, vars)?;
    let merge_base = inputs.merge_base.as_deref();
    let Some(filter) = run_filter(options, &inputs) else {
        return Ok(no_base_step());
    };
    let mut planned = with_shard(plan_run(root, &inputs, options, &filter)?, options.shard)?;
    mark_unavailable(&mut planned, inputs.place, vars);
    check_parsers(&planned, PARSERS)?;
    let (vcs, tools_root) = vcs_and_tools_root(source, &inputs, main)?;
    let pinning = pin_policy(options, vars);
    let policy = Project::load_trusted(root, merge_base, &inputs.project)?;
    let limit = inputs.limit(root, options, &policy)?;
    let runtime = pins::Runtime::new(path_var(vars), limit, started, inputs.place);
    let unpinned = pins::check(root, tools_root, &planned, pinning, &runtime)?;
    let records = records_of(source, root, &inputs.project)?;
    crate::verify::cancellation::check()?;
    let measured = start_records(&records, options, vcs)?;
    let run_dir = logs::create_run(source, SystemTime::now())?;
    let expansion = expansion(
        root,
        &run_dir,
        &planned,
        package_inputs(root, &inputs),
        merge_base,
    )?;
    let approval = approval_of(root, vars, merge_base, &planned, options)?;
    let context = CheckContext {
        reading: Some(&ReadingCell::of_run(root, asking::adapters(&planned))),
        root,
        merge_base,
        staged: options.staged,
        ci: options.ci,
        changed_files: &inputs.changed,
        packages: &inputs.packages,
        approval: approval.as_ref(),
        place: inputs.place,
        project: &inputs.project,
        policy: &policy,
    };
    let head_policy = inputs.head_policy(root)?;
    let at_head = head_policy.as_ref().map(|head| head.context(&context));
    let reason = inputs.gate_diff_reason();
    let compared = compared_with(inputs.first_run.as_deref(), merge_base);
    let reuse = Reuse::new((root, tools_root), compared, &inputs, (options, vars))?;
    let run = RunInput {
        root,
        tools_root,
        run_dir: &run_dir,
        planned: &planned,
        context: &context,
        quality: &inputs.quality,
        registry: CHECKS,
        parsers: PARSERS,
        parent_env: vars,
        place: inputs.place,
        expansion: &expansion,
        deadline: runtime.limit,
        started,
        gate_diff_reason: &reason,
        unpinned: &unpinned,
        report_only: options.rows == Rows::ReportOnly,
        report_steps: &options.core_reports,
        at_head: at_head.as_ref(),
        reuse: reuse.as_ref(),
        reports: None,
    };
    let mut done = execute_plan(
        &run,
        &records,
        options,
        &inputs,
        (measured, staged.as_ref()),
    )?;
    done.report = with_kept_passes(done.report, reuse);
    Ok(done)
}

/// The run says what it found also when its passes cannot be written.
fn with_kept_passes(mut report: Report, reuse: Option<Reuse<'_>>) -> Report {
    let note = match reuse.map(Reuse::save) {
        Some(Ok(note)) => note,
        Some(Err(error)) => Some(format!("no pass is kept: {error}")),
        None => None,
    };
    if let Some(note) = note {
        prepend_notes(&mut report, vec![note]);
    }
    report
}

/// Keep reports after the private tree is gone. Never use a staged
/// scratch setting to clear a different folder in the caller's checkout.
fn records_of<'a>(
    source: &'a Path,
    root: &Path,
    project: &Project,
) -> Result<RecordPaths<'a>, HarnessError> {
    Ok(if source == root {
        RecordPaths::new(source, project)
    } else {
        RecordPaths::new(source, &Project::load(source)?)
    })
}

/// Keep an index change visible in both the final status and the saved gate.
fn execute_plan(
    run: &RunInput<'_>,
    records: &RecordPaths<'_>,
    options: &Options,
    inputs: &Inputs,
    (measured, staged): ((Option<String>, bool), Option<&git::staged::Snapshot>),
) -> Result<Outcome, HarnessError> {
    let expanded = per_unit::split(run);
    let over = over_budget(run.deadline, &expanded);
    let links = if options.ci && options.tier == Tier::Scheduled && options.rows == Rows::Gate {
        link_locations::Console::Positions
    } else {
        link_locations::Console::Tail
    };
    let result = run_steps_in(run, records, &expanded, links)?;
    write_timing(run.run_dir, options.tier, &result)?;
    if options.rows == Rows::ReportOnly {
        let forgotten = reuse::forget_failed(records.root, &result.rows);
        options.check_pr(records.root)?;
        // A report pass is no gate run: it writes no `gate.json`, so `evidence` never counts
        // it, and its records stay in `target/quality-report/`.
        let not_run = one::not_run(options, run.planned, &result.rows);
        let (lines, code) = report_lines(result.rows, run.run_dir, not_run.as_deref());
        let report = with_forgotten(Report { lines, code }, forgotten.err());
        return Ok(Outcome { report, not_run });
    }
    let mut rows = result.rows;
    rows.extend(unchecked_row(run.root, options, inputs, &rows)?);
    if let Some(view) = staged
        && !view.unchanged(records.root)?
    {
        rows.push(Row {
            report_findings: None,
            did_not_finish: false,
            id: "staged".to_owned(),
            kind: RowKind::Unknown,
            lines: vec![
                "the staged inputs changed during verification".to_owned(),
                "fix: review the changes and repeat the staged check".to_owned(),
            ],
        });
    }
    let view = one::last_lines(run, inputs, options, (&result.records, &mut rows));
    let statuses = step_results::collect(options, &rows);
    let not_run = one::not_run(options, run.planned, &rows);
    let forgotten = run
        .reuse
        .is_none()
        .then(|| reuse::forget_failed(records.root, &rows));
    let mut report = end_gate_run(
        (records, options),
        run,
        rows,
        inputs.snapshot.as_ref(),
        measured,
    )?;
    if run.root != records.root {
        prepend_notes(
            &mut report,
            vec!["used a private copy of the index without local build folders".to_owned()],
        );
    }
    if options.pr.is_some() && !inputs.from_base && inputs.branch.default_branch != inputs.name {
        let note = format!(
            "This pull request goes to `{}`, not to the default branch. A gate that this target \
             changed is not marked, so run CI again after a change of the target.",
            inputs.name
        );
        prepend_notes(&mut report, vec![note]);
    }
    let report = notes(report, inputs.first_run.as_deref(), over, &result.walls);
    let mut report = step_time::with_slowest(report, options, &result.walls);
    one::add_view(&mut report, view);
    if options.form == Form::One {
        let left_out = one::left_out(
            run.root,
            inputs,
            options,
            (run.planned, ci_is_down(inputs.place, run.parent_env)),
        )?;
        let open = (not_run.clone(), left_out);
        one::add_scorecard(&mut report, run.started.elapsed(), &result.walls, open);
    }
    if report.code == ExitCode::Success && inputs.snapshot.is_none() {
        render::before_totals(&mut report.lines, statuses.into_iter());
    }
    let report = with_forgotten(report, forgotten.and_then(Result::err));
    Ok(Outcome { report, not_run })
}

/// `report` with a note when the pass of a failed step could not be removed.
fn with_forgotten(mut report: Report, error: Option<HarnessError>) -> Report {
    if let Some(error) = error {
        prepend_notes(&mut report, vec![format!("an old pass stays: {error}")]);
    }
    report
}

/// `report` with the Codex keys the project sets itself first, when the run compared the
/// generated files. They change no verdict.
fn with_key_notes(root: &Path, mut report: Report, planned: &[PlannedStep]) -> Report {
    let compared = planned.iter().any(|entry| {
        let drift = matches!(&entry.step.action, Action::Check(id) if id == "generated-drift");
        drift && entry.verdict == Verdict::Run
    });
    if compared {
        prepend_notes(
            &mut report,
            crate::sync::key_notes(root).unwrap_or_default(),
        );
    }
    report
}

/// The `code` row of a whole fast or full run. A merge-base run judges the default branch's
/// steps and gets none; the branch pass judges the branch's.
fn unchecked_row(
    root: &Path,
    options: &Options,
    inputs: &Inputs,
    rows: &[Row],
) -> Result<Option<Row>, HarnessError> {
    if !options.partial() && options.tier != Tier::Scheduled && !inputs.from_base {
        unchecked::row(
            root,
            &inputs.project,
            &inputs.branch,
            &inputs.workspace,
            rows,
        )
    } else {
        Ok(None)
    }
}

/// Keep the final log path intact. At the failure line limit, share the first header.
fn notes(
    report: Report,
    first_run: Option<&str>,
    over_budget: Option<String>,
    steps: &[StepTime],
) -> Report {
    let mut report = first_run_note(report, first_run);
    if let Some(note) = reused_note(steps) {
        let total = report.lines.pop();
        report.lines.push(note);
        report.lines.extend(total);
    }
    let mut notes = Vec::new();
    if let Some(note) = over_budget {
        notes.push(note);
    }
    let waiting = steps
        .iter()
        .filter(|step| step.deadline_before_start)
        .count();
    if waiting != 0 {
        notes.push(format!("tier deadline: {waiting} did not start."));
    }
    if notes.is_empty() {
        return report;
    }
    prepend_notes(&mut report, vec![notes.join(" ")]);
    report
}

/// Names the steps whose recorded pass stood in for a run. It goes last, after each failure.
fn reused_note(steps: &[StepTime]) -> Option<String> {
    let reused: Vec<&str> = steps
        .iter()
        .filter(|step| step.reused)
        .map(|step| step.step.as_str())
        .collect();
    (!reused.is_empty()).then(|| {
        format!(
            "reused the pass of {}: same inputs. `--rerun` runs all steps.",
            reused.join(", ")
        )
    })
}

/// Leave room for the original diagnostics, fixes and log paths.
fn prepend_notes(report: &mut Report, mut notes: Vec<String>) {
    if notes.is_empty() {
        return;
    }
    if report.code == ExitCode::Failed
        && report.lines.len() + notes.len() > render::RUN_MAX
        && let Some(first) = report.lines.first_mut()
    {
        first.push(' ');
        first.push_str(&notes.join(" "));
    } else {
        notes.append(&mut report.lines);
        report.lines = notes;
    }
}

/// The planned budget of a fast run when it passes the deadline (ruling R-19).
fn over_budget(limit: Option<Duration>, planned: &[per_unit::Invocation<'_>]) -> Option<String> {
    let seconds = limit?.as_secs();
    let total = planned_budget(planned);
    (total > seconds).then(|| budget_note(total, seconds, &largest_steps(planned)))
}

/// Up to two configured steps with the largest totals (N x `timeout_s`), ties in plan order.
/// A step ID has no length limit, so the count keeps the note short. No unit name appears.
fn largest_steps(planned: &[per_unit::Invocation<'_>]) -> String {
    let mut groups: Vec<(&str, u64, u64)> = Vec::new();
    for entry in planned.iter().map(|invocation| &invocation.planned) {
        let (Verdict::Run, Some(timeout)) = (&entry.verdict, entry.step.timeout_s) else {
            continue;
        };
        let id = entry
            .step
            .id
            .split_once('@')
            .map_or(&*entry.step.id, |(id, _)| id);
        match groups.iter_mut().find(|group| group.0 == id) {
            Some(group) => group.1 += 1,
            None => groups.push((id, 1, u64::from(timeout))),
        }
    }
    groups.sort_by_key(|&(_, count, timeout)| std::cmp::Reverse(count * timeout));
    let named: Vec<String> = groups
        .iter()
        .take(2)
        .map(|(id, count, timeout)| format!("{id} {count} x {timeout} s"))
        .collect();
    named.join(", ")
}

/// The sum of the `timeout_s` values of the steps the run plans to run (ruling R-19).
fn planned_budget(planned: &[per_unit::Invocation<'_>]) -> u64 {
    planned
        .iter()
        .map(|invocation| &invocation.planned)
        .filter(|entry| entry.verdict == Verdict::Run)
        .filter_map(|entry| entry.step.timeout_s)
        .map(u64::from)
        .sum()
}

/// The sum of the limits can exceed the deadline even on a short run (R-19).
fn budget_note(total: u64, seconds: u64, largest: &str) -> String {
    format!(
        "budget: the planned fast steps allow {total} s, over the {seconds} s deadline. \
         Largest: {largest}. Check actual step times in timing.json."
    )
}

/// `report` with the first-run note on its verdict line: the steps that need a merge base
/// were skipped, never passed (ruling R-16).
fn first_run_note(mut report: Report, first_run: Option<&str>) -> Report {
    if let (Some(why), Some(last)) = (first_run, report.lines.last_mut()) {
        *last = format!("{last}; first run ({why}): steps that need a merge base were skipped");
    }
    report
}

/// Ends a gate run: the core steps of a merge-base run as reports, the completed gate
/// ([`finish_run`]), then the ledger records ([`ledger_rows`]).
fn end_gate_run(
    (records, options): (&RecordPaths<'_>, &Options),
    run: &RunInput<'_>,
    rows: Vec<Row>,
    taken: Option<&snapshot::Snapshot>,
    (head, clean): (Option<String>, bool),
) -> Result<Report, HarnessError> {
    let planned = run.planned;
    let rows = core_as_reports(rows, &options.core_reports);
    let report = finish_run((records, options), run.run_dir, &rows, taken, (head, clean))?;
    ledger_rows::record_run(records, options, run, &rows);
    crate::verify::cancellation::check()?;
    let mut report = with_key_notes(records.root, report, planned);
    if report.code == ExitCode::Success && options.level == Level::Top && !options.filter.is_empty()
    {
        render::show_selected_reasons(&mut report.lines, &rows);
    }
    Ok(report)
}

/// The version control of the run, and the checkout whose `.harness/tools` holds the pinned
/// tools: the main checkout with git, the root itself with no VCS.
fn vcs_and_tools_root<'a>(
    root: &Path,
    inputs: &Inputs,
    main: &'a mut Option<PathBuf>,
) -> Result<(Vcs, &'a Path), HarnessError> {
    let (vcs, path) = if inputs.snapshot.is_none() {
        (Vcs::Git, git::main_checkout_of(root)?)
    } else {
        (Vcs::None, root.to_path_buf())
    };
    Ok((vcs, main.insert(path)))
}

/// The `PATH` of the process environment `vars`.
fn path_var(vars: &[(OsString, OsString)]) -> Option<&std::ffi::OsStr> {
    vars.iter()
        .find(|(key, _)| key == "PATH")
        .map(|(_, value)| value.as_os_str())
}

/// The package inputs of the placeholder expansion.
fn package_inputs(root: &Path, inputs: &Inputs) -> PackageInputs {
    PackageInputs {
        packages: inputs.packages.clone(),
        lib_packages: inputs.lib_packages.clone(),
        package_arg: package_arg(root, &inputs.project),
        package_dirs: packages::package_dirs(&inputs.workspace),
    }
}

/// Ends a gate run: [`finish_gate_run`] in a git checkout; with no VCS the advisory record,
/// and the snapshot `taken` at the start written after a green run of the whole tier.
fn finish_run(
    (records, options): (&RecordPaths<'_>, &Options),
    run_dir: &Path,
    rows: &[Row],
    taken: Option<&snapshot::Snapshot>,
    (head, clean): (Option<String>, bool),
) -> Result<Report, HarnessError> {
    crate::verify::cancellation::check()?;
    logs::copy_records_from(&records.gate, run_dir)?;
    crate::verify::failure::Failure::write_all(run_dir, rows)?;
    let root = records.root;
    let Some(taken) = taken else {
        return finish_gate_run(records, options, run_dir, rows, (head, clean));
    };
    options.check_pr(root)?;
    let (mut report, record) = advisory_result(options, run_dir, rows);
    // Only a green run of the whole tier moves the snapshot: a red or partial run leaves the
    // change set as it was, so the next run checks the same files again.
    if report.code == ExitCode::Success && !options.partial() {
        record.write_after(run_dir, || snapshot::stage(root, options.tier, taken))?;
        // The completed gate is authoritative. A leftover marker makes
        // the next run recheck the inputs, so report the extra work.
        let marker = snapshot::pending(root, options.tier);
        let note = match std::fs::remove_file(&marker) {
            Ok(()) => format!(
                "snapshot: {} files in {}",
                taken.files.len(),
                snapshot::file(options.tier)
            ),
            Err(error) => format!(
                "Cannot remove {} ({error}). The next run will recheck the inputs.",
                marker.display()
            ),
        };
        report.lines.push(note);
    } else {
        record.write(run_dir)?;
    }
    Ok(report)
}

/// [`finish_gate_run`] for a checkout with no version control: no head, no clean tree, and
/// the verdict line and `gate.json` carry [`NO_VCS_NOTE`]: the checks that need history were
/// skipped, never passed.
fn advisory_result(options: &Options, run_dir: &Path, rows: &[Row]) -> (Report, GateRecord) {
    let (mut lines, code) = render::render(rows, run_dir);
    if let Some(last) = lines.last_mut() {
        *last = format!("{last}; {NO_VCS_NOTE}");
    }
    let mut recorded = render::record_lines(rows, run_dir);
    if let Some(last) = recorded.last_mut() {
        *last = format!("{last}; {NO_VCS_NOTE}");
    }
    let mut record = gate_record(options, (None, false), &recorded, code);
    record.advisory = Some(NO_VCS_NOTE.to_owned());
    (Report { lines, code }, record)
}

fn is_core_report(row: &Row, core: &[String]) -> bool {
    row.kind != RowKind::GateDiff && core.contains(&row.id)
}

/// Each row of a step in `core` as a `REPORT` row, as [`as_reports`] makes it. A `GATE-DIFF`
/// row stays, so it still shows and still counts as no row.
fn core_as_reports(rows: Vec<Row>, core: &[String]) -> Vec<Row> {
    rows.into_iter()
        .map(|row| {
            if is_core_report(&row, core) {
                as_report(row)
            } else {
                row
            }
        })
        .collect()
}

/// Clears the step records of the folder this run writes, and returns the `HEAD` commit and
/// whether the tree is clean. A gate run also names that checkout in [`logs::HEAD_FILE`]. A
/// report pass leaves the file alone: it names what measured the gate records in
/// `target/quality/`, and a report pass writes none of them. The branch pass after a
/// merge-base run keeps `target/quality/`, which holds the merge-base core records.
fn start_records(
    records: &RecordPaths<'_>,
    options: &Options,
    vcs: Vcs,
) -> Result<(Option<String>, bool), HarnessError> {
    let root = records.root;
    let (head, clean) = match vcs {
        Vcs::Git if options.staged => (git::commit_of(root, "HEAD")?, false),
        Vcs::Git => git::head_and_clean(root)?,
        Vcs::None => (None, false),
    };
    if let Some(pr) = &options.pr
        && vcs == Vcs::Git
    {
        pr.check_head(head.as_deref())?;
    }
    crate::verify::cancellation::check()?;
    match options.rows {
        Rows::Gate => {
            if options.core_reports.is_empty() {
                logs::clear_records_in(&records.gate)?;
            } else {
                logs::clear_records_in(&records.report)?;
            }
            let measured = head
                .clone()
                .map(|commit| logs::MeasuredHead { commit, clean });
            logs::write_head_in(&records.gate, measured.as_ref())?;
        }
        Rows::ReportOnly => logs::clear_records_in(&records.report)?,
    }
    Ok((head, clean))
}

/// Write the final tree state to [`logs::HEAD_FILE`] and the result to `gate.json`.
fn finish_gate_run(
    records: &RecordPaths<'_>,
    options: &Options,
    run_dir: &Path,
    rows: &[Row],
    (head, clean): (Option<String>, bool),
) -> Result<Report, HarnessError> {
    let (mut lines, code) = render::render(rows, run_dir);
    let clean = clean_at_end(records.root, (head.as_deref(), clean))?;
    let at_end = head
        .clone()
        .map(|commit| logs::MeasuredHead { commit, clean });
    logs::write_head_in(&records.gate, at_end.as_ref())?;
    let (recorded, verdict) =
        base_run::record(rows, run_dir, lines.last_mut(), code, options.base_result);
    gate_record(options, (head, clean), &recorded, verdict)
        .write_after(run_dir, || options.check_pr(records.root))?;
    Ok(Report { lines, code })
}

/// The line of a merge-base run whose `--step` IDs all name steps the branch added.
const NO_BASE_STEP: &str =
    "merge-base run: no --step names a step of the merge-base gates file; 0 steps ran";

/// The `--step` IDs the run plans with. A merge-base run drops an ID only when its own gates
/// file and harness checks lack it and the working tree's changed gates file defines it: a
/// step the branch added, which the branch pass runs. A core step ID of [`base::CORE_STEPS`]
/// is never dropped, so a branch cannot turn the core run into one that runs no step. Every other ID stays, so a typo
/// is still a usage error. `None` when every given ID was dropped: the run then has no step.
fn run_filter(options: &Options, inputs: &Inputs) -> Option<Vec<String>> {
    if !inputs.from_base || options.filter.is_empty() {
        return Some(options.filter.clone());
    }
    let steps = options.tier.steps(&inputs.branch);
    let known = |id: &String| {
        steps.iter().any(|step| &step.id == id)
            || CHECKS.iter().any(|entry| entry.harness && entry.id == id)
    };
    let added = |id: &String| {
        inputs
            .tree_file
            .as_ref()
            .is_some_and(|file| options.tier.steps(file).iter().any(|step| &step.id == id))
    };
    let kept: Vec<String> = options
        .filter
        .iter()
        .filter(|id| known(id) || !added(id) || base::CORE_STEPS.contains(&id.as_str()))
        .cloned()
        .collect();
    (!kept.is_empty()).then_some(kept)
}

/// The lines of a report pass. A step without a result is no pass, so beside `not_run` the last
/// line counts the rows as they were.
fn report_lines(rows: Vec<Row>, logs: &Path, not_run: Option<&str>) -> (Vec<String>, ExitCode) {
    let counts = render::last_line(&rows, logs);
    let (mut lines, code) = render::render_report(&as_reports(rows), logs);
    if let (Some(note), Some(last)) = (not_run, lines.last_mut()) {
        *last = format!("INCOMPLETE. {note} {counts}");
    }
    (lines, code)
}

/// Each row of `rows` as a `REPORT` row whose summary names the kind it had, so no row fails
/// the run.
fn as_reports(rows: Vec<Row>) -> Vec<Row> {
    rows.into_iter().map(as_report).collect()
}

/// `row` as a `REPORT` row whose summary names the kind it had.
fn as_report(row: Row) -> Row {
    match row.kind {
        RowKind::Report => row,
        kind @ (RowKind::Pass
        | RowKind::Fail
        | RowKind::Unknown
        | RowKind::Defer
        | RowKind::Skip
        | RowKind::GateDiff) => {
            let summary = row.lines.first().map_or("", String::as_str);
            Row {
                report_findings: None,
                did_not_finish: false,
                lines: vec![format!("was {}: {summary}", kind.label())],
                kind: RowKind::Report,
                id: row.id,
            }
        }
    }
}

/// The checks that read the owner's approval (harness.md). `commits` reads only
/// its checked head, so a fast CI run does not count GitHub's test merge as a branch commit.
const APPROVAL_CHECKS: &[&str] = &["protected-diff", "commits"];

/// The approval checks that read only the checked pull request head, which git and the event
/// file give. Every other approval check needs the GitHub reads.
const HEAD_ONLY_CHECKS: &[&str] = &["commits"];

/// True when a step that runs is a check that reads the owner's approval. Only then does a CI
/// run read the pull request head, and [`needs_github`] says whether it reads GitHub too.
fn reads_approval(planned: &[PlannedStep]) -> bool {
    planned.iter().any(|planned| {
        matches!(planned.verdict, Verdict::Run)
            && matches!(&planned.step.action, Action::Check(id) if APPROVAL_CHECKS.contains(&id.as_str()))
    })
}

/// True when a step that runs is an approval check that is not in [`HEAD_ONLY_CHECKS`]. Only
/// then does a CI run read the reviews, the comments, the author and the code owners from
/// GitHub. A fast run, whose one approval check is `commits`, reads no GitHub API.
fn needs_github(planned: &[PlannedStep]) -> bool {
    planned.iter().any(|planned| {
        matches!(planned.verdict, Verdict::Run)
            && matches!(&planned.step.action, Action::Check(id)
                if APPROVAL_CHECKS.contains(&id.as_str())
                    && !HEAD_ONLY_CHECKS.contains(&id.as_str()))
    })
}

/// The approval facts the checks of a `--ci` run read. A run whose steps read no approval gets
/// `None`. GitHub is read only when [`needs_github`] says so, else only the head.
///
/// # Errors
///
/// Returns the error of [`ci_approval::read`] or [`ci_approval::read_head`].
fn approval_of(
    root: &Path,
    vars: &[(OsString, OsString)],
    merge_base: Option<&str>,
    planned: &[PlannedStep],
    options: &Options,
) -> Result<Option<checks::Approval>, HarnessError> {
    if !options.ci || !reads_approval(planned) {
        return Ok(None);
    }
    let fallback;
    let event = if let Some(text) = options.pr.as_ref().and_then(PrInputs::event) {
        Some(text)
    } else {
        fallback = event::read(vars).ok();
        fallback.as_deref()
    };
    if needs_github(planned) {
        ci_approval::read(root, vars, merge_base, event)
    } else {
        ci_approval::read_head(root, vars, event)
    }
}

/// Select all packages on request or without a merge base. Otherwise use the change set.
fn select_packages(
    (root, workspace): (&Path, &[crates::Crate]),
    scope: CrateScope,
    base: Option<&str>,
    changed: &[PathBuf],
    project: &Project,
) -> Vec<String> {
    match (scope, base) {
        (CrateScope::All | CrateScope::AllUnits, _) | (CrateScope::Changed, None) => {
            workspace.iter().map(|krate| krate.name.clone()).collect()
        }
        (CrateScope::Changed, Some(_)) => {
            packages::changed_packages(root, project, workspace, changed)
        }
    }
}

/// The argv of one package in `{packages}`: empty for cargo's `-p <name>` (the default of the
/// cargo provider), else `[repo] package_arg` or `{path}`.
fn package_arg(root: &Path, project: &Project) -> Vec<String> {
    let words = project.package_arg(root);
    if words == ["-p", "{name}"] {
        Vec::new()
    } else {
        words
    }
}

/// The value of the variable `wanted` in the environment snapshot `vars`, when it is UTF-8.
fn env_var<'a>(vars: &'a [(OsString, OsString)], wanted: &str) -> Option<&'a str> {
    vars.iter()
        .find(|(key, _)| key == wanted)
        .and_then(|(_, value)| value.to_str())
}

fn on_ci_runner(vars: &[(OsString, OsString)]) -> bool {
    ["GITHUB_ACTIONS", "CI"]
        .iter()
        .any(|name| env_var(vars, name).is_some_and(|value| !value.is_empty()))
}

/// The pin policy: unpinned tools are allowed only on a local run with
/// [`pins::ALLOW_UNPINNED`] set to `1`. `--ci` never honours it, and neither does a run on a
/// CI runner, where `GITHUB_ACTIONS` or `CI` is set.
fn pin_policy(options: &Options, vars: &[(OsString, OsString)]) -> pins::Policy {
    let runner = on_ci_runner(vars);
    let opted_out = env_var(vars, pins::ALLOW_UNPINNED) == Some("1");
    if !options.ci && !runner && opted_out {
        pins::Policy::AllowUnpinned
    } else {
        pins::Policy::Pinned
    }
}

/// Where the run happens: `--ci` and the CI event name. A review event is a pull request
/// run too, so it sees a new approval (harness.md).
fn place(options: &Options, event_name: Option<&str>) -> Place {
    match (options.ci, event_name) {
        (false, _) => Place::Local,
        (true, Some(name)) if event::PULL_REQUEST_EVENTS.contains(&name) => Place::CiPullRequest,
        (true, _) => Place::Ci,
    }
}

/// Refuses a planned program step with no parser (HAR-11). A removed step is left out.
fn check_parsers(planned: &[PlannedStep], table: &[(&str, ParserFn)]) -> Result<(), HarnessError> {
    // A removed step does not run, and the branch may have deleted its parser with it.
    for entry in planned
        .iter()
        .filter(|entry| entry.verdict != Verdict::Removed)
    {
        let is_program = matches!(entry.step.action, Action::Program { .. });
        let name = entry.step.parse.parser_of(&entry.step.id);
        if is_program && parsers::find_in(table, name).is_none() {
            return Err(config(if entry.step.parse.parser.is_some() {
                format!(
                    "step {}: no parser named `{name}`; use one of {} or a built-in parser \
                     (HAR-11)",
                    entry.step.id,
                    parsers::GENERIC.join(", ")
                )
            } else {
                format!(
                    "no parser for step {}; set `parser` in harness/gates.toml (one of {}) or \
                     add its parser to PARSERS in runner/src/parsers.rs (HAR-11)",
                    entry.step.id,
                    parsers::GENERIC.join(", ")
                )
            }));
        }
    }
    Ok(())
}

/// Runs the planned steps (`schedule`) and builds their rows in plan order. Each step's
/// record goes to `target/quality/<step>.json`. At the deadline each running step is killed,
/// and each step still waiting fails with `not started`.
///
/// # Errors
///
/// Returns the error of an in-process check, and [`HarnessError::Environment`] when a log or
/// record cannot be written.
pub fn run_steps(input: &RunInput<'_>) -> Result<RunResult, HarnessError> {
    let scratch = crate::config::project::scratch_of(input.root);
    let records = RecordPaths::from_scratch(input.root, &scratch);
    run_steps_in(
        input,
        &records,
        &per_unit::split(input),
        link_locations::Console::Tail,
    )
}

fn skipped_record(planned: &PlannedStep) -> StepRecord {
    let is_lost = matches!(planned.verdict, Verdict::Lost(_) | Verdict::CiUnavailable);
    let state = if is_lost {
        crate::record::StepState::Unknown
    } else {
        crate::record::StepState::Skipped
    };
    StepRecord::new(&planned.step.id, state)
}

/// Runs one step with `left` time before the deadline and returns its record.
fn run_one(
    input: &RunInput<'_>,
    invocation: &per_unit::Invocation<'_>,
    (folders, turn): (&expansion::Folders<'_>, Turn<'_, '_, '_>),
    left: Option<Duration>,
    mut output: step_log::StepLog,
) -> Result<Ended, HarnessError> {
    let step = &invocation.planned.step;
    let begun = Instant::now();
    let mut check = checks::CheckRun::default();
    let mut ran = None;
    let mut pass_key = None;
    let ending = match (&step.action, left) {
        (_, Some(Duration::ZERO)) => not_started(input, &output.path)?,
        (Action::Check(id), _) => {
            drop(turn);
            check.deadline = builtin::check_deadline(
                (input.started, input.deadline),
                (begun, step.timeout_s),
                input.place,
            );
            builtin::run_check(input, id, &output.path, &mut check)?
        }
        (Action::Program { .. }, _) => {
            match run_program_step(
                input,
                invocation,
                (folders, turn),
                (begun, left),
                &mut output,
            )? {
                Ran::Reused(pass) => return reused(step, pass, begun.elapsed(), &output.path),
                Ran::Ended {
                    ending,
                    program,
                    key,
                } => {
                    ran = program;
                    pass_key = key;
                    ending
                }
            }
        }
    };
    let ending = past_deadline(input, ending, &output.path)?;
    let deadline_before_start = matches!(ending, Ending::DeadlineBeforeStart { .. });
    let wall = if deadline_before_start {
        Duration::ZERO
    } else {
        begun.elapsed()
    };
    let tail = output.tail(step, &ending);
    let (mut row, mut record) = render::run_row(
        &StepEnd {
            step,
            ending: &ending,
            wall,
            quality: input.quality,
            log: &output.path,
            tail: &tail,
        },
        check.incomplete,
    );
    output.present(&mut row, &mut record, &ending, input.quality);
    add_tool_notes(&mut row, input, step, ran.as_deref());
    if let Some(reuse) = input.reuse {
        let pass = |key| reuse::Pass::new(key, wall, record.examined, &output.path);
        reuse.keep(step, &row, &record.findings, pass_key.map(pass));
    }
    Ok(Ended {
        row,
        time: StepTime {
            step: step.id.clone(),
            wall_ms: wall.as_millis(),
            reused: false,
            deadline_before_start,
        },
        record,
        timed_out: matches!(ending, Ending::TimedOut { .. }),
    })
}

/// The end of a step whose turn came after the deadline.
fn not_started(input: &RunInput<'_>, log: &Path) -> Result<Ending, HarnessError> {
    write_log(
        log,
        "xtask: the tier deadline passed before this step started\n",
    )?;
    Ok(Ending::DeadlineBeforeStart {
        limit: input.deadline.unwrap_or_default(),
    })
}

/// Names a tool other than the pinned copy, and what a failing step may miss through it.
fn add_tool_notes(row: &mut Row, input: &RunInput<'_>, step: &Step, ran: Option<&Path>) {
    if row.kind.fails() {
        let note = environment_note(input, step);
        if note.is_some() {
            // One fix: the program comes with the environment.
            row.lines.retain(|line| !line.starts_with("fix: install "));
        }
        let note = note.or_else(|| ran.and_then(|path| fallback_note(input, step, path)));
        row.lines.splice(1..1, note);
    }
    if let (Some(note), Some(summary)) = (input.unpinned.get(&step.id), row.lines.first_mut()) {
        *summary = format!("{note}; {summary}");
    }
}

/// The row, time and record of a step whose recorded pass still holds.
fn reused(
    step: &Step,
    pass: &reuse::Pass,
    wall: Duration,
    log: &Path,
) -> Result<Ended, HarnessError> {
    let summary = format!(
        "reused: it passed in {:.1} s on the same inputs",
        Duration::from_millis(pass.wall_ms).as_secs_f64()
    );
    write_log(
        log,
        &format!("xtask: {summary}\nlog: {}\n", pass.log.display()),
    )?;
    Ok(Ended {
        row: Row {
            id: step.id.clone(),
            kind: RowKind::Pass,
            report_findings: None,
            did_not_finish: false,
            lines: vec![summary],
        },
        time: StepTime {
            step: step.id.clone(),
            wall_ms: wall.as_millis(),
            reused: true,
            deadline_before_start: false,
        },
        record: StepRecord {
            examined: pass.examined,
            ..StepRecord::new(&step.id, crate::record::StepState::Ok)
        },
        timed_out: false,
    })
}

/// The first line of a failing step whose unit has a lock file and nothing installed, as in a
/// new worktree: that is the cause to remove first.
fn environment_note(input: &RunInput<'_>, step: &Step) -> Option<String> {
    let Action::Program { program, .. } = &step.action else {
        return None;
    };
    let setup = crate::environment::missing(input.root, &step_folder(input, step), program)?;
    Some(format!("environment not installed; run {setup}"))
}

/// How a program step went.
enum Ran<'a> {
    /// Its recorded pass still holds, so it did not run.
    Reused(&'a reuse::Pass),
    /// It ran, or its time was over before it could. `key` names its inputs.
    Ended {
        ending: Ending,
        program: Option<PathBuf>,
        key: Option<String>,
    },
}

impl Ran<'_> {
    /// The time was over before the program could start.
    fn timed_out(limit: Duration) -> Self {
        Self::Ended {
            ending: Ending::TimedOut { limit },
            program: None,
            key: None,
        }
    }
}

/// The note on a failing step that names no pinned `tool` and ran the copy under
/// `.harness/tools/bin`, because the project has no copy of its own: that copy sees none of
/// the project's dependencies, which may be the whole failure.
fn fallback_note(input: &RunInput<'_>, step: &Step, ran: &Path) -> Option<String> {
    let Action::Program { program, .. } = &step.action else {
        return None;
    };
    if step.tool.is_some() {
        return None;
    }
    ran.starts_with(crate::config::tools::bin_folder(input.tools_root))
        .then(|| {
            format!(
                "note: the project has no {program} of its own in .venv or node_modules, so \
                     the pinned copy ran; it does not see the project's dependencies. Install \
                     them with {program} in the project's own environment, such as `uv sync`"
            )
        })
}

/// The folder `step` runs in.
fn step_folder(input: &RunInput<'_>, step: &Step) -> PathBuf {
    step.dir
        .as_ref()
        .map_or_else(|| input.root.to_path_buf(), |dir| input.root.join(dir))
}

/// The environment of `step`. One that names no pinned `tool` runs the project's own programs
/// first ([`run_step::with_project_bins`]).
fn step_env(input: &RunInput<'_>, step: &Step) -> Result<run_step::Env, HarnessError> {
    let mut passthrough = input.context.project.repo.env_passthrough.clone();
    passthrough.extend_from_slice(&step.env_passthrough);
    let env = run_step::program_env(
        input.parent_env,
        input.tools_root,
        input.place,
        (&step.env, &step.ci_env),
        &passthrough,
    )?;
    let Action::Program { program, .. } = &step.action else {
        return Ok(env);
    };
    let folder = step_folder(input, step);
    let env = run_step::with_program_settings(env, program);
    let checkout = build_folder::Checkout {
        root: input.root,
        folder: &folder,
        scratch: &input.context.project.scratch(input.root),
    };
    let own = [&step.env, &step.ci_env];
    let own = if input.place == Place::Local {
        &own[..1]
    } else {
        &own
    };
    let env = build_folder::separate(env, own, checkout);
    if step.tool.is_some() {
        return Ok(env);
    }
    run_step::with_project_bins(env, (input.root, &folder), program)
}

/// A step that ended after the deadline becomes `FAIL timeout`, whatever it found. An
/// in-process check cannot be killed, so this is where its overrun shows.
fn past_deadline(input: &RunInput<'_>, ending: Ending, log: &Path) -> Result<Ending, HarnessError> {
    let Some(deadline) = input.deadline else {
        return Ok(ending);
    };
    if matches!(
        ending,
        Ending::TimedOut { .. } | Ending::DeadlineBeforeStart { .. }
    ) || input.started.elapsed() <= deadline
    {
        return Ok(ending);
    }
    let text = format!(
        "{}xtask: the step ended after the tier deadline of {} s\n",
        std::fs::read_to_string(log).unwrap_or_default(),
        deadline.as_secs()
    );
    write_log(log, &text)?;
    Ok(Ending::TimedOut { limit: deadline })
}

/// The step's own timeout, or the time left before the deadline when that is less.
fn time_limit(step: &Step, left: Option<Duration>) -> Duration {
    let own = step
        .timeout_s
        .map_or(MAX_TIMEOUT, |s| Duration::from_secs(u64::from(s)));
    left.map_or(own, |time| own.min(time))
}

/// Runs a program step under its own timeout and the time left before the deadline. It keeps its
/// `turn` until it is clear whether the program starts.
fn run_program_step<'a>(
    input: &RunInput<'a>,
    invocation: &per_unit::Invocation<'_>,
    (folders, mut turn): (&expansion::Folders<'_>, Turn<'_, '_, '_>),
    (begun, left): (Instant, Option<Duration>),
    output: &mut step_log::StepLog,
) -> Result<Ran<'a>, HarnessError> {
    let log = &output.path;
    let step = &invocation.planned.step;
    let Action::Program { program, args } = &step.action else {
        return Err(config(format!("step {} has no program", step.id)));
    };
    let deadline = run_step::Deadline {
        start: begun,
        limit: time_limit(step, left),
        place: input.place,
    };
    let configured = turn
        .locks
        .arguments(step.dir.as_deref(), program, args.clone(), deadline);
    if deadline.start.elapsed() >= deadline.limit {
        return late_arguments(log, configured.err(), deadline.limit);
    }
    let configured = configured?;
    let env = step_env(input, step)?;
    let program = run_step::resolve_program(program, &env);
    let pinned = !input.unpinned.contains_key(&step.id);
    let key = input.reuse.filter(|_| pinned).and_then(|reuse| {
        reuse.key(
            step,
            &invocation.expanded(input, folders, &configured),
            &program,
            &env,
        )
    });
    let find = |reuse: &'a reuse::Reuse<'a>| reuse.find_or_start(step, key.as_deref());
    if let Some(pass) = input.reuse.and_then(find) {
        return Ok(Ran::Reused(pass));
    }
    drop(turn);
    let (mut argv, report) = invocation.arguments(input, folders, configured)?;
    if output.locations.is_some() {
        argv.splice(0..0, ["--format=json".to_owned()]);
    }
    let parser = parsers::find_in(input.parsers, step.parse.parser_of(&step.id))
        .ok_or_else(|| config(format!("no parser for step {}", step.id)))?;
    let remaining = deadline.limit.saturating_sub(deadline.start.elapsed());
    if remaining.is_zero() {
        write_log(log, "xtask: timeout preparing the program environment\n")?;
        return Ok(Ran::timed_out(deadline.limit));
    }
    let question = match asking::ask(input, step, remaining) {
        Ok(question) => question,
        Err(error) => return asking::failed(log, &error),
    };
    let env = env
        .into_iter()
        .chain(asking::variables(question.as_ref()))
        .collect();
    let spec = ProgramSpec {
        program,
        args: argv,
        env,
        cwd: step_folder(input, step),
        timeout: remaining,
        log: log.clone(),
    };
    let reports = input.reports;
    let old = reports.and_then(|reports| reports.before_start(input.root, step));
    let started = SystemTime::now();
    let mut run = run_step::run_program_at(&spec, input.place);
    crate::verify::cancellation::check()?;
    if let Some(locations) = &mut output.locations {
        locations.redact(&mut run);
    }
    let ending = program_ending(
        (input, step),
        (parser, report),
        (&run, deadline.limit),
        (started, old.as_ref(), question.as_ref()),
    );
    Ok(Ran::Ended {
        ending,
        program: run.fault.is_none().then_some(spec.program),
        key,
    })
}

/// Reads the output of a program that ran.
fn program_ending(
    (input, step): (&RunInput<'_>, &Step),
    (parser, report): (ParserFn, Option<String>),
    (run, limit): (&run_step::ProgramRun, Duration),
    (started, old, asked): (
        SystemTime,
        Option<&parsers::OldReport>,
        Option<&asking::Pending<'_>>,
    ),
) -> Ending {
    let (mut parser, mut parse) = (parser, std::borrow::Cow::Borrowed(&step.parse));
    if let Some(path) = report {
        parser = junit::parser(step, Path::new(&path), parser);
        parse.to_mut().report = Some(path);
    }
    let context = ParseContext {
        spec: &parse,
        root: input.root,
        started,
        old,
        merge_base: input.context.merge_base,
        question: asking::question(input, asked),
    };
    render::program_ending(run, limit, parser, &context)
}

/// The time of the step ended before its arguments were known.
fn late_arguments<'a>(
    log: &Path,
    error: Option<HarnessError>,
    limit: Duration,
) -> Result<Ran<'a>, HarnessError> {
    let detail = error.map_or_else(String::new, |error| error.to_string());
    let text = format!("xtask: timeout preparing program arguments\n{detail}\n");
    write_log(log, &text)?;
    Ok(Ran::timed_out(limit))
}

fn write_log(log: &Path, text: &str) -> Result<(), HarnessError> {
    std::fs::write(log, text).map_err(|error| HarnessError::Environment {
        what: format!("cannot write the log {}: {error}", log.display()),
        install: "check that the checkout folder is writable".to_owned(),
    })
}

/// Whether the run checked one clean commit: the tree was clean at the start, is clean at the
/// end, and `HEAD` is still `head`. A commit or an edit made during the run gives false. An
/// edit made and then reverted during the run is not seen.
fn clean_at_end(root: &Path, (head, clean): (Option<&str>, bool)) -> Result<bool, HarnessError> {
    if !clean {
        return Ok(false);
    }
    let (now, still) = git::head_and_clean(root)?;
    Ok(still && now.as_deref() == head)
}

/// The record `evidence` reads from the run folder: the tier, the head commit at the start and
/// whether the tree was clean at the start and the end with that head, the exit code, the
/// printed lines, and the `--step` and `--staged` limits.
fn gate_record(
    options: &Options,
    (head, clean): (Option<String>, bool),
    lines: &[String],
    code: ExitCode,
) -> GateRecord {
    GateRecord {
        tier: options.tier.name().to_owned(),
        head,
        clean,
        code: code as u8,
        lines: lines.to_vec(),
        steps: options.filter.clone(),
        skip: options.skip.clone(),
        shard: options
            .shard
            .map(|(shard, shards)| format!("{shard}/{shards}")),
        staged: options.staged,
        selection: (options.selection != Selection::Tier).then_some(options.selection),
        advisory: None,
    }
}

/// Writes the wall time of the tier and of each step to `timing.json` (QM-103).
fn write_timing(run_dir: &Path, tier: Tier, result: &RunResult) -> Result<(), HarnessError> {
    let value = serde_json::json!({
        "tier": tier.name(),
        "wall_ms": result.wall.as_millis(),
        "steps": result.walls,
    });
    write_log(&run_dir.join("timing.json"), &format!("{value:#}\n"))
}

#[cfg(test)]
mod tests;
