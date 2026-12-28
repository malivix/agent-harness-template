//! The tests of the `plan` module, in their own file.

use std::path::{Path, PathBuf};

use super::*;
use crate::checks::{CheckContext, CheckEntry, CheckOutput};
use crate::config::gates::{Action, GatesFile};
use crate::exit::{ExitCode, HarnessError};

const HEAD: &str = "version = 1\n[repo]\ndefault_branch = \"main\"\n";
const FMT: &str = "[[fast]]\nid = \"fmt\"\nprogram = \"cargo\"\nargs = [\"fmt\"]\ntimeout_s = 30\n";
const TEST: &str =
    "[[fast]]\nid = \"test\"\nprogram = \"cargo\"\nscope = \"changed-crates\"\ntimeout_s = 60\n";
const DOCS: &str =
    "[[fast]]\nid = \"docs\"\nprogram = \"cargo\"\nwhen_changed = [\"docs/**\"]\ntimeout_s = 10\n";
const MUTANTS: &str =
    "[[fast]]\nid = \"mutants\"\nprogram = \"cargo\"\ndefer_to_ci = true\ntimeout_s = 100\n";
const DIFF: &str = "[[fast]]\nid = \"diff-check\"\ncheck = \"diff-check\"\n";
const DOCTEST: &str = "[[fast]]\nid = \"doctest\"\nprogram = \"cargo\"\n\
                       scope = \"changed-crates\"\npackages = \"lib\"\ntimeout_s = 60\n";
const DUPLICATES: &str = "[[fast]]\nid = \"copies\"\ncheck = \"duplicates\"\n";
const LAYERS: &str = "[[fast]]\nid = \"layers\"\ncheck = \"layers\"\n";
const AGENTS: &str = "[[fast]]\nid = \"agents-md\"\ncheck = \"agents-md\"\n";
const AGENTS_DOCS: &str =
    "[[fast]]\nid = \"agents-md\"\ncheck = \"agents-md\"\nwhen_changed = [\"docs/**\"]\n";
const COMMITS: &str = "[[fast]]\nid = \"commits\"\ncheck = \"commits\"\n";
const INTEGRITY: &str = "[[fast]]\nid = \"test-integrity\"\ncheck = \"test-integrity\"\n";
const AGENTS_EXTRA: &str = "[[fast]]\nid = \"agents-extra\"\ncheck = \"agents-md\"\n";

#[expect(clippy::unnecessary_wraps, reason = "a CheckFn returns a Result")]
fn pass(
    _: &CheckContext<'_>,
    _: &mut crate::checks::CheckRun,
) -> Result<CheckOutput, HarnessError> {
    Ok(CheckOutput::default())
}

const REGISTRY: &[CheckEntry] = &[
    CheckEntry {
        id: "agents-md",
        run: pass,
        harness: true,
        needs_merge_base: false,
    },
    CheckEntry {
        id: "diff-check",
        run: pass,
        harness: false,
        needs_merge_base: true,
    },
    CheckEntry {
        id: "duplicates",
        run: pass,
        harness: false,
        needs_merge_base: true,
    },
    CheckEntry {
        id: "layers",
        run: pass,
        harness: false,
        needs_merge_base: false,
    },
    CheckEntry {
        id: "commits",
        run: pass,
        harness: false,
        needs_merge_base: true,
    },
    CheckEntry {
        id: "test-integrity",
        run: pass,
        harness: false,
        needs_merge_base: true,
    },
    CheckEntry {
        id: "protected-diff",
        run: pass,
        harness: false,
        needs_merge_base: true,
    },
];

fn gates(steps: &[&str]) -> GatesFile {
    GatesFile::from_toml_with(&format!("{HEAD}{}", steps.concat()), REGISTRY).unwrap()
}

/// What the default branch holds, as the test owns it.
enum Base {
    Copy(GatesFile),
    Mismatch(GatesFile),
    Scaffold,
    NoRef,
}

/// A run on a branch whose gates file equals the default branch's, with a change in
/// `xtask/` and a merge base.
struct Case {
    branch: GatesFile,
    base: Base,
    filter: Vec<String>,
    skip: Vec<String>,
    selection: Selection,
    changed: Vec<PathBuf>,
    packages: Vec<String>,
    lib_packages: Vec<String>,
    merge_base: Option<String>,
    history: History,
    crates: CrateScope,
    place: Place,
    tier: Tier,
}

impl Case {
    fn new(steps: &[&str]) -> Self {
        Self {
            branch: gates(steps),
            base: Base::Copy(gates(steps)),
            filter: Vec::new(),
            skip: Vec::new(),
            selection: Selection::Tier,
            changed: vec![PathBuf::from("xtask/src/lib.rs")],
            packages: Vec::new(),
            lib_packages: Vec::new(),
            merge_base: Some("abc123".to_owned()),
            history: History::AsFound,
            crates: CrateScope::Changed,
            place: Place::Local,
            tier: Tier::Fast,
        }
    }

    fn plan(&self) -> Result<Vec<PlannedStep>, HarnessError> {
        plan(&PlanInput {
            root: Path::new("."),
            uses_base: None,
            tier: self.tier,
            branch: &self.branch,
            baseline: match &self.base {
                Base::Copy(file) => Baseline::Default(file),
                Base::Mismatch(file) => Baseline::Mismatch(file),
                Base::Scaffold => Baseline::Scaffold,
                Base::NoRef => Baseline::NoRef,
            },
            registry: REGISTRY,
            filter: &self.filter,
            skip: &self.skip,
            selection: self.selection,
            changed_files: &self.changed,
            packages: &self.packages,
            lib_packages: &self.lib_packages,
            merge_base: self.merge_base.as_deref(),
            history: self.history,
            crates: self.crates,
            place: self.place,
        })
    }

    fn verdict(&self, id: &str) -> Verdict {
        let planned = self.plan().unwrap();
        planned
            .into_iter()
            .find(|entry| entry.step.id == id)
            .map(|entry| entry.verdict)
            .unwrap()
    }
}

fn ids(planned: &[PlannedStep]) -> Vec<&str> {
    planned.iter().map(|entry| entry.step.id.as_str()).collect()
}

#[test]
fn step_filter_keeps_named_steps() {
    let mut case = Case::new(&[FMT, TEST, AGENTS]);
    case.filter = vec!["fmt".to_owned()];
    assert_eq!(ids(&case.plan().unwrap()), ["fmt"]);
}

/// `--skip` leaves out the named steps and keeps every other one, a step the branch removed
/// included; an unknown ID is a usage error, as for `--step`.
#[test]
fn skip_leaves_out_only_the_named_steps() {
    let mut case = Case::new(&[FMT, TEST, AGENTS]);
    case.skip = vec!["fmt".to_owned()];
    let plan = case.plan().unwrap();
    let planned = ids(&plan);
    assert!(!planned.contains(&"fmt"), "{planned:?}");
    assert!(planned.contains(&"agents-md"), "{planned:?}");
    case.skip = vec!["nope".to_owned()];
    assert_eq!(case.plan().unwrap_err().exit_code(), ExitCode::Usage);
}

/// R-336, R-345: `--pre-commit` keeps every in-process check except `commits` (it judges
/// commits that exist) and only the program steps marked `pre_commit = true`. With `--step`
/// both limits apply.
#[test]
fn pre_commit_keeps_checks_and_marked_steps() {
    const QUICK_FMT: &str = "[[fast]]\nid = \"fmt\"\nprogram = \"cargo\"\nargs = [\"fmt\"]\n\
                             timeout_s = 30\npre_commit = true\n";
    let mut case = Case::new(&[QUICK_FMT, TEST, AGENTS, COMMITS]);
    assert_eq!(ids(&case.plan().unwrap()).len(), 4);
    case.selection = Selection::PreCommit;
    let plan = case.plan().unwrap();
    let mut planned = ids(&plan);
    planned.sort_unstable();
    assert_eq!(planned, ["agents-md", "fmt"]);
    case.filter = vec!["test".to_owned()];
    assert_eq!(ids(&case.plan().unwrap()), Vec::<&str>::new());
}

#[test]
fn unknown_step_filter_is_usage() {
    let mut case = Case::new(&[FMT]);
    case.filter = vec!["nope".to_owned()];
    let error = case.plan().unwrap_err();
    assert_eq!(error.exit_code(), ExitCode::Usage);
    assert!(error.to_string().contains("nope"), "{error}");
}

#[test]
fn changed_crates_scope_skips_when_none_changed() {
    let case = Case::new(&[TEST]);
    assert_eq!(
        case.verdict("test"),
        Verdict::Skip("no crate changed".to_owned())
    );
}

#[test]
fn lib_packages_step_skips_without_a_library_crate() {
    let mut case = Case::new(&[DOCTEST]);
    case.packages = vec!["acme".to_owned()];
    assert_eq!(
        case.verdict("doctest"),
        Verdict::Skip("no changed crate has a library target".to_owned())
    );
    case.merge_base = None;
    assert_eq!(
        case.verdict("doctest"),
        Verdict::Skip("no changed crate has a library target".to_owned())
    );
}

#[test]
fn lib_packages_step_runs_with_a_library_crate() {
    let mut case = Case::new(&[DOCTEST]);
    case.packages = vec!["acme".to_owned(), "xtask".to_owned()];
    case.lib_packages = vec!["xtask".to_owned()];
    assert_eq!(case.verdict("doctest"), Verdict::Run);
}

#[test]
fn when_changed_skips_on_no_match() {
    let case = Case::new(&[DOCS]);
    assert_eq!(
        case.verdict("docs"),
        Verdict::Skip("no changed path matches".to_owned())
    );
}

/// A change of documents alone runs no tests, here and in CI.
#[test]
fn an_excluded_path_skips_the_step_everywhere() {
    let step = "[[fast]]\nid = \"unit\"\nprogram = \"cargo\"\n\
                when_changed = [\"**\", \"!**/*.md\"]\ntimeout_s = 10\n";
    let mut case = Case::new(&[step]);
    case.changed = vec![PathBuf::from("README.md"), PathBuf::from("docs/a.md")];
    assert_eq!(
        case.verdict("unit"),
        Verdict::Skip("no changed path matches".to_owned())
    );
    case.place = Place::Ci;
    assert!(matches!(case.verdict("unit"), Verdict::Skip(_)));
    case.changed.push(PathBuf::from("src/a.py"));
    assert_eq!(case.verdict("unit"), Verdict::Run);
}

#[test]
fn all_crates_flag_overrides_skip() {
    let mut case = Case::new(&[TEST]);
    case.crates = CrateScope::All;
    assert_eq!(case.verdict("test"), Verdict::Run);
}

#[test]
fn all_units_does_not_override_workspace_paths_or_deferred_checks() {
    let mut case = Case::new(&[DOCS, MUTANTS, DIFF, DOCTEST]);
    case.crates = CrateScope::AllUnits;
    case.packages = vec!["service".to_owned()];
    assert_eq!(
        case.verdict("docs"),
        Verdict::Skip("no changed path matches".to_owned())
    );
    assert_eq!(case.verdict("mutants"), Verdict::Defer);
    assert_eq!(
        case.verdict("doctest"),
        Verdict::Skip("no changed crate has a library target".to_owned())
    );
    case.merge_base = None;
    assert_eq!(
        case.verdict("diff-check"),
        Verdict::Skip("no merge base".to_owned())
    );
}

#[test]
fn defer_to_ci_defers_without_ci_flag() {
    let case = Case::new(&[MUTANTS]);
    assert_eq!(case.verdict("mutants"), Verdict::Defer);
}

#[test]
fn defer_to_ci_runs_with_ci_flag() {
    let mut case = Case::new(&[MUTANTS]);
    case.place = Place::Ci;
    assert_eq!(case.verdict("mutants"), Verdict::Run);
}

#[test]
fn check_needing_merge_base_skips_without_one() {
    let mut case = Case::new(&[DIFF]);
    case.merge_base = None;
    assert_eq!(
        case.verdict("diff-check"),
        Verdict::Skip("no merge base".to_owned())
    );
}

#[test]
fn missing_merge_base_fails_on_ci_pull_request() {
    let mut case = Case::new(&[DIFF]);
    case.merge_base = None;
    case.place = Place::CiPullRequest;
    let error = case.plan().unwrap_err();
    assert_eq!(error.exit_code(), ExitCode::Config);
    assert!(
        error.to_string().contains("fetch the full history"),
        "{error}"
    );
}

/// Option B of harness.md: the branch gates its own steps, so a removed step only
/// gets its `GATE-DIFF` mark and does not run.
#[test]
fn removed_step_is_marked_and_does_not_run() {
    let mut case = Case::new(&[LAYERS]);
    case.base = Base::Copy(gates(&[FMT, LAYERS]));
    let planned = case.plan().unwrap();
    assert_eq!(ids(&planned), ["agents-md", "layers", "fmt"]);
    let fmt = planned.iter().find(|entry| entry.step.id == "fmt").unwrap();
    assert!(fmt.gate_diff);
    assert_eq!(fmt.verdict, Verdict::Removed);
    let layers = planned
        .iter()
        .find(|entry| entry.step.id == "layers")
        .unwrap();
    assert!(!layers.gate_diff);
}

/// The step stays in the file, so only the plan can say that the change stops it for good.
#[test]
fn a_step_that_the_change_switches_off_says_so() {
    let on = "[[fast]]\nid = \"unit\"\nprogram = \"pytest\"\ntimeout_s = 30\n";
    let why = |old: &str, new: &str| {
        let mut case = Case::new(&[&format!("{on}{new}")]);
        case.base = Base::Copy(gates(&[&format!("{on}{old}")]));
        let verdict = case.verdict("unit");
        let Verdict::Skip(why) = verdict else {
            return format!("{verdict:?}");
        };
        why
    };
    let (gone, nowhere) = (
        "uses = [\"no-such.toml\"]\n",
        "when_changed = [\"no-such/**\"]\n",
    );
    let of_uses =
        "this change switches it off: `uses` in harness/gates.toml names nothing that is here";
    let of_paths =
        "this change switches it off: `when_changed` in harness/gates.toml matches no file";
    assert_eq!(why("", gone), of_uses);
    assert_eq!(why("uses = [\"Cargo.toml\"]\n", gone), of_uses);
    assert_eq!(why("", nowhere), of_paths);
    // It was off before, or it only waits for a change of its files.
    assert!(why(gone, gone).starts_with("not set up"));
    let other = "uses = [\"no-other.toml\"]\n";
    assert!(why(other, gone).starts_with("not set up"));
    assert_eq!(why(nowhere, nowhere), "no changed path matches");
    assert_eq!(
        why("", "when_changed = [\"tests/**\"]\n"),
        "no changed path matches"
    );
}

#[test]
fn changed_step_runs_branch_version() {
    // The fast tier caps its timeouts at 480 seconds in all, so this case uses the full tier.
    let full = FMT.replace("[[fast]]", "[[full]]");
    let mut case = Case::new(&[&full]);
    case.tier = Tier::Full;
    case.branch = gates(&[&full.replace("timeout_s = 30", "timeout_s = 900")]);
    let planned = case.plan().unwrap();
    let fmt: Vec<&PlannedStep> = planned.iter().filter(|e| e.step.id == "fmt").collect();
    assert_eq!(fmt.len(), 1);
    assert_eq!(fmt[0].step.timeout_s, Some(900));
    assert!(fmt[0].gate_diff);
}

#[test]
fn added_step_runs() {
    let mut case = Case::new(&[FMT]);
    case.branch = gates(&[FMT, LAYERS]);
    let planned = case.plan().unwrap();
    assert_eq!(ids(&planned), ["agents-md", "fmt", "layers"]);
    let layers = &planned[2];
    assert_eq!(layers.step.action, Action::Check("layers".to_owned()));
    assert_eq!(layers.verdict, Verdict::Run);
    assert!(!layers.gate_diff);
    assert!(!planned[1].gate_diff);
}

#[test]
fn first_scaffold_runs_branch_copy() {
    let mut case = Case::new(&[FMT, LAYERS]);
    case.base = Base::Scaffold;
    let planned = case.plan().unwrap();
    assert_eq!(ids(&planned), ["agents-md", "fmt", "layers"]);
    let gate_steps = planned.iter().filter(|entry| entry.step.id != "agents-md");
    assert!(gate_steps.clone().count() == 2 && gate_steps.into_iter().all(|e| e.gate_diff));
}

#[test]
fn harness_checks_come_first_once() {
    let case = Case::new(&[FMT, AGENTS]);
    let planned = case.plan().unwrap();
    assert_eq!(ids(&planned), ["agents-md", "fmt"]);
}

fn config_message(case: &Case) -> String {
    let error = case.plan().unwrap_err();
    assert_eq!(error.exit_code(), ExitCode::Config, "{error}");
    error.to_string()
}

#[test]
fn ci_without_merge_base_is_config() {
    let mut case = Case::new(&[FMT]);
    case.merge_base = None;
    case.place = Place::Ci;
    assert!(config_message(&case).contains("fetch the full history"));
}

#[test]
fn ci_without_default_ref_is_config() {
    for place in [Place::Ci, Place::CiPullRequest] {
        let mut case = Case::new(&[FMT]);
        case.base = Base::NoRef;
        case.place = place;
        assert!(config_message(&case).contains("fetch the full history"));
    }
}

#[test]
fn default_tip_run_without_merge_base_fails_closed() {
    let mut case = Case::new(&[TEST, DIFF]);
    case.merge_base = None;
    case.place = Place::CiDefaultTip;
    assert_eq!(case.verdict("test"), Verdict::Run);
    assert_eq!(
        case.verdict("diff-check"),
        Verdict::Skip("no merge base".to_owned())
    );
    case.base = Base::NoRef;
    assert!(config_message(&case).contains("fetch the full history"));
}

#[test]
fn local_run_without_merge_base_fails_closed() {
    let mut case = Case::new(&[TEST, DOCS, DIFF]);
    case.merge_base = None;
    assert_eq!(case.verdict("test"), Verdict::Run);
    assert_eq!(case.verdict("docs"), Verdict::Run);
    assert_eq!(
        case.verdict("diff-check"),
        Verdict::Skip("no merge base".to_owned())
    );
}

/// Before the first commit of a branch, `HEAD` is the merge base. `duplicates` compares with it.
#[test]
fn uncommitted_work_on_the_default_tip_is_compared_with_head() {
    let mut case = Case::new(&[DUPLICATES, DIFF]);
    case.merge_base = None;
    let skip = Verdict::Skip("no merge base".to_owned());
    assert_eq!(case.verdict("copies"), skip);
    case.history = History::LocalTip;
    assert_eq!(case.verdict("copies"), Verdict::Run);
    assert_eq!(case.verdict("diff-check"), skip);
}

/// `harness check` finds a weakened test in the open edits on the default branch, so `verify` does
/// too. A clean tree there has no change.
#[test]
fn open_edits_on_the_default_tip_are_judged_like_a_branch() {
    let protected = "[[fast]]\nid = \"protected-diff\"\ncheck = \"protected-diff\"\n";
    let commits = "[[fast]]\nid = \"commits\"\ncheck = \"commits\"\n";
    let mut case = Case::new(&[protected, commits]);
    case.merge_base = None;
    let skip = Verdict::Skip("no merge base".to_owned());
    for (history, verdict) in [
        (History::LocalTip, &Verdict::Run),
        (History::DefaultTip, &skip),
    ] {
        case.history = history;
        assert_eq!(&case.verdict("protected-diff"), verdict);
        assert_eq!(case.verdict("commits"), skip, "no commit to judge");
    }
    for id in ["duplicates", "test-integrity", "test-lists"] {
        assert!(compares_with_head(id), "{id}");
    }
}

#[test]
fn local_run_without_default_ref_marks_every_step() {
    let mut case = Case::new(&[FMT, LAYERS]);
    case.base = Base::NoRef;
    let planned = case.plan().unwrap();
    let gate_steps: Vec<&PlannedStep> = planned
        .iter()
        .filter(|e| e.step.id != "agents-md")
        .collect();
    assert_eq!(gate_steps.len(), 2);
    assert!(gate_steps.iter().all(|entry| entry.gate_diff));
}

#[test]
fn mismatched_default_copy_marks_every_step() {
    let mut case = Case::new(&[FMT, LAYERS]);
    case.base = Base::Mismatch(gates(&[FMT, LAYERS]));
    let planned = case.plan().unwrap();
    assert_eq!(ids(&planned), ["agents-md", "fmt", "layers"]);
    assert!(planned[1..].iter().all(|entry| entry.gate_diff));
    assert!(
        !planned[0].gate_diff,
        "the plain harness step is not a gates step"
    );
}

#[test]
fn harness_check_runs_its_branch_form() {
    let mut case = Case::new(&[FMT, AGENTS]);
    case.base = Base::Copy(gates(&[FMT, AGENTS_DOCS]));
    let planned = case.plan().unwrap();
    assert_eq!(ids(&planned), ["agents-md", "fmt"]);
    assert_eq!(planned[0].step.when_changed, Vec::<String>::new());
    assert!(planned[0].gate_diff);
}

#[test]
fn branch_added_harness_step_runs_as_report() {
    let mut case = Case::new(&[FMT]);
    case.branch = gates(&[FMT, AGENTS_DOCS, AGENTS_EXTRA]);
    let planned = case.plan().unwrap();
    // The step under the check's own ID is the front step in its branch form. A step that
    // names the check under another ID runs as a report.
    assert_eq!(ids(&planned), ["agents-md", "fmt", "agents-extra"]);
    assert_ne!(planned[0].step, harness_step("agents-md"));
    assert!(!planned[0].step.report_only);
    assert!(planned[2].step.report_only && !planned[1].step.report_only);
    assert_eq!(planned[0].step.when_changed, ["docs/**"]);
}

#[test]
fn first_scaffold_harness_step_naming_a_check_is_a_report() {
    let mut case = Case::new(&[
        FMT,
        AGENTS,
        AGENTS_DOCS
            .replace("agents-md\"\nc", "agents-docs\"\nc")
            .as_str(),
    ]);
    case.base = Base::Scaffold;
    let planned = case.plan().unwrap();
    assert_eq!(ids(&planned), ["agents-md", "fmt", "agents-docs"]);
    assert!(planned[2].step.report_only);
}

#[test]
fn first_scaffold_report_copy_of_a_harness_step_runs_once() {
    let report = "[[fast]]\nid = \"agents-md\"\ncheck = \"agents-md\"\nreport_only = true\n";
    let mut case = Case::new(&[FMT, report]);
    case.base = Base::Scaffold;
    assert_eq!(ids(&case.plan().unwrap()), ["agents-md", "fmt"]);
}

#[test]
fn first_scaffold_plain_harness_copy_runs_once() {
    let mut case = Case::new(&[FMT, AGENTS]);
    case.base = Base::Scaffold;
    let planned = case.plan().unwrap();
    assert_eq!(ids(&planned), ["agents-md", "fmt"]);
    assert!(!planned[0].step.report_only);
}

#[test]
fn ci_on_the_default_branch_tip_runs_every_step() {
    for place in [Place::Ci, Place::CiPullRequest] {
        let mut case = Case::new(&[TEST, DOCS, DIFF]);
        case.merge_base = None;
        case.history = History::DefaultTip;
        case.place = place;
        assert_eq!(case.verdict("test"), Verdict::Run);
        assert_eq!(case.verdict("docs"), Verdict::Run);
        assert_eq!(
            case.verdict("diff-check"),
            Verdict::Skip("no merge base".to_owned())
        );
    }
}

#[test]
fn diff_coverage_without_merge_base_skips() {
    let step = "[[full]]\nid = \"diff-coverage\"\nprogram = \"cargo\"\nargs = [\"llvm-cov\"]\n\
                timeout_s = 70\n";
    for history in [History::AsFound, History::DefaultTip] {
        let mut case = Case::new(&[step]);
        case.tier = Tier::Full;
        case.merge_base = None;
        case.history = history;
        assert_eq!(
            case.verdict("diff-coverage"),
            Verdict::Skip("no merge base".to_owned()),
            "{history:?}"
        );
    }
}

/// R-336: a pre-commit run leaves out a removed program step without `pre_commit`, as it
/// leaves out the step itself; a removed check keeps its `GATE-DIFF` row.
#[test]
fn a_pre_commit_run_leaves_out_a_removed_unmarked_step() {
    let mut case = Case::new(&[AGENTS]);
    case.base = Base::Copy(gates(&[FMT, AGENTS, LAYERS]));
    case.selection = Selection::PreCommit;
    let planned = case.plan().unwrap();
    assert_eq!(ids(&planned), ["agents-md", "layers"]);
    assert_eq!(planned[1].verdict, Verdict::Removed);
}

/// R-331: a `[[ci.jobs]]` row runs `--step <id>` and the `full` job `--skip <id>`. When the
/// branch removes or renames that step, the row job plans it as removed, so it prints the
/// `GATE-DIFF` row once, and the `full` job leaves it out. Neither is a usage error.
#[test]
fn a_removed_step_named_by_step_or_skip_is_marked_once() {
    let mut case = Case::new(&[LAYERS]);
    case.base = Base::Copy(gates(&[FMT, LAYERS]));
    case.filter = vec!["fmt".to_owned()];
    let planned = case.plan().unwrap();
    assert_eq!(ids(&planned), ["fmt"]);
    assert_eq!(planned[0].verdict, Verdict::Removed);
    assert!(planned[0].gate_diff);
    case.filter = vec!["layers".to_owned()];
    assert_eq!(ids(&case.plan().unwrap()), ["layers"]);
    case.filter = Vec::new();
    case.skip = vec!["fmt".to_owned()];
    assert_eq!(ids(&case.plan().unwrap()), ["agents-md", "layers"]);
    case.skip = vec!["nope".to_owned()];
    assert_eq!(case.plan().unwrap_err().exit_code(), ExitCode::Usage);
}

/// The merge-base run passes the default copy as the branch file, so it plans the
/// default-branch steps unmarked, as before option B.
#[test]
fn default_copy_as_branch_plans_default_steps() {
    let default = gates(&[FMT, AGENTS_DOCS, LAYERS]);
    let mut case = Case::new(&[FMT, AGENTS_DOCS, LAYERS]);
    case.branch = default.clone();
    case.base = Base::Copy(default);
    let planned = case.plan().unwrap();
    assert_eq!(ids(&planned), ["agents-md", "fmt", "layers"]);
    assert_eq!(planned[0].step.when_changed, ["docs/**"]);
    assert!(planned.iter().all(|entry| !entry.gate_diff));
    assert!(
        planned
            .iter()
            .all(|entry| entry.verdict != Verdict::Removed)
    );
}

/// Protect the judges (design D-7 item 5, ruling R-28): a core check that the default copy
/// holds is never removed by the branch. It runs in its default form and keeps its
/// `GATE-DIFF` mark.
#[test]
fn a_core_check_the_branch_removed_runs_from_the_default_copy() {
    let mut case = Case::new(&[FMT]);
    case.base = Base::Copy(gates(&[FMT, INTEGRITY]));
    let planned = case.plan().unwrap();
    let integrity = planned
        .iter()
        .find(|entry| entry.step.id == "test-integrity")
        .unwrap();
    assert_eq!(integrity.verdict, Verdict::Run);
    assert!(integrity.gate_diff);
    assert_eq!(
        integrity.step.action,
        Action::Check("test-integrity".to_owned())
    );
    assert!(!integrity.step.report_only);
}

/// A branch may not weaken a core check: `report_only`, a `when_changed` list, a renamed ID
/// or a program in its place all leave the default form running.
#[test]
fn a_core_check_the_branch_weakened_runs_in_its_default_form() {
    let weakened = [
        INTEGRITY.replace(
            "check = \"test-integrity\"",
            "check = \"test-integrity\"\nreport_only = true",
        ),
        INTEGRITY.replace(
            "check = \"test-integrity\"",
            "check = \"test-integrity\"\nwhen_changed = [\"nothing/**\"]",
        ),
        INTEGRITY.replace("id = \"test-integrity\"", "id = \"integrity-renamed\""),
        INTEGRITY.replace(
            "check = \"test-integrity\"",
            "program = \"true\"\nparser = \"exit-code\"\nmeasure = \"QM-01\"\ntimeout_s = 5",
        ),
    ];
    for branch in &weakened {
        let mut case = Case::new(&[FMT, INTEGRITY]);
        case.branch = gates(&[FMT, branch]);
        let planned = case.plan().unwrap();
        let integrity: Vec<&PlannedStep> = planned
            .iter()
            .filter(|entry| entry.step.id == "test-integrity")
            .collect();
        assert_eq!(integrity.len(), 1, "{branch}");
        assert_eq!(integrity[0].verdict, Verdict::Run, "{branch}");
        assert!(integrity[0].gate_diff, "{branch}");
        assert_eq!(
            integrity[0].step,
            gates(&[INTEGRITY]).fast[0],
            "the default form runs for {branch}"
        );
    }
}

/// A branch may still add a core check the default copy lacks; it runs in its branch form.
#[test]
fn a_core_check_the_branch_added_runs_in_its_branch_form() {
    let mut case = Case::new(&[FMT]);
    case.branch = gates(&[FMT, INTEGRITY]);
    let planned = case.plan().unwrap();
    let integrity = planned
        .iter()
        .find(|entry| entry.step.id == "test-integrity")
        .unwrap();
    assert_eq!(integrity.verdict, Verdict::Run);
    assert!(!integrity.gate_diff);
}

/// The task's planted case: a branch that sets `report_only` on `protected-diff` still runs
/// it as a gate, in its default form.
#[test]
fn protected_diff_made_report_only_still_gates() {
    let core =
        "[[full]]\nid = \"protected-diff\"\ncheck = \"protected-diff\"\ndefer_to_ci = true\n";
    let weak = core.replace(
        "defer_to_ci = true",
        "defer_to_ci = true\nreport_only = true",
    );
    let mut case = Case::new(&[core]);
    case.tier = Tier::Full;
    case.place = Place::CiPullRequest;
    case.branch = gates(&[&weak]);
    let planned = case.plan().unwrap();
    let step = planned
        .iter()
        .find(|entry| entry.step.id == "protected-diff")
        .unwrap();
    assert!(!step.step.report_only);
    assert!(step.gate_diff);
    assert_eq!(step.verdict, Verdict::Run);
}
