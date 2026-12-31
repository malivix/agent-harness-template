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
//! `QM-108.core`; only a person or a review on request stops it.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use super::base_text::{BaseRun, joined};
use super::{Options, Outcome, PrInputs, RecordPaths, Row, RowKind, event, render};
use crate::config::gates::{GatesFile, SETUP_LIMIT_S};
use crate::config::project::{HarnessCrate, Project};
use crate::exit::{ExitCode, HarnessError};
use crate::git;
use crate::verify::base::{self, BaseFacts, BasePlan};
use crate::verify::plan::{CrateScope, Place, Tier};
use crate::verify::run_step::{Deadline, Listing, OutputMode, bounded_output};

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
) -> Result<Outcome, HarnessError> {
    let (facts, tiers) = facts(root, options, pr)?;
    match base::plan(&facts) {
        BasePlan::BranchOnly { reason } => {
            progress(reason);
            super::run_in(root, options, vars, started)
        }
        BasePlan::BaseCore { sha, steps } => {
            let gate = gate_from_base(root, &core_runs(options, &tiers, &steps), vars, &sha)?;
            let branch = Options {
                core_reports: steps,
                base_result: Some(gate.code),
                ..options.clone()
            };
            // A fresh clock: the release build above must not use up the pass's deadline.
            let branch = super::run_in(root, &branch, vars, Instant::now());
            let whole = (options, started.elapsed());
            Ok(joined(root, (&gate, &pr.branch), branch, whole))
        }
    }
}

/// Says on stderr what goes on. The result has its own place, at the end of stdout.
fn progress(line: &str) {
    // The run counts more than a closed pipe.
    let _ignored = crate::output::error_line(line);
}

/// The worse of two exit codes: any failure beats success, and between two failures the
/// higher code wins, so an environment or config error is not hidden by a failed step.
pub(super) fn worse(first: ExitCode, second: ExitCode) -> ExitCode {
    if (second as u8) > (first as u8) {
        second
    } else {
        first
    }
}

/// Keep a failed base visible in the saved gate, which needs an extra row for it.
pub(super) fn record(
    rows: &[Row],
    dir: &Path,
    code: ExitCode,
    base: Option<ExitCode>,
) -> (Vec<String>, ExitCode) {
    let Some(failure) = base.filter(|result| *result != ExitCode::Success) else {
        return (render::record_lines(rows, dir), code);
    };
    let reason = format!("merge-base run exited with code {}", failure as u8);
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
        shown: render::Shown::default(),
    });
    // A failure counts more than a tool that is missing.
    let code = match failure {
        ExitCode::Failed => render::code_of(&combined),
        ExitCode::Success | ExitCode::Usage | ExitCode::Config | ExitCode::Environment => {
            worse(code, failure)
        }
    };
    (render::record_lines(&combined, dir), code)
}

/// The core steps that each tier of the merge base holds.
type Tiers = Vec<(Tier, Vec<String>)>;

/// The runs of the core `steps`, one for each tier that holds some: a merge base of an older
/// version knows only the words of the tiers. An ID in two tiers runs once.
fn core_runs(options: &Options, tiers: &Tiers, steps: &[String]) -> Vec<Options> {
    let mut left = steps.to_vec();
    let mut runs = Vec::new();
    for (tier, held) in tiers {
        let (own, rest): (Vec<_>, Vec<_>) = left.into_iter().partition(|id| held.contains(id));
        left = rest;
        if !own.is_empty() {
            runs.push(Options {
                tier: *tier,
                form: super::one::Form::Tier,
                filter: own,
                skip: Vec::new(),
                shard: None,
                ..options.clone()
            });
        }
    }
    runs
}

/// Check branch configuration before building. Use the same comparison and target as the passes.
fn facts(
    root: &Path,
    options: &Options,
    pr: &PrInputs,
) -> Result<(BaseFacts, Tiers), HarnessError> {
    GatesFile::load(root)?;
    let Some(merge_base) = pr.effective_base() else {
        return Ok((BaseFacts::default(), Vec::new()));
    };
    // The core steps come from the default-branch tip, the copy the merge-base run plans
    // from (`read_inputs` with `--from-base`), so each one passed is a step it knows.
    let text = match &pr.target {
        Some(tip) => git::show(root, tip.as_str(), GATES_FILE)?,
        None => None,
    };
    let tiers = match options.form {
        super::one::Form::Whole => vec![Tier::Fast, Tier::Full],
        super::one::Form::Tier | super::one::Form::One => vec![options.tier],
    };
    let tiers: Tiers = tiers
        .into_iter()
        .map(|tier| {
            let core = base::core_steps(text.as_deref(), tier, &options.filter);
            (tier, without(core, &options.skip))
        })
        .collect();
    let mut core_steps: Vec<String> = Vec::new();
    for id in tiers.iter().flat_map(|(_, ids)| ids) {
        if !core_steps.contains(id) {
            core_steps.push(id.clone());
        }
    }
    let harness = harness_crate(root, &merge_base)?;
    if harness.crate_dir.trim_matches('/').is_empty() {
        let facts = BaseFacts {
            engine: base::Engine::Installed,
            core_steps,
            merge_base: Some(merge_base),
            ..BaseFacts::default()
        };
        return Ok((facts, tiers));
    }
    let manifest = in_crate(&harness.crate_dir, CRATE_MANIFEST);
    let base_run = in_crate(&harness.crate_dir, BASE_RUN_FILE);
    let facts = BaseFacts {
        engine: base::Engine::Crate,
        base_has_xtask: git::has_path(root, &merge_base, &manifest)?,
        base_has_base_run: git::has_path(root, &merge_base, &base_run)?,
        core_steps,
        merge_base: Some(merge_base),
    };
    Ok((facts, tiers))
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

/// The file with the whole output of the merge-base run, beside the folders of the records.
const LOG: &str = "merge-base.log";

/// Builds the merge base in [`reserve_checkout`] and runs its core steps. The worktree is removed
/// afterwards, whatever the result. When this program is that build already, it runs them itself.
fn gate_from_base(
    root: &Path,
    runs: &[Options],
    vars: &[(OsString, OsString)],
    sha: &str,
) -> Result<BaseRun, HarnessError> {
    let harness = harness_crate(root, sha)?;
    if same_build(root, env!("HARNESS_BUILD_REVISION"), sha, harness.dir())
        && let Ok(own) = std::env::current_exe()
    {
        let line = format!("merge-base build: not needed, {sha} holds the same runner");
        return run_cores(root, &own, runs, vars, (sha, line));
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
    let result = build_then_run(root, &dir, runs, vars, sha);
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
    vars.iter()
        .filter(|(key, _)| {
            let key = key.to_string_lossy();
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
    runs: &[Options],
    vars: &[(OsString, OsString)],
    sha: &str,
) -> Result<BaseRun, HarnessError> {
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
    run_cores(root, &binary, runs, vars, (sha, line))
}

/// Does each of `runs` with the merge base's runner `binary`, after the `line` on its build.
fn run_cores(
    root: &Path,
    binary: &Path,
    runs: &[Options],
    vars: &[(OsString, OsString)],
    (sha, line): (&str, String),
) -> Result<BaseRun, HarnessError> {
    progress(&line);
    let paths = RecordPaths::new(root, &Project::load(root)?);
    let folder = |options: &Options| match options.rows {
        super::Rows::Gate => paths.gate.clone(),
        super::Rows::ReportOnly => paths.report.clone(),
    };
    let mut all = BaseRun {
        code: ExitCode::Success,
        steps: Vec::new(),
        records: runs.first().map_or_else(PathBuf::new, folder),
        output: String::new(),
        log: None,
    };
    // Each run clears the records of the one before.
    let mut kept: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    for options in runs {
        let (code, output) = run_core(root, binary, options, vars, sha)?;
        all.code = worse(all.code, code);
        all.output.push_str(&output);
        for id in &options.filter {
            let path = all.records.join(format!("{id}.json"));
            kept.extend(std::fs::read(&path).ok().map(|bytes| (path, bytes)));
        }
        all.steps.extend(options.filter.iter().cloned());
    }
    for (path, bytes) in kept.iter().filter(|(path, _)| !path.exists()) {
        std::fs::write(path, bytes).map_err(|error| HarnessError::Environment {
            what: format!("cannot write {}: {error}", path.display()),
            install: "check the free space and the rights of that folder".to_owned(),
        })?;
    }
    // The text of the run shows what counts. This is for a reader who doubts it.
    let log = paths.gate.with_file_name(LOG);
    let is_kept = std::fs::create_dir_all(paths.gate.parent().unwrap_or(root))
        .and_then(|()| std::fs::write(&log, &all.output));
    let shown = log.strip_prefix(root).unwrap_or(&log).display().to_string();
    if is_kept.is_ok() {
        progress(&format!("its whole output: {shown}"));
        all.log = Some(shown);
    }
    Ok(all)
}

/// Runs the core steps of one tier with the merge base's runner `binary`.
fn run_core(
    root: &Path,
    binary: &Path,
    options: &Options,
    vars: &[(OsString, OsString)],
    sha: &str,
) -> Result<(ExitCode, String), HarnessError> {
    progress(&format!("merge-base run: {sha}"));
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
    let output = [ran.stdout, ran.stderr].concat();
    let output = String::from_utf8_lossy(&output).into_owned();
    Ok((exit_code(ran.status), output))
}

/// Give Cargo its own setup budget. Both verification passes keep their clocks.
fn run_build(build: &mut Command, sha: &str) -> Result<(), HarnessError> {
    let deadline = Deadline {
        start: Instant::now(),
        limit: Duration::from_secs(u64::from(SETUP_LIMIT_S)),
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
            format!("{error} (setup limit {SETUP_LIMIT_S} s)"),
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

    /// R-331: the `full` job's `--skip` and a `[[ci.jobs]]` row's `--step` split the core
    /// steps of the merge-base run, so each runs at the merge base in exactly one job.
    #[test]
    fn skip_and_step_split_the_merge_base_core_steps() {
        let text = "version = 1\n[repo]\ndefault_branch = \"main\"\n\
                    [[full]]\nid = \"test-integrity\"\ncheck = \"test-integrity\"\n\
                    [[full]]\nid = \"protected-diff\"\ncheck = \"protected-diff\"\n\
                    [[full]]\nid = \"test-all\"\nprogram = \"cargo\"\ntimeout_s = 9\n";
        let moved = vec!["test-integrity".to_owned(), "test-all".to_owned()];
        let full = without(base::core_steps(Some(text), Tier::Full, &[]), &moved);
        let own = base::core_steps(Some(text), Tier::Full, &moved);
        assert_eq!(full, ["protected-diff"]);
        assert_eq!(own, ["test-integrity"]);
        let mut all = [full, own].concat();
        all.sort();
        assert_eq!(all, ["protected-diff", "test-integrity"]);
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
            tries: crate::mutants::Tries::Change,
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
    fn the_worse_code_wins() {
        assert_eq!(worse(ExitCode::Success, ExitCode::Failed), ExitCode::Failed);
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
