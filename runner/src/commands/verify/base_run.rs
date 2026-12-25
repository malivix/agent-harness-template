//! The merge-base run of `verify --ci` on a pull request event (harness.md,
//! option B).
//!
//! The run reads the [`BaseFacts`] and asks [`base::plan`] what runs from the merge base. The
//! core steps of the tier come from the default-branch tip's `harness/gates.toml`, read with
//! `git show`: the copy the merge-base run plans from. When one runs, the run adds a detached worktree outside the checkout (see
//! [`reserve_checkout`]), builds `xtask` there with `cargo build --locked`
//! (see [`build_profile`]), and runs that `xtask` in the branch tree with `verify <tier> --ci --from-base`
//! and one `--step` per core step. A release build whose sources equal those of the merge base
//! runs these steps itself (ruling R-376).
//!
//! The branch build then runs the branch's own `harness/gates.toml` as the gate, with those
//! core steps as report rows. That pass goes after the merge-base run, so no
//! `harness/gates.toml` program of the branch runs before the merge-base build. The run exits
//! with the worse code of the two. The branch pass keeps the merge-base run's records in
//! `target/quality/` and writes its own core-step records to `target/quality-report/`.
//!
//! The worktree sits outside the checkout because cargo merges each `.cargo/config.toml` up
//! the parent folders. Inside the checkout, the branch's own cargo config would change the
//! build of the gate. The build also drops each variable that picks a toolchain or changes
//! rustc, so the branch's variables do not pick the merge base's toolchain.
//!
//! This is no isolation from the branch. The branch's own xtask binary runs this module, and
//! branch code builds it first: `build.rs`, the branch cargo config and `tools install`. That
//! code can skip the merge-base run or write `$CARGO_HOME/config.toml`, which the merge-base
//! build still reads. Such a change touches a core path, which `protected-diff` reports as
//! `QM-108.core`; the independent review is the stop.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use super::{Options, PrInputs, Row, RowKind, event, render};
use crate::commands::Report;
use crate::config::gates::{FAST_DEADLINE_S, GatesFile};
use crate::config::project::{HarnessCrate, Project};
use crate::exit::{ExitCode, HarnessError};
use crate::git;
use crate::verify::base::{self, BaseFacts, BasePlan};
use crate::verify::plan::{CrateScope, Place};
use crate::verify::run_step::{Deadline, Listing, OutputMode, System, bounded_output};

/// The marker files of the merge base, under `[harness] crate_dir` of its
/// `harness/project.toml` (`xtask` by default).
const CRATE_MANIFEST: &str = "Cargo.toml";
const BASE_RUN_FILE: &str = "src/verify/base.rs";

/// The `[harness]` table of the merge base's `harness/project.toml`, else the defaults.
fn harness_crate(root: &Path, sha: &str) -> Result<HarnessCrate, HarnessError> {
    let head = Project::load(root)?;
    Ok(Project::load_trusted(root, Some(sha), &head)?.harness)
}

/// `name` under the crate folder `dir`.
fn in_crate(dir: &str, name: &str) -> String {
    let dir = dir.trim_end_matches('/');
    if dir.is_empty() {
        name.to_owned()
    } else {
        format!("{dir}/{name}")
    }
}
/// The gates file, whose default-branch copy names the core steps of each tier.
const GATES_FILE: &str = "harness/gates.toml";

/// The line before the rows of the branch pass.
const BRANCH_HEADER: &str = "branch run: the branch's own steps gate; core steps report";

/// Runs `verify` for a CI pull request event, as the module docs say.
///
/// # Errors
///
/// Returns the errors of the branch run, of git, and [`HarnessError::Environment`] when the
/// merge-base build or run cannot start or the build fails.
pub(super) fn run(
    root: &Path,
    options: &Options,
    pr: &PrInputs,
    vars: &[(OsString, OsString)],
    started: Instant,
) -> Result<Report, HarnessError> {
    let facts = facts(root, options, pr)?;
    match base::plan(&facts) {
        BasePlan::BranchOnly { reason } => {
            let mut report = super::run_in(root, options, vars, started)?;
            super::prepend_notes(&mut report, vec![reason.to_owned()]);
            Ok(report)
        }
        BasePlan::BaseCore { sha, steps } => {
            let core = Options {
                filter: steps.clone(),
                skip: Vec::new(),
                shard: None,
                ..options.clone()
            };
            let gate = gate_from_base(root, &core, vars, &sha)?;
            let branch = Options {
                core_reports: steps,
                base_result: Some(gate.code),
                ..options.clone()
            };
            // A fresh clock: the release build above must not use up the pass's deadline.
            let branch = super::run_in(root, &branch, vars, Instant::now());
            Ok(with_branch_pass(gate, branch, options.rows))
        }
    }
}

/// The merge-base run's report, then the branch pass with its reporting mode. The code is the
/// worse of the two ([`worse`]). A pass that stops with an error prints the error.
fn with_branch_pass(
    gate: Report,
    branch: Result<Report, HarnessError>,
    rows: super::Rows,
) -> Report {
    let branch = branch.unwrap_or_else(|error| Report {
        lines: error.to_string().lines().map(str::to_owned).collect(),
        code: error.exit_code(),
    });
    let code = worse(gate.code, branch.code);
    let mut lines = gate.lines;
    let mut details = branch.lines;
    let room = super::render::RUN_MAX - 1;
    if code != ExitCode::Success && lines.len() + details.len() > room {
        // Reserve the branch header. Either pass can use the other's spare lines.
        let base_room = lines
            .len()
            .min((room / 2).max(room.saturating_sub(details.len())));
        lines = fit_pass(lines, base_room);
        details = fit_pass(details, room - base_room);
    }
    let header = match rows {
        super::Rows::Gate => BRANCH_HEADER,
        super::Rows::ReportOnly => "branch run: all steps report",
    };
    lines.push(header.to_owned());
    lines.extend(details);
    Report { lines, code }
}

/// Keep complete failure rows when possible. If the first row alone is too
/// long, keep its header, fix and log. Reserve one line each for the cut
/// count and the original verdict. Only the displayed copy changes.
fn fit_pass(mut lines: Vec<String>, room: usize) -> Vec<String> {
    if lines.len() <= room {
        return lines;
    }
    let summary = lines.pop();
    let original = lines.len();
    let space = room.saturating_sub(2);
    match last_complete_row(&lines, summary.as_deref(), space) {
        Some(last) if last < space => lines.truncate(last + 1),
        Some(first) => {
            lines.truncate(first + 1);
            let log = lines.pop();
            lines.truncate(space.saturating_sub(1));
            lines.extend(log);
        }
        None => lines.truncate(space),
    }
    let hidden = original - lines.len();
    lines.push(format!("... {hidden} lines cut from this pass"));
    lines.extend(summary);
    lines
}

/// A previous runner can print unmarked tool text. Match its log to the
/// active step and run folder. If no row fits, return the first log.
fn last_complete_row(lines: &[String], summary: Option<&str>, space: usize) -> Option<usize> {
    let folder = summary
        .and_then(|line| line.split_once(" skipped. Logs: "))
        .map(|(_, path)| path);
    let mut expected = None;
    let mut last = None;
    for (index, line) in lines.iter().enumerate() {
        if expected.is_none() {
            // A lost input produces a single UNKNOWN line without a log.
            // After a row's details start, tool text cannot change its ID.
            if let Some(id) = failure_id(line)
                && lines
                    .get(index + 1)
                    .is_none_or(|next| failure_id(next).is_none())
            {
                expected = Some(format!("{id}.log"));
            }
            continue;
        }
        let Some(path) = line.strip_prefix("log: ").map(Path::new) else {
            continue;
        };
        if !matches_log(path, expected.as_deref(), folder) {
            continue;
        }
        if index >= space {
            return last.or(Some(index));
        }
        last = Some(index);
        expected = None;
    }
    last
}

fn failure_id(line: &str) -> Option<&str> {
    let row = line
        .strip_prefix("FAIL      ")
        .or_else(|| line.strip_prefix("UNKNOWN   "))?;
    row.split_once(": ").map(|(id, _)| id)
}

fn matches_log(path: &Path, expected: Option<&str>, folder: Option<&str>) -> bool {
    if path.file_name().and_then(|name| name.to_str()) != expected || expected.is_none() {
        return false;
    }
    let Some(folder) = folder else { return true };
    path.parent().and_then(Path::to_str).is_some_and(|parent| {
        folder
            .strip_prefix(parent)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with("; "))
    })
}

/// The worse of two exit codes: any failure beats success, and between two failures the
/// higher code wins, so an environment or config error is not hidden by a failed step.
fn worse(first: ExitCode, second: ExitCode) -> ExitCode {
    if (second as u8) > (first as u8) {
        second
    } else {
        first
    }
}

/// Keep a failed base visible in the final summary and the saved gate.
/// The console already has the base findings. Only the record needs an extra row.
pub(super) fn record(
    rows: &[Row],
    dir: &Path,
    summary: Option<&mut String>,
    code: ExitCode,
    base: Option<ExitCode>,
) -> (Vec<String>, ExitCode) {
    let Some(failure) = base.filter(|result| *result != ExitCode::Success) else {
        return (render::record_lines(rows, dir), code);
    };
    let reason = format!("merge-base run exited with code {}", failure as u8);
    if let Some(last) = summary {
        *last = format!("{reason}. Branch checks finished with {last}");
    }
    let mut combined = rows.to_vec();
    combined.push(Row {
        id: "merge-base".to_owned(),
        kind: RowKind::Fail,
        report_findings: None,
        did_not_finish: false,
        lines: vec![
            reason,
            "fix: inspect the merge-base run in the CI log".to_owned(),
        ],
    });
    (render::record_lines(&combined, dir), worse(code, failure))
}

/// Check branch configuration before building. Use the same comparison and target as the passes.
fn facts(root: &Path, options: &Options, pr: &PrInputs) -> Result<BaseFacts, HarnessError> {
    GatesFile::load(root)?;
    let Some(merge_base) = pr.effective_base() else {
        return Ok(BaseFacts::default());
    };
    // The core steps come from the default-branch tip, the copy the merge-base run plans
    // from (`read_inputs` with `--from-base`), so each one passed is a step it knows.
    let text = match &pr.target {
        Some(tip) => git::show(root, tip.as_str(), GATES_FILE)?,
        None => None,
    };
    let harness = harness_crate(root, &merge_base)?;
    if harness.crate_dir.trim_matches('/').is_empty() {
        return Ok(BaseFacts {
            engine: base::Engine::Installed,
            core_steps: without(
                base::core_steps(text.as_deref(), options.tier, &options.filter),
                &options.skip,
            ),
            merge_base: Some(merge_base),
            ..BaseFacts::default()
        });
    }
    let manifest = in_crate(&harness.crate_dir, CRATE_MANIFEST);
    let base_run = in_crate(&harness.crate_dir, BASE_RUN_FILE);
    Ok(BaseFacts {
        engine: base::Engine::Crate,
        base_has_xtask: git::has_path(root, &merge_base, &manifest)?,
        base_has_base_run: git::has_path(root, &merge_base, &base_run)?,
        core_steps: without(
            base::core_steps(text.as_deref(), options.tier, &options.filter),
            &options.skip,
        ),
        merge_base: Some(merge_base),
    })
}

/// `steps` without the `--skip` IDs: another CI job runs those core steps.
fn without(mut steps: Vec<String>, skip: &[String]) -> Vec<String> {
    steps.retain(|id| !skip.contains(id));
    steps
}

/// The files that decide what a build of the crate makes, besides its own folder.
const BUILD_FILES: [&str; 5] = [
    ".cargo",
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
    "rust-toolchain",
];

/// True when a program built at the commit `own` is what the merge base `sha` would build: both
/// commits hold the same crate folder and the same [`BUILD_FILES`]. A test build names no
/// commit, so it is never the same.
fn same_build(root: &Path, own: &str, sha: &str, crate_dir: &str) -> bool {
    let crate_dir = crate_dir.trim_matches('/');
    let object = |commit: &str, path: &str| git::object_at(root, commit, path);
    let same = |path: &str| match (object(own, path), object(sha, path)) {
        (Ok(own), Ok(base)) => own == base,
        _ => false,
    };
    matches!(object(own, crate_dir), Ok(Some(_)))
        && same(crate_dir)
        && BUILD_FILES.iter().all(|path| same(path))
}

/// Builds the merge base in [`reserve_checkout`] and runs its core steps. The worktree is removed
/// afterwards, whatever the result. When this program is that build already, it runs them itself.
fn gate_from_base(
    root: &Path,
    options: &Options,
    vars: &[(OsString, OsString)],
    sha: &str,
) -> Result<Report, HarnessError> {
    let harness = harness_crate(root, sha)?;
    if same_build(root, env!("HARNESS_BUILD_REVISION"), sha, harness.dir())
        && let Ok(own) = std::env::current_exe()
    {
        let line = format!("merge-base build: not needed, {sha} holds the same runner");
        return run_core(root, &own, options, vars, (sha, line));
    }
    let prefix = base_prefix(root, vars)?;
    let dir = reserve_checkout(root, &prefix)?;
    if let Err(error) = git::worktree_add(root, &dir, sha) {
        if let Err(cleanup) = discard_failed_checkout(root, &dir) {
            return Err(checkout_error(&format!(
                "{error} (cleanup failed: {cleanup})"
            )));
        }
        return Err(error);
    }
    let result = build_then_run(root, &dir, options, vars, sha);
    git::remove_checkout(root, &dir)?;
    result
}

/// A stopped Git can leave a registered worktree. Let Git verify the
/// worktree before removal. Otherwise remove only an empty reservation.
fn discard_failed_checkout(root: &Path, dir: &Path) -> Result<(), HarnessError> {
    if dir.join(".git").is_file() {
        return git::remove_checkout(root, dir);
    }
    match std::fs::remove_dir(dir) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(checkout_error(&format!(
            "cannot remove reservation: {error}"
        ))),
    }
}

fn checkout_error(reason: &str) -> HarnessError {
    HarnessError::Environment {
        what: format!("base-checkout: {reason}\nhelp: check the worker's temporary folder"),
        install: "use a writable `RUNNER_TEMP` outside the checkout".to_owned(),
    }
}

/// Check the nearest existing parent before creating missing folders.
fn checked_parent(root: &Path, parent: &Path) -> Result<PathBuf, HarnessError> {
    let failed = |error: std::io::Error| {
        checkout_error(&format!("cannot resolve the temporary folder: {error}"))
    };
    let root = root.canonicalize().map_err(failed)?;
    let mut existing = parent;
    while !existing.try_exists().map_err(failed)? {
        if existing.file_name().is_none() {
            return Err(checkout_error("unresolved temporary folder"));
        }
        existing = existing
            .parent()
            .ok_or_else(|| checkout_error("missing parent"))?;
    }
    let resolved = existing.canonicalize().map_err(failed)?;
    if resolved.starts_with(&root) {
        return Err(checkout_error("temporary folder is inside the checkout"));
    }
    if existing == parent {
        return Ok(resolved);
    }
    std::fs::create_dir_all(parent).map_err(failed)?;
    let created = parent.canonicalize().map_err(failed)?;
    if created.starts_with(root) {
        return Err(checkout_error("temporary folder is inside the checkout"));
    }
    Ok(created)
}

/// Reserve a new directory before Git starts. A process ID or timestamp alone
/// cannot prove ownership on a shared volume.
fn reserve_checkout(root: &Path, prefix: &Path) -> Result<PathBuf, HarnessError> {
    let parent = prefix
        .parent()
        .ok_or_else(|| checkout_error("missing parent"))?;
    let failed = |error: std::io::Error| {
        checkout_error(&format!("cannot prepare the base checkout: {error}"))
    };
    let resolved = checked_parent(root, parent)?;
    let name = prefix
        .file_name()
        .ok_or_else(|| checkout_error("missing folder name"))?;
    base::reserve_build(root, &resolved.join(name), failed)
}

/// The prefix is `ci-base` under `RUNNER_TEMP` or `<checkout name>.ci-base`
/// beside the checkout. Never inherit Cargo settings from the branch.
fn base_prefix(root: &Path, vars: &[(OsString, OsString)]) -> Result<PathBuf, HarnessError> {
    let refuse = |what: String| HarnessError::Environment {
        what,
        install: "set RUNNER_TEMP to an absolute folder outside the checkout".to_owned(),
    };
    let dir = match event::var(vars, "RUNNER_TEMP").filter(|temp| !temp.is_empty()) {
        Some(temp) if Path::new(temp).is_absolute() => Path::new(temp).join("ci-base"),
        Some(temp) => return Err(refuse(format!("RUNNER_TEMP `{temp}` is not absolute"))),
        None => {
            let (Some(parent), Some(name)) = (root.parent(), root.file_name()) else {
                return Err(refuse(format!(
                    "the checkout {} has no parent folder for the merge-base worktree",
                    root.display()
                )));
            };
            let mut name = name.to_os_string();
            name.push(".ci-base");
            parent.join(name)
        }
    };
    if dir.starts_with(root) {
        return Err(refuse(format!(
            "the merge-base worktree {} sits inside the checkout, so the branch's cargo \
             config would apply to its build",
            dir.display()
        )));
    }
    Ok(dir)
}

/// The variables of the merge-base build: the run's, without each one that picks the
/// toolchain, names rustc or sets cargo config, and without `GH_TOKEN`, which no build needs. `CARGO_HOME` stays, for the registry cache,
/// so its `config.toml` still applies to the build.
fn build_vars(vars: &[(OsString, OsString)]) -> Vec<(OsString, OsString)> {
    build_vars_on(vars, System::current())
}

fn build_vars_on(vars: &[(OsString, OsString)], system: System) -> Vec<(OsString, OsString)> {
    vars.iter()
        .filter(|(key, _)| {
            let mut key = key.to_string_lossy();
            if system == System::Windows {
                key.to_mut().make_ascii_uppercase();
            }
            let cargo = key == "CARGO" || (key.starts_with("CARGO_") && key != "CARGO_HOME");
            let rustc = key.starts_with("RUSTC") || key.starts_with("RUSTDOC");
            let token = key == "GH_TOKEN";
            !(cargo || rustc || token || key == "RUSTFLAGS" || key == "RUSTUP_TOOLCHAIN")
        })
        .cloned()
        .collect()
}

/// Limit only the optional profile lookup. Cargo reads the full manifest for the build.
fn profile_manifest(path: &Path) -> std::io::Result<String> {
    use std::io::{Error, ErrorKind, Read};

    const PROFILE_BYTES: u64 = 1024 * 1024;
    let mut bytes = Vec::new();
    let count = std::fs::File::open(path)?
        .take(PROFILE_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if count as u64 > PROFILE_BYTES {
        return Err(ErrorKind::FileTooLarge.into());
    }
    String::from_utf8(bytes).map_err(|error| Error::new(ErrorKind::InvalidData, error))
}

/// A standalone runner workspace can opt into a disposable release profile.
/// Read only the merge base. A member manifest cannot set its parent's profiles.
fn build_profile(crate_dir: &Path) -> Result<&'static str, HarnessError> {
    let path = crate_dir.join(CRATE_MANIFEST);
    let text = match profile_manifest(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::FileTooLarge => return Ok("release"),
        Err(error) => {
            return Err(HarnessError::Config {
                path,
                line: None,
                message: format!(
                    "base-profile: cannot read `Cargo.toml` ({error})\nhelp: check the base manifest and read access"
                ),
            });
        }
    };
    let manifest: toml::Table = crate::config::parse_toml(&text, &path)?;
    let parent = manifest
        .get("profile")
        .and_then(|profiles| profiles.get("harness-ci"))
        .and_then(|profile| profile.get("inherits"))
        .and_then(toml::Value::as_str);
    Ok(
        if manifest.contains_key("workspace") && parent == Some("release") {
            "harness-ci"
        } else {
            "release"
        },
    )
}

fn build_then_run(
    root: &Path,
    dir: &Path,
    options: &Options,
    vars: &[(OsString, OsString)],
    sha: &str,
) -> Result<Report, HarnessError> {
    let harness = harness_crate(root, sha)?;
    let begun = Instant::now();
    // The crate folder, not the worktree root: the template repo keeps its runner workspace
    // and its `rust-toolchain.toml` in `runner/` with no root `Cargo.toml`. In the first project's
    // layout
    // cargo and rustup walk up from `xtask/` to the root workspace and toolchain file.
    let crate_dir = match harness.dir() {
        "" => dir.to_path_buf(),
        sub => dir.join(sub),
    };
    let profile = build_profile(&crate_dir)?;
    let mut build = Command::new("cargo");
    build
        .current_dir(&crate_dir)
        .env_clear()
        .envs(build_vars(vars))
        .args([
            "build",
            "--locked",
            "--color",
            "never",
            "--profile",
            profile,
            "-p",
            &harness.crate_name,
        ]);
    let target = base::isolate_cargo(&mut build, dir, "base-runner-build")?;
    build.arg("--target-dir").arg(&target);
    run_build(&mut build, sha)?;
    let line = format!(
        "merge-base build: {sha} built in {:.1} s ({profile})",
        begun.elapsed().as_secs_f64()
    );
    let binary = target.join(profile).join(format!(
        "{}{}",
        harness.binary_name(),
        std::env::consts::EXE_SUFFIX
    ));
    run_core(root, &binary, options, vars, (sha, line))
}

/// Runs the core steps with the merge base's runner `binary`, after the line on its build.
fn run_core(
    root: &Path,
    binary: &Path,
    options: &Options,
    vars: &[(OsString, OsString)],
    (sha, line): (&str, String),
) -> Result<Report, HarnessError> {
    let mut lines = vec![line];
    let mut gate = Command::new(binary);
    gate.current_dir(root)
        .env_clear()
        .envs(vars.iter().map(|(key, value)| (key, value)))
        .args(base_args(options));
    if let Some(pr) = &options.pr {
        pr.bind(root, &mut gate)?;
    }
    let ran = match crate::verify::run_step::capture_output(&mut gate, None) {
        Ok(Listing::Output(output)) => output,
        Ok(Listing::StartError(error)) | Err(error) => {
            return Err(HarnessError::Environment {
                what: format!("could not run the merge-base xtask: {error}"),
                install: "check the pinned toolchain and the CI job log".to_owned(),
            });
        }
    };
    lines.push(format!("merge-base run: {sha}"));
    let mut output = text_lines(&ran.stdout);
    let summary = output.pop();
    lines.extend(output);
    lines.extend(text_lines(&ran.stderr));
    lines.extend(summary);
    Ok(Report {
        lines,
        code: exit_code(ran.status),
    })
}

/// Give Cargo its own setup budget. Both verification passes keep their clocks.
fn run_build(build: &mut Command, sha: &str) -> Result<(), HarnessError> {
    let deadline = Deadline {
        start: Instant::now(),
        limit: Duration::from_secs(u64::from(FAST_DEADLINE_S)),
        place: Place::Ci,
    };
    let failed = |why: String, help: &str| HarnessError::Environment {
        what: format!(
            "merge-base-build: the merge-base build at `{sha}` failed: {why}\nhelp: {help}"
        ),
        install: "retry in a clean checkout".to_owned(),
    };
    match bounded_output(build, deadline, OutputMode::Capture) {
        Ok(Listing::Output(output)) if output.status == Some(0) => Ok(()),
        Ok(Listing::Output(output)) => Err(failed(
            cargo_diagnostic(&output.stderr),
            "check the compiler diagnostic against the merge base",
        )),
        Ok(Listing::StartError(error)) => Err(failed(
            format!("`cargo` did not start: {error}"),
            "install the pinned toolchain from `rust-toolchain.toml`",
        )),
        Err(error) => Err(failed(
            format!("{error} (setup limit {FAST_DEADLINE_S} s)"),
            "check Cargo output, build locks and worker load",
        )),
    }
}

/// The arguments of the merge-base run: the same tier, filter and crate scope, with
/// `--ci --from-base`.
fn base_args(options: &Options) -> Vec<String> {
    let mut args = vec![
        "verify".to_owned(),
        options.tier.name().to_owned(),
        "--ci".to_owned(),
        "--from-base".to_owned(),
    ];
    if options.rows == super::Rows::ReportOnly {
        args.push("--report-only".to_owned());
    }
    if options.staged {
        args.push("--staged".to_owned());
    }
    for id in &options.filter {
        args.push("--step".to_owned());
        args.push(id.clone());
    }
    // The merge-base binary can predate --all-units. Its core checks need the package list.
    if options.crates != CrateScope::Changed {
        args.push("--all-crates".to_owned());
    }
    args
}

fn text_lines(bytes: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(bytes)
        .lines()
        .map(str::to_owned)
        .collect()
}

const DIAGNOSTIC_BYTES: usize = 4096;

/// Cargo often ends stderr with an error count. Prefer a compiler error and
/// its location when both fit in the tail. Never include a source excerpt.
fn located_error(bytes: &[u8]) -> Option<String> {
    let start = bytes.len().saturating_sub(DIAGNOSTIC_BYTES);
    let mut lines = bytes[start..].split(|byte| *byte == b'\n');
    // A clipped source line can start with the word "error".
    if start > 0 && bytes[start - 1] != b'\n' {
        lines.next();
    }
    for (message, next) in lines.clone().zip(lines.skip(1)) {
        let location = next.trim_ascii_start();
        if (message.starts_with(b"error: ") || message.starts_with(b"error[E"))
            && location.starts_with(b"--> ")
        {
            let message = String::from_utf8_lossy(message);
            let location = String::from_utf8_lossy(location);
            return Some(format!("{message} {location}"));
        }
    }
    None
}

/// Bound the displayed tail before decoding. A single line can fill the stream.
fn cargo_diagnostic(bytes: &[u8]) -> String {
    let Some(line) = bytes
        .rsplit(|byte| *byte == b'\n')
        .map(<[u8]>::trim_ascii_end)
        .find(|line| !line.is_empty())
    else {
        return "no Cargo diagnostic".to_owned();
    };
    let start = line.len().saturating_sub(DIAGNOSTIC_BYTES);
    let mut text = String::from_utf8_lossy(&line[start..]).into_owned();
    if text.starts_with("error: could not compile ")
        && text.contains(" previous error")
        && let Some(message) = located_error(bytes)
    {
        text = message;
    }
    text.retain(|ch| !ch.is_control() && !matches!(ch, '\u{2028}' | '\u{2029}'));
    if start > 0 {
        format!("... {text}")
    } else {
        text
    }
}

/// The exit code of the merge-base run. A signal or an unknown code fails the run.
fn exit_code(status: Option<i32>) -> ExitCode {
    match status {
        Some(0) => ExitCode::Success,
        Some(2) => ExitCode::Usage,
        Some(3) => ExitCode::Config,
        Some(4) => ExitCode::Environment,
        Some(_) | None => ExitCode::Failed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    #[test]
    fn a_build_counts_for_the_merge_base_only_with_the_same_sources() {
        let fixture = Fixture::new("same_build");
        fixture.git_init();
        fixture.write("runner/src/main.rs", "fn main() {}\n");
        fixture.write("Cargo.lock", "version = 4\n");
        let base = fixture.commit("feat: base");
        fixture.write("README.md", "text\n");
        let docs = fixture.commit("docs: text");
        let same = |own: &str, dir: &str| same_build(fixture.root(), own, &base, dir);
        assert!(same(&docs, "runner"));
        assert!(!same(&docs, "missing"));
        assert!(!same(&"0".repeat(40), "runner"));
        assert!(!same("unknown", "runner"));
        fixture.write("Cargo.lock", "version = 5\n");
        assert!(!same(&fixture.commit("build: lock"), "runner"));
        fixture.write("Cargo.lock", "version = 4\n");
        fixture.write("runner/src/main.rs", "fn main() { }\n");
        assert!(!same(&fixture.commit("fix: main"), "runner"));
    }
    use crate::commands::verify::{Level, Rows};
    use crate::verify::plan::Tier;

    #[test]
    fn base_build_shows_the_first_located_error_instead_of_the_count() {
        let log = b"warning: unused import\n --> src/a.rs:1:2\n\
            error[E0425]: missing item\r\n  --> src/lib.rs:5:4\r\n\
            5 | private source line\nerror: other failure\n --> src/bin.rs:3:8\n\
            error: could not compile `demo` (lib) due to 2 previous errors\n";
        assert_eq!(
            cargo_diagnostic(log),
            "error[E0425]: missing item --> src/lib.rs:5:4"
        );
        let fault = b"error: planted\n  --> src/main.rs:1:1\n\
            error: could not compile `demo` (bin) due to 1 previous error; 1 warning emitted\n";
        assert_eq!(
            cargo_diagnostic(fault),
            "error: planted --> src/main.rs:1:1"
        );
    }

    #[test]
    fn base_build_keeps_other_diagnostics_and_omits_source_lines() {
        let input = "error: old\n --> old.rs:1:1\nsource text\nfinal diagnostic\n";
        assert_eq!(cargo_diagnostic(input.as_bytes()), "final diagnostic");
        let summary = "error: could not compile `demo` (lib) due to 1 previous error";
        let without_location = format!("error: planted\n1 | private source line\n{summary}");
        assert_eq!(cargo_diagnostic(without_location.as_bytes()), summary);
        let long = format!("error: {}\n --> old.rs:1:1\n{summary}", "x".repeat(8192));
        assert_eq!(cargo_diagnostic(long.as_bytes()), summary);
    }

    #[test]
    fn base_build_reads_only_complete_diagnostics_in_the_tail() {
        let summary = "error: could not compile `demo` (lib) due to 1 previous error";
        let partial = format!("error: false\n --> other.rs:1:2\n{summary}");
        let line = format!("source text {partial: <4096}");
        assert_eq!(cargo_diagnostic(line.as_bytes()), summary);
        let mut bytes = vec![0xff; 8192];
        bytes.extend_from_slice(format!("\nerror: real\n --> lib.rs:4:2\n{summary}").as_bytes());
        assert_eq!(cargo_diagnostic(&bytes), "error: real --> lib.rs:4:2");
    }

    #[test]
    fn only_a_small_workspace_with_a_release_profile_opts_in() {
        let fixture = crate::fixture::Fixture::new("base-build-manifest");
        let workspace = "[workspace]\n";
        let profile = "[profile.harness-ci]\ninherits='release'\n";
        let valid = format!("{workspace}{profile}");
        for manifest in [
            profile.to_owned(),
            valid.replace("release", "dev"),
            format!("{valid}#{}", "x".repeat(1024 * 1024)),
        ] {
            fixture.write(CRATE_MANIFEST, &manifest);
            assert_eq!(build_profile(fixture.root()).unwrap(), "release");
        }
        fixture.write(CRATE_MANIFEST, &valid);
        assert_eq!(build_profile(fixture.root()).unwrap(), "harness-ci");
    }

    #[test]
    fn two_full_reports_keep_both_summaries_and_fixes() {
        let failed = |id| {
            let mut lines = vec![
                format!("FAIL      {id}: timeout"),
                format!("fix: retry {id}"),
            ];
            lines.extend(vec!["detail".to_owned(); 36]);
            lines.push(format!("log: {id}.log"));
            lines.push(format!("1 failed. Logs: {id}"));
            Report {
                lines,
                code: ExitCode::Failed,
            }
        };
        let report = with_branch_pass(failed("base"), Ok(failed("branch")), Rows::Gate);
        assert_eq!(report.code, ExitCode::Failed);
        for id in ["base", "branch"] {
            assert!(report.lines.contains(&format!("fix: retry {id}")));
            assert!(report.lines.contains(&format!("log: {id}.log")));
            assert!(report.lines.contains(&format!("1 failed. Logs: {id}")));
        }
        assert!(report.lines.contains(&BRANCH_HEADER.to_owned()));
        assert!(report.lines.len() <= 40, "{:?}", report.lines);
    }

    #[test]
    fn two_dense_reports_keep_the_pass_headers_and_results() {
        let failed = |id| {
            let mut lines = vec![format!("budget: {id}")];
            for index in 0..9 {
                lines.extend([
                    format!("FAIL      {id}-{index}: timeout"),
                    "fix: retry".to_owned(),
                    "detail".to_owned(),
                    format!("log: {id}-{index}.log"),
                ]);
            }
            lines.push(format!("9 failed. Logs: {id}"));
            Report {
                lines,
                code: ExitCode::Failed,
            }
        };
        let mut gate = failed("base");
        let mut lines = vec![
            "merge-base build: sha".to_owned(),
            "merge-base run: sha".to_owned(),
        ];
        lines.extend(gate.lines);
        gate.lines = lines;
        let report = with_branch_pass(gate, Ok(failed("branch")), Rows::Gate);
        assert!(report.lines.len() <= 40);
        let text = report.lines.join("\n");
        for expected in [
            "merge-base run: sha",
            "budget: base",
            "budget: branch",
            "FAIL      base-0:",
            "FAIL      branch-0:",
            "9 failed. Logs: base",
            "9 failed. Logs: branch",
        ] {
            assert!(text.contains(expected), "{expected}: {text}");
        }
    }

    #[test]
    fn old_runner_tail_cannot_replace_the_actual_log_path() {
        let mut lines = vec![
            "FAIL      lint: timeout".to_owned(),
            "fix: retry lint".to_owned(),
            "log: retrying".to_owned(),
            "log: other/lint.log".to_owned(),
            "log: run/other.log".to_owned(),
        ];
        lines.extend(vec!["detail".to_owned(); 17]);
        lines.push("log: run/lint.log".to_owned());
        lines.push("0 passed, 1 failed, 0 unknown, 0 deferred, 0 skipped. Logs: run".to_owned());
        let shown = fit_pass(lines, 19);
        assert!(shown.contains(&"log: run/lint.log".to_owned()), "{shown:?}");
        assert!(shown.contains(&"fix: retry lint".to_owned()));
    }

    #[test]
    fn lost_inputs_do_not_hide_the_next_steps_log() {
        let mut lines = vec![
            "UNKNOWN   first: not checked: missing input".to_owned(),
            "UNKNOWN   second: not checked: missing tool".to_owned(),
            "FAIL      build: timeout".to_owned(),
            "fix: retry build".to_owned(),
            "FAIL      decoy: raw tool text".to_owned(),
            "log: run/decoy.log".to_owned(),
        ];
        lines.extend(vec!["detail".to_owned(); 18]);
        lines.push("log: run/build.log".to_owned());
        lines.push("0 passed, 1 failed, 2 unknown, 0 deferred, 0 skipped. Logs: run".to_owned());
        let shown = fit_pass(lines, 19);
        assert!(
            shown.contains(&"log: run/build.log".to_owned()),
            "{shown:?}"
        );
        assert!(shown.contains(&"fix: retry build".to_owned()));
        assert!(
            shown
                .iter()
                .any(|line| line.starts_with("UNKNOWN   first:"))
        );
    }

    /// R-331: the `full` job's `--skip` and a `[[ci.jobs]]` row's `--step` split the core
    /// steps of the merge-base run, so each runs at the merge base in exactly one job.
    #[test]
    fn skip_and_step_split_the_merge_base_core_steps() {
        let text = "version = 1\n[repo]\ndefault_branch = \"main\"\n\
                    [[full]]\nid = \"commits\"\ncheck = \"commits\"\n\
                    [[full]]\nid = \"test-integrity\"\ncheck = \"test-integrity\"\n\
                    [[full]]\nid = \"protected-diff\"\ncheck = \"protected-diff\"\n\
                    [[full]]\nid = \"test-all\"\nprogram = \"cargo\"\ntimeout_s = 9\n";
        let moved = vec!["test-integrity".to_owned(), "test-all".to_owned()];
        let full = without(base::core_steps(Some(text), Tier::Full, &[]), &moved);
        let own = base::core_steps(Some(text), Tier::Full, &moved);
        assert_eq!(full, ["commits", "protected-diff"]);
        assert_eq!(own, ["test-integrity"]);
        let mut all = [full, own].concat();
        all.sort();
        assert_eq!(all, ["commits", "protected-diff", "test-integrity"]);
    }

    #[test]
    fn base_args_forward_the_run() {
        let options = Options {
            form: crate::commands::verify::Form::Tier,
            tier: Tier::Full,
            staged: false,
            ci: true,
            filter: vec!["test-all".to_owned()],
            skip: Vec::new(),
            selection: crate::verify::plan::Selection::Tier,
            shard: None,
            crates: CrateScope::All,
            rows: Rows::Gate,
            passes: super::super::Passes::Reuse,
            level: Level::Top,
            core_reports: Vec::new(),
            base_result: None,
            pr: None,
        };
        assert_eq!(
            base_args(&options),
            [
                "verify",
                "full",
                "--ci",
                "--from-base",
                "--step",
                "test-all",
                "--all-crates"
            ]
        );
        let expected = base_args(&options);
        assert_eq!(
            base_args(&Options {
                crates: CrateScope::AllUnits,
                ..options
            }),
            expected
        );
    }

    fn os_vars(pairs: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
        pairs
            .iter()
            .map(|(key, value)| (OsString::from(key), OsString::from(value)))
            .collect()
    }

    #[test]
    fn base_prefix_sits_outside_the_checkout() {
        // An absolute folder on every host, Windows included.
        let work = Path::new(env!("CARGO_MANIFEST_DIR")).join("work");
        let root = work.join("repo");
        let temp = work.join("_temp");
        let runner = os_vars(&[("RUNNER_TEMP", temp.to_str().unwrap())]);
        assert_eq!(base_prefix(&root, &runner).unwrap(), temp.join("ci-base"));
        assert_eq!(base_prefix(&root, &[]).unwrap(), work.join("repo.ci-base"));
        let target = root.join("target");
        let inside = os_vars(&[("RUNNER_TEMP", target.to_str().unwrap())]);
        let inside_error = base_prefix(&root, &inside).unwrap_err();
        assert!(
            matches!(&inside_error, HarnessError::Environment { what, .. } if what.contains("inside the checkout")),
            "{inside_error}"
        );
        let relative = os_vars(&[("RUNNER_TEMP", "temp")]);
        let error = base_prefix(&root, &relative).unwrap_err();
        assert!(
            matches!(&error, HarnessError::Environment { what, .. } if what.contains("not absolute")),
            "{error}"
        );
    }

    #[test]
    fn windows_base_build_filters_mixed_case_overrides() {
        let home = ("Cargo_Home", "/cargo");
        let vars = os_vars(&[
            home,
            ("Cargo_Target_Dir", "/target"),
            ("Cargo_build_target_dir", "/alternate"),
            ("cargo_build_build_dir", "/build"),
            ("Rustc_Wrapper", "compiler"),
            ("Gh_Token", "t"),
        ]);
        assert_eq!(build_vars_on(&vars, System::Windows), os_vars(&[home]));
        assert_eq!(build_vars_on(&vars, System::Other), vars);
    }

    #[test]
    fn build_vars_drop_toolchain_overrides() {
        let vars = os_vars(&[
            ("PATH", "/bin"),
            ("CARGO_HOME", "/cargo"),
            ("RUSTUP_HOME", "/rustup"),
            ("CARGO", "/bin/cargo"),
            ("CARGO_TARGET_DIR", "/t"),
            ("CARGO_BUILD_TARGET_DIR", "/alternate"),
            ("CARGO_BUILD_BUILD_DIR", "/intermediate"),
            ("CARGO_BUILD_RUSTC_WRAPPER", "w"),
            ("CARGO_ENCODED_RUSTFLAGS", "x"),
            ("RUSTC", "r"),
            ("RUSTC_WRAPPER", "w"),
            ("RUSTC_WORKSPACE_WRAPPER", "w"),
            ("RUSTDOCFLAGS", "d"),
            ("RUSTFLAGS", "f"),
            ("RUSTUP_TOOLCHAIN", "stable"),
            ("GH_TOKEN", "t"),
        ]);
        let kept: Vec<String> = build_vars(&vars)
            .into_iter()
            .map(|(key, _)| key.to_string_lossy().into_owned())
            .collect();
        assert_eq!(kept, ["PATH", "CARGO_HOME", "RUSTUP_HOME"]);
    }

    #[test]
    fn branch_pass_error_fails_a_passing_gate() {
        let gate = |code| Report {
            lines: vec!["gate".to_owned()],
            code,
        };
        let error = || HarnessError::Usage("unknown step `x`".to_owned());
        let report = with_branch_pass(gate(ExitCode::Success), Err(error()), Rows::Gate);
        assert_eq!(report.code, ExitCode::Usage);
        assert_eq!(report.lines, ["gate", BRANCH_HEADER, "unknown step `x`"]);
        let failed = with_branch_pass(gate(ExitCode::Failed), Err(error()), Rows::Gate);
        assert_eq!(failed.code, ExitCode::Usage);
        let passed = Report {
            lines: vec!["REPORT    a".to_owned()],
            code: ExitCode::Success,
        };
        let reported = with_branch_pass(gate(ExitCode::Failed), Ok(passed), Rows::Gate);
        assert_eq!(reported.code, ExitCode::Failed);
        assert_eq!(reported.lines, ["gate", BRANCH_HEADER, "REPORT    a"]);
    }

    /// Option B: the branch pass gates, so its failure fails a passing merge-base run.
    #[test]
    fn failing_branch_pass_fails_a_passing_base_run() {
        let report = |code| Report {
            lines: vec!["x".to_owned()],
            code,
        };
        let run = with_branch_pass(
            report(ExitCode::Success),
            Ok(report(ExitCode::Failed)),
            Rows::Gate,
        );
        assert_eq!(run.code, ExitCode::Failed);
        let both = with_branch_pass(
            report(ExitCode::Success),
            Ok(report(ExitCode::Success)),
            Rows::Gate,
        );
        assert_eq!(both.code, ExitCode::Success);
        assert_eq!(
            worse(ExitCode::Environment, ExitCode::Failed),
            ExitCode::Environment
        );
        assert_eq!(worse(ExitCode::Failed, ExitCode::Config), ExitCode::Config);
    }

    #[test]
    fn exit_code_keeps_the_harness_codes() {
        assert_eq!(exit_code(Some(0)), ExitCode::Success);
        assert_eq!(exit_code(Some(1)), ExitCode::Failed);
        assert_eq!(exit_code(Some(3)), ExitCode::Config);
        assert_eq!(exit_code(Some(101)), ExitCode::Failed);
        assert_eq!(exit_code(None), ExitCode::Failed);
    }
}
