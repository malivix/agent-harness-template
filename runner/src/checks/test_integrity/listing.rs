//! The CI part of `test-integrity`: the `cargo nextest list` compare between the head and a
//! scratch worktree of the merge base.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::matching::Move;
use super::{FIX, QM};
use crate::checks::phases::Phase;
use crate::config::tools;
use crate::exit::HarnessError;
use crate::git;
use crate::real_path;
use crate::record::Finding;
use crate::verify::run_step::{Deadline, Listing, list_output};

mod moves;

/// One test a listing says runs.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Listed {
    binary: String,
    name: String,
    package: String,
}

impl Listed {
    fn identity(&self) -> (&str, &str) {
        (&self.package, &self.name)
    }
}

/// The tests that run in a `cargo nextest list --message-format json` listing. A test runs
/// when its `filter-match` status is `matches`.
fn running(listing: &str) -> Result<BTreeSet<Listed>, HarnessError> {
    let invalid = |what: &str| HarnessError::Environment {
        what: format!("cargo nextest list printed JSON that {what}"),
        install: "run cargo nextest list --locked --workspace --message-format json".to_owned(),
    };
    let value: serde_json::Value = serde_json::from_str(listing)
        .map_err(|error| invalid(&format!("does not parse: {error}")))?;
    let suites = value
        .get("rust-suites")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| invalid("has no rust-suites object"))?;
    let mut found = BTreeSet::new();
    for (binary, suite) in suites {
        let Some(cases) = suite
            .get("testcases")
            .and_then(serde_json::Value::as_object)
        else {
            return Err(invalid(&format!("has no testcases for {binary}")));
        };
        let package = suite
            .get("package-name")
            .and_then(serde_json::Value::as_str)
            .unwrap_or(binary);
        for (name, case) in cases {
            let status = case
                .pointer("/filter-match/status")
                .and_then(serde_json::Value::as_str);
            if status == Some("matches") {
                found.insert(Listed {
                    binary: binary.clone(),
                    name: name.clone(),
                    package: package.to_owned(),
                });
            }
        }
    }
    Ok(found)
}

/// The full names of the tests that run in a `cargo nextest list --message-format json`
/// listing, sorted and without repeats.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when the listing is not the JSON nextest prints.
pub fn running_names(listing: &str) -> Result<Vec<String>, HarnessError> {
    let names: BTreeSet<String> = running(listing)?
        .into_iter()
        .map(|listed| listed.name)
        .collect();
    Ok(names.into_iter().collect())
}

/// The findings of a test that runs in the merge-base listing and not in the head listing.
/// `None` for the merge base means it has no workspace, so no test ran there.
///
/// Each finding points at the manifest of its package in `manifests`, by package name, so
/// the code owners of that path can approve it. A package not in `manifests` gives no path.
///
/// A missing test is excused in two cases only. The same package still lists a test of that
/// name in another binary. Or the syntax compare confirmed a move by body hash, in `moves`,
/// and the listings have one unambiguous removal and addition in the expected packages.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when a listing is not the JSON nextest prints.
pub fn no_longer_listed(
    base: Option<&str>,
    head: &str,
    moves: &[Move],
    manifests: &BTreeMap<String, PathBuf>,
) -> Result<Vec<Finding>, HarnessError> {
    let head = running(head)?;
    let Some(base) = base else {
        return Ok(Vec::new());
    };
    let base = running(base)?;
    let running: BTreeSet<_> = head.iter().map(Listed::identity).collect();
    let confirmed = moves::confirmed(&base, &running, moves);
    let mut findings = Vec::new();
    for test in base.difference(&head) {
        if running.contains(&test.identity()) || confirmed.contains(&test.identity()) {
            continue;
        }
        findings.push(Finding {
            qm: QM.to_owned(),
            path: manifests.get(&test.package).cloned(),
            line: None,
            value: None,
            limit: None,
            message: format!(
                "test `{} {}` runs at the merge base and is no longer listed to run at the head",
                test.binary, test.name
            ),
            fix: FIX.to_owned(),
        });
    }
    Ok(findings)
}

/// The variable of the review token, which a nextest call never sees.
const TOKEN: &str = "GH_TOKEN";

/// The `cargo nextest` command of every nextest call, for the checkout `root`.
///
/// The program is the pinned `.harness/tools/bin/cargo-nextest` of the main checkout of
/// `root`, where `tools install` puts it, by its exact path, with `nextest` as its first
/// argument, as cargo starts a subcommand. `CARGO` is the first `cargo` on the xtask `PATH`
/// outside the `.harness/` of `root` and of the main checkout, so a `cargo` planted there
/// never runs. That is the
/// rustup proxy, which reads the `rust-toolchain.toml` of the folder it runs in. So a listing
/// in a merge-base worktree and a run in the checkout each use their own toolchain.
/// `GH_TOKEN` is removed.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot find the main checkout, or no
/// `cargo` is on the `PATH` outside `.harness/`.
pub fn nextest(root: &Path) -> Result<Command, HarnessError> {
    nextest_on(root, &std::env::var_os("PATH").unwrap_or_default())
}

/// [`nextest`] with the `PATH` given, so a test can plant a `cargo`.
pub(super) fn nextest_on(root: &Path, path: &OsStr) -> Result<Command, HarnessError> {
    let tools_root = git::main_checkout_of(root)?;
    let harness =
        [root, tools_root.as_path()].map(|dir| real_path::canonical(&dir.join(".harness")));
    let file = format!("cargo{}", std::env::consts::EXE_SUFFIX);
    let cargo = std::env::split_paths(path)
        .filter(|folder| {
            let folder = real_path::canonical(folder);
            !harness.iter().any(|planted| folder.starts_with(planted))
        })
        .map(|folder| folder.join(&file))
        .find(|candidate| candidate.is_file())
        .ok_or_else(|| HarnessError::Environment {
            what: "no cargo on PATH outside .harness/".to_owned(),
            install: "install rustup, so its cargo is on PATH".to_owned(),
        })?;
    let mut command = Command::new(tools::binary_path(&tools_root, "cargo-nextest"));
    command.arg("nextest").env("CARGO", cargo).env_remove(TOKEN);
    Ok(command)
}

/// Runs `cargo nextest list --locked --workspace --message-format json` in `dir`.
/// Use the pinned tools of the main checkout of `root`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when cargo-nextest cannot run or fails.
pub fn nextest_list(root: &Path, dir: &Path) -> Result<String, HarnessError> {
    list_with_deadline(root, dir, None)
}

pub(super) fn list_with_deadline(
    root: &Path,
    dir: &Path,
    deadline: Option<Deadline>,
) -> Result<String, HarnessError> {
    run_list(nextest(root)?, dir, deadline)
}

fn run_list(
    mut command: Command,
    dir: &Path,
    deadline: Option<Deadline>,
) -> Result<String, HarnessError> {
    // Match test-all and accept even when Cargo selects only a root package or default members.
    let args = [
        "list",
        "--locked",
        "--workspace",
        "--message-format",
        "json",
    ];
    let output = match list_output(command.args(args).current_dir(dir), deadline)? {
        Listing::Output(output) => output,
        Listing::StartError(error) => {
            return Err(HarnessError::Environment {
                what: format!("cargo nextest did not run: {error}"),
                install: "run cargo xtask tools install to install cargo-nextest".to_owned(),
            });
        }
    };
    if output.status != Some(0) {
        return Err(HarnessError::Environment {
            what: format!(
                "cargo nextest {} failed in {}: {}",
                args.join(" "),
                dir.display(),
                String::from_utf8_lossy(&output.stderr).trim()
            ),
            install: "fix the build at that commit, or run the command there to see the fault"
                .to_owned(),
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Clears `dir` for a new scratch worktree. A folder there that is not a worktree, such as
/// one a killed run left, is deleted.
pub(super) fn prepare_scratch(root: &Path, dir: &Path) -> Result<(), HarnessError> {
    if git::worktree_remove(root, dir).is_ok() {
        return Ok(());
    }
    std::fs::remove_dir_all(dir).map_err(|error| HarnessError::Environment {
        what: format!("cannot remove {}: {error}", dir.display()),
        install: "delete the folder by hand, then run the check again".to_owned(),
    })?;
    git::worktree_remove(root, dir)
}

/// A shared Cargo folder can leave the base binary fresh for the next head run.
/// Override both environment and project settings inside the disposable worktree.
fn base_command(root: &Path, dir: &Path) -> Result<Command, HarnessError> {
    let mut command = nextest(root)?;
    let build = dir.join(".harness-cargo");
    std::fs::create_dir(&build).map_err(|error| HarnessError::Environment {
        what: format!(
            "base-test-build: cannot create `.harness-cargo` in the merge base ({error})\n\
             help: check for a tracked path or a write restriction"
        ),
        install: "use a writable worktree with `.harness-cargo` free".to_owned(),
    })?;
    command
        .env("CARGO_TARGET_DIR", &build)
        .env("CARGO_BUILD_TARGET_DIR", &build)
        .env("CARGO_BUILD_BUILD_DIR", &build);
    Ok(command)
}

/// The nextest listing of the merge base, from a scratch worktree under
/// `target/xtask-merge-base/`. The worktree is removed afterwards, also when the listing
/// fails. `None` when the merge base has no `Cargo.toml`.
///
/// # Errors
///
/// Returns the error of git, of removing a stale folder, or of `cargo nextest list`.
pub fn merge_base_listing(
    root: &Path,
    base: &str,
    check: &mut crate::checks::CheckRun,
) -> Result<Option<String>, HarnessError> {
    let dir = crate::config::project::scratch_of(root)
        .join("xtask-merge-base")
        .join(base);
    check.measure(Phase::BaseCheckout, |_| {
        prepare_scratch(root, &dir)?;
        git::worktree_add(root, &dir, base)
    })?;
    let listing = if dir.join("Cargo.toml").is_file() {
        check
            .measure(Phase::BaseList, |deadline| {
                run_list(base_command(root, &dir)?, &dir, deadline)
            })
            .map(Some)
    } else {
        Ok(None)
    };
    let removed = check.measure(Phase::BaseCleanup, |_| git::worktree_remove(root, &dir));
    let listing = listing?;
    removed?;
    Ok(listing)
}
