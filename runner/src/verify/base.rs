//! The merge-base run of a CI pull request (harness.md section 15.1, option B).
//!
//! [`plan`] picks what runs from the merge base. Only the core checks of [`CORE_STEPS`] do:
//! the branch build gates every other step. The caller reads the facts from git: the merge
//! base, `git cat-file -e <merge base>:<path>` for the two marker files, and the core steps
//! of the tier in the default-branch tip's `harness/gates.toml` ([`core_steps`]). That is the
//! copy the merge-base run plans from, so it knows each step it gets.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::exit::HarnessError;
use crate::git;
use crate::verify::plan::{Place, Tier};
use crate::verify::run_step::{Deadline, Listing, OutputMode, bounded_output};

mod base_facts;
pub use base_facts::{BaseFacts, Engine};

mod base_plan;
pub use base_plan::BasePlan;

/// The reason when the run has no merge base. The branch run then fails closed on its own.
pub const NO_MERGE_BASE: &str = "no merge base: branch build";

/// The reason when the merge base's project installs the runner (`[harness] crate_dir = ""`).
/// The pinned binary is the engine; the branch pass runs every core step of the default copy
/// in its default form ([`crate::verify::plan::CORE_CHECKS`], ruling R-28).
pub const INSTALLED_ENGINE: &str =
    "installed runner: core steps run from the default-branch gates file in the branch pass";

/// The reason when the merge base holds no `xtask`: the first scaffold.
pub const FIRST_SCAFFOLD: &str = "first scaffold: branch build";

/// The reason when the merge-base `xtask` predates the merge-base run.
pub const NO_BASE_RUN: &str = "base build has no merge-base run: branch build";

/// The reason when the tier of the default branch's gates file holds no core step, or no
/// `--step` names one. The merge base is then not built.
pub const NO_CORE_STEP: &str = "no core step of the merge base runs in this tier: branch build";

/// The step IDs that run from the merge-base build: the core checks of harness.md section
/// 15.1. The branch build runs them only as report rows.
pub const CORE_STEPS: &[&str] = &["commits", "test-integrity", "protected-diff"];

/// Keep compilation paths stable across runs. Only the name repeats.
/// Git can still own a missing path after an interrupted checkout.
pub(crate) fn reserve_build(
    root: &Path,
    path: &Path,
    deadline: Option<Deadline>,
    failed: fn(std::io::Error) -> HarnessError,
) -> Result<PathBuf, HarnessError> {
    match git::reserve_directory(path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            return git::reserve_checkout(path).map_err(failed);
        }
        Err(error) => return Err(failed(error)),
    }
    let registered = registered_path(root, path, deadline);
    if matches!(registered, Ok(false)) {
        return Ok(path.to_owned());
    }
    // Drop only the empty reservation, never a Git registration or its contents.
    std::fs::remove_dir(path).map_err(failed)?;
    registered?;
    git::reserve_checkout(path).map_err(failed)
}

/// A timed inventory keeps its own deadline. Otherwise apply the existing
/// base setup limit to Git alone. Keep both raw streams out of the report.
fn registered_path(
    root: &Path,
    path: &Path,
    deadline: Option<Deadline>,
) -> Result<bool, HarnessError> {
    let limit = deadline.unwrap_or_else(|| Deadline {
        start: std::time::Instant::now(),
        limit: std::time::Duration::from_secs(u64::from(crate::config::gates::FAST_DEADLINE_S)),
        place: Place::Ci,
    });
    let failed = |reason: String| HarnessError::Environment {
        what: format!("base-checkout: git worktree list failed: {reason}"),
        install: "check the worktree registrations before retrying".to_owned(),
    };
    let mut query = git::worktree::list_command(root);
    let output = match bounded_output(&mut query, limit, OutputMode::Capture)
        .map_err(|error| failed(error.to_string()))?
    {
        Listing::StartError(error) => return Err(git::start_error(&error)),
        Listing::Output(output) if output.status == Some(0) => output.stdout,
        Listing::Output(_) => return Err(failed("unsuccessful exit".to_owned())),
    };
    let reserved = path
        .canonicalize()
        .map_err(|error| failed(error.to_string()))?;
    for field in output.split(|byte| *byte == 0) {
        if let Some(name) = field.strip_prefix(b"worktree ") {
            let name = String::from_utf8_lossy(name);
            let dir = Path::new(name.as_ref());
            if dir == path || dir.canonicalize().is_ok_and(|actual| actual == reserved) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Keep both Cargo output paths in a new folder owned by the disposable worktree.
/// A global `build.build-dir` can otherwise share intermediates even with `--target-dir`.
pub(crate) fn isolate_cargo(
    command: &mut Command,
    dir: &Path,
    code: &'static str,
) -> Result<PathBuf, HarnessError> {
    let build = dir.join(".harness-cargo");
    std::fs::create_dir(&build).map_err(|error| HarnessError::Environment {
        what: format!(
            "{code}: cannot create `.harness-cargo` in the merge base ({error})\n\
             help: check for a tracked path or a write restriction"
        ),
        install: "use a writable worktree with `.harness-cargo` free".to_owned(),
    })?;
    command
        .env("CARGO_TARGET_DIR", &build)
        .env("CARGO_BUILD_TARGET_DIR", &build)
        .env("CARGO_BUILD_BUILD_DIR", &build);
    Ok(build)
}

/// What runs with `facts`.
///
/// With no merge base, no `xtask` at it, an `xtask` there that does not know `--from-base`, or
/// no core step to run, the branch build alone gates. Otherwise the merge-base build runs the
/// core steps first, and the branch build then gates every other step.
#[must_use]
pub fn plan(facts: &BaseFacts) -> BasePlan {
    let Some(sha) = &facts.merge_base else {
        return BasePlan::BranchOnly {
            reason: NO_MERGE_BASE,
        };
    };
    if facts.engine == Engine::Installed {
        return BasePlan::BranchOnly {
            reason: INSTALLED_ENGINE,
        };
    }
    if !facts.base_has_xtask {
        return BasePlan::BranchOnly {
            reason: FIRST_SCAFFOLD,
        };
    }
    if !facts.base_has_base_run {
        return BasePlan::BranchOnly {
            reason: NO_BASE_RUN,
        };
    }
    if facts.core_steps.is_empty() {
        return BasePlan::BranchOnly {
            reason: NO_CORE_STEP,
        };
    }
    BasePlan::BaseCore {
        sha: sha.clone(),
        steps: facts.core_steps.clone(),
    }
}

/// The IDs of [`CORE_STEPS`] that the `tier` of the default branch's gates file `text` holds,
/// in file order. With a `filter` of `--step` IDs, only the IDs it names stay.
///
/// The text is read as plain TOML, not with this build's gates parser: the default branch's
/// file may name a check the branch deleted. A file that is missing or not TOML holds no core step.
#[must_use]
pub fn core_steps(text: Option<&str>, tier: Tier, filter: &[String]) -> Vec<String> {
    let Some(table) = text.and_then(|text| text.parse::<toml::Table>().ok()) else {
        return Vec::new();
    };
    let Some(steps) = table.get(tier.name()).and_then(toml::Value::as_array) else {
        return Vec::new();
    };
    steps
        .iter()
        .filter_map(|step| step.get("id").and_then(toml::Value::as_str))
        .filter(|id| CORE_STEPS.contains(id))
        .filter(|id| filter.is_empty() || filter.iter().any(|wanted| wanted == id))
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

    fn facts(core: &[&str]) -> BaseFacts {
        BaseFacts {
            merge_base: Some(SHA.to_owned()),
            engine: Engine::Crate,
            base_has_xtask: true,
            base_has_base_run: true,
            core_steps: core.iter().map(|id| (*id).to_owned()).collect(),
        }
    }

    /// The plan in which the merge base at [`SHA`] runs `steps`.
    fn base_core(steps: &[&str]) -> BasePlan {
        BasePlan::BaseCore {
            sha: SHA.to_owned(),
            steps: steps.iter().map(|id| (*id).to_owned()).collect(),
        }
    }

    #[test]
    fn no_harness_at_base_runs_branch_build() {
        let mut input = facts(&["commits"]);
        input.base_has_xtask = false;
        input.base_has_base_run = false;
        assert_eq!(
            plan(&input),
            BasePlan::BranchOnly {
                reason: "first scaffold: branch build"
            }
        );
    }

    /// A project that installs the runner has no harness crate at the merge base. The pinned
    /// binary is trusted and runs the core steps from the default copy (ruling R-28), so no
    /// build of the project's own `Cargo.toml` is tried, even when its marker paths exist.
    #[test]
    fn an_installed_engine_runs_the_core_steps_in_the_branch_pass() {
        let mut input = facts(&["commits"]);
        input.engine = Engine::Installed;
        assert_eq!(
            plan(&input),
            BasePlan::BranchOnly {
                reason: INSTALLED_ENGINE
            }
        );
        assert!(
            INSTALLED_ENGINE.contains("installed runner"),
            "{INSTALLED_ENGINE}"
        );
    }

    #[test]
    fn base_without_base_run_runs_branch_build() {
        let mut input = facts(&["commits"]);
        input.base_has_base_run = false;
        assert_eq!(
            plan(&input),
            BasePlan::BranchOnly {
                reason: "base build has no merge-base run: branch build"
            }
        );
    }

    #[test]
    fn core_steps_run_from_the_base() {
        assert_eq!(plan(&facts(&["commits"])), base_core(&["commits"]));
        assert_eq!(
            plan(&facts(&["test-integrity", "protected-diff"])),
            base_core(&["test-integrity", "protected-diff"])
        );
    }

    #[test]
    fn no_core_step_runs_branch_build() {
        assert_eq!(
            plan(&facts(&[])),
            BasePlan::BranchOnly {
                reason: "no core step of the merge base runs in this tier: branch build"
            }
        );
    }

    #[test]
    fn missing_merge_base_runs_branch_build() {
        let mut input = facts(&[]);
        input.merge_base = None;
        input.base_has_xtask = false;
        assert_eq!(
            plan(&input),
            BasePlan::BranchOnly {
                reason: "no merge base: branch build"
            }
        );
    }

    const GATES: &str = "version = 1\n[repo]\ndefault_branch = \"main\"\n\n\
                         [[fast]]\nid = \"fmt\"\nprogram = \"cargo\"\ntimeout_s = 30\n\n\
                         [[fast]]\nid = \"commits\"\ncheck = \"commits\"\n\n\
                         [[full]]\nid = \"protected-diff\"\ncheck = \"protected-diff\"\n\n\
                         [[full]]\nid = \"gone\"\ncheck = \"a-check-this-build-lacks\"\n\n\
                         [[full]]\nid = \"test-integrity\"\ncheck = \"test-integrity\"\n";

    #[test]
    fn core_steps_read_the_tier_of_the_base_file() {
        assert_eq!(core_steps(Some(GATES), Tier::Fast, &[]), ["commits"]);
        assert_eq!(
            core_steps(Some(GATES), Tier::Full, &[]),
            ["protected-diff", "test-integrity"]
        );
        assert_eq!(core_steps(Some(GATES), Tier::Scheduled, &[]), [""; 0]);
    }

    #[test]
    fn core_steps_keep_the_step_filter() {
        let filter = ["test-integrity".to_owned(), "fmt".to_owned()];
        assert_eq!(
            core_steps(Some(GATES), Tier::Full, &filter),
            ["test-integrity"]
        );
        assert_eq!(core_steps(Some(GATES), Tier::Fast, &filter), [""; 0]);
    }

    /// Protect the judges (design D-7 item 5): a branch that drops or rewrites a core check in
    /// its own `harness/gates.toml`, or edits the runner code of that check, is still judged by
    /// the merge-base copy. The plan reads the base file's text, and both edits are core paths
    /// that `protected-diff` reports and `harness improve` proposals mark T3.
    #[test]
    fn a_branch_that_changes_a_core_check_is_judged_by_the_merge_base_copy() {
        let branch = GATES.replace("[[fast]]\nid = \"commits\"\ncheck = \"commits\"\n\n", "");
        assert_eq!(core_steps(Some(&branch), Tier::Fast, &[]), [""; 0]);
        let base_steps = core_steps(Some(GATES), Tier::Fast, &[]);
        assert_eq!(plan(&facts(&["commits"])), base_core(&["commits"]));
        assert_eq!(base_steps, ["commits"]);
        let core = crate::checks::protected_diff::core_globs("runner", &[]);
        for path in [
            "harness/gates.toml",
            "harness/policy.toml",
            "runner/src/checks/commits.rs",
            "runner/src/verify/base.rs",
        ] {
            assert!(
                core.iter()
                    .any(|glob| crate::walk::glob_matches(glob, path)),
                "{path} is no core path"
            );
        }
    }

    #[test]
    fn core_steps_of_a_missing_or_broken_file_are_none() {
        assert_eq!(core_steps(None, Tier::Fast, &[]), [""; 0]);
        assert_eq!(core_steps(Some("[[fast]"), Tier::Fast, &[]), [""; 0]);
    }
}
