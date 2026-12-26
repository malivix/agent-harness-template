//! Runs one program step: a cleared environment, output straight to files, and a timeout.
//!
//! The step's stdout and stderr go to files through [`Stdio::from`], never through a pipe, so
//! a stuck child of the step cannot block the runner. The runner polls the child with
//! [`Child::try_wait`]. On Linux and macOS a supervised step has its own group. At timeout,
//! signal that group before reaping the child. By default, local steps stay in the foreground group
//! so that a terminal interrupt still reaches them.
//!
//! Each stream has its own file, `<step>.stdout` and `<step>.stderr`, so a parser reads stdout
//! alone. After the run, the step log `<step>.log` holds stdout, then stderr, then the
//! runner's note. The stream files stay beside it, because a grandchild may still hold them.
//!
//! [`Child::try_wait`]: std::process::Child::try_wait
//! [`Child::kill`]: std::process::Child::kill

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use crate::checks::ProgramOutput;
#[cfg(any(target_os = "linux", target_os = "macos"))]
use crate::child::{CLEANUP_LIMIT, poll};
use crate::child::{poll_before_reap, stop_child};
use crate::config::tools;
use crate::exit::HarnessError;
use crate::verify::plan::Place;

mod deadline;
pub(crate) use deadline::Deadline;
mod listing;
pub(crate) use listing::{Listing, OutputMode, bounded_output, capture_output, list_output};

mod program_run;
pub use program_run::ProgramRun;

/// The variables a step keeps from the parent environment (plan 3 decision log).
pub const ALLOWED: &[&str] = &[
    "PATH",
    "HOME",
    "CARGO",
    "CARGO_HOME",
    "RUSTUP_HOME",
    "RUSTUP_TOOLCHAIN",
    "CARGO_TARGET_DIR",
    "CARGO_BUILD_TARGET_DIR",
    "CARGO_BUILD_BUILD_DIR",
    "TMPDIR",
    "TEMP",
    "USERPROFILE",
    "SystemRoot",
];

/// The variables a step keeps on Windows as well. rustc finds MSVC `link.exe` through the
/// Visual Studio setup COM server, which sits under `ProgramData`, or through vswhere under
/// `ProgramFiles(x86)` or `ProgramFiles`. Without them it runs the first `link.exe` on `PATH`.
pub const WINDOWS_ALLOWED: &[&str] = &["ProgramData", "ProgramFiles", "ProgramFiles(x86)"];

/// The prefix of the variables a CI run passes.
const CI_PREFIX: &str = "GITHUB_";

/// The environment of a step, after the clear.
pub type Env = BTreeMap<OsString, OsString>;

/// What to run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgramSpec {
    /// The program, resolved by [`resolve_program`].
    pub program: PathBuf,
    /// The arguments, with placeholders already expanded.
    pub args: Vec<String>,
    /// The whole environment of the step. Nothing else passes.
    pub env: Env,
    /// The folder the step runs in.
    pub cwd: PathBuf,
    /// The kill limit.
    pub timeout: Duration,
    /// The step's log file. Its folder must exist.
    pub log: PathBuf,
}

/// Builds the environment of a step from `parent`, the variables of the xtask process.
///
/// The environment is cleared, then refilled with [`ALLOWED`], on Windows also with
/// [`WINDOWS_ALLOWED`], plus each `GITHUB_*` variable when `place` is a CI run,
/// then the step's own `env`. The parent `GH_TOKEN` stays with the runner for review queries.
/// `PATH` is [`tools::pinned_path`]: `<tools_root>/.harness/tools/bin`,
/// then the `PATH` of the step's `env` or of `parent`. `tools_root` is the main checkout,
/// where `tools install` puts the pinned tools, also for a step that runs in a linked worktree.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when a `PATH` entry cannot join a path list.
pub fn step_env(
    parent: &[(OsString, OsString)],
    tools_root: &Path,
    place: Place,
    own: &BTreeMap<String, String>,
) -> Result<Env, HarnessError> {
    step_env_with(parent, tools_root, place, own, &[])
}

/// [`step_env`] that also keeps each parent variable that `[repo] env_passthrough` of
/// `harness/project.toml` names: an exact name, or a prefix that ends in `*`, such as `NODE_*`.
///
/// # Errors
///
/// As [`step_env`].
pub fn step_env_with(
    parent: &[(OsString, OsString)],
    tools_root: &Path,
    place: Place,
    own: &BTreeMap<String, String>,
    passthrough: &[String],
) -> Result<Env, HarnessError> {
    program_env(
        parent,
        tools_root,
        place,
        (own, &BTreeMap::new()),
        passthrough,
    )
}

/// Apply both fixed tables before adding the pinned tool directory.
pub(crate) fn program_env(
    parent: &[(OsString, OsString)],
    tools_root: &Path,
    place: Place,
    (own, ci): (&BTreeMap<String, String>, &BTreeMap<String, String>),
    passthrough: &[String],
) -> Result<Env, HarnessError> {
    let mut env = Env::new();
    for (name, value) in parent {
        if let Some(kept) = passes(name, place) {
            env.insert(kept, value.clone());
        } else if passes_through(name, passthrough) {
            env.insert(name.clone(), value.clone());
        }
    }
    apply_fixed(&mut env, own, System::current());
    if place != Place::Local {
        apply_fixed(&mut env, ci, System::current());
    }
    let tail = env.remove(OsStr::new("PATH")).unwrap_or_default();
    env.insert(
        OsString::from("PATH"),
        tools::pinned_path(tools_root, &tail)?,
    );
    Ok(env)
}

/// Keep built-in names in the spelling the path and program lookups use.
fn apply_fixed(env: &mut Env, own: &BTreeMap<String, String>, system: System) {
    if system == System::Windows && !own.is_empty() {
        env.retain(|name, _| {
            !own.keys()
                .any(|key| name.eq_ignore_ascii_case(OsStr::new(key)))
        });
    }
    for (name, value) in own {
        let key = passes_on(OsStr::new(name), Place::Local, system)
            .unwrap_or_else(|| OsString::from(name));
        env.insert(key, OsString::from(value));
    }
}

/// Never pass the review token through project prefixes or exact step names.
fn passes_through(name: &OsStr, passthrough: &[String]) -> bool {
    let Some(name) = name.to_str() else {
        return false;
    };
    if name.eq_ignore_ascii_case("GH_TOKEN") {
        return false;
    }
    passthrough
        .iter()
        .any(|entry| match entry.strip_suffix('*') {
            Some(prefix) => !prefix.is_empty() && name.starts_with(prefix),
            None => entry == name,
        })
}

/// The name the parent variable `name` passes into a step under, or `None` when it stays out.
fn passes(name: &OsStr, place: Place) -> Option<OsString> {
    passes_on(name, place, System::current())
}

/// Environment variable naming rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum System {
    /// Windows: names ignore case, and [`WINDOWS_ALLOWED`] passes too.
    Windows,
    /// Any other system.
    Other,
}

impl System {
    /// The system running the verifier.
    pub(crate) const fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else {
            Self::Other
        }
    }
}

/// [`passes`] on `system`. Windows names ignore case, so an allowed name passes in its
/// [`ALLOWED`] or [`WINDOWS_ALLOWED`] spelling there.
fn passes_on(name: &OsStr, place: Place, system: System) -> Option<OsString> {
    let name = name.to_str()?;
    let windows = system == System::Windows;
    let extra: &[&str] = if windows { WINDOWS_ALLOWED } else { &[] };
    let allowed = ALLOWED.iter().chain(extra).find(|kept| {
        if windows {
            kept.eq_ignore_ascii_case(name)
        } else {
            **kept == name
        }
    });
    if let Some(kept) = allowed {
        return Some(OsString::from(kept));
    }
    let ci = match place {
        Place::Local => false,
        Place::Ci | Place::CiPullRequest | Place::CiDefaultTip => name.starts_with(CI_PREFIX),
    };
    ci.then(|| OsString::from(name))
}

/// The program a step names, as harness.md resolves it.
///
/// `cargo` is the `CARGO` variable of `env`, and `harness` is the running program. Any other name is the first file of that name on
/// the `PATH` of `env`, which starts with `.harness/tools/bin` of the main checkout. A name
/// found nowhere comes back as is, and the start then fails.
#[must_use]
pub fn resolve_program(name: &str, env: &Env) -> PathBuf {
    if name == "cargo"
        && let Some(cargo) = env.get(OsStr::new("CARGO"))
    {
        return PathBuf::from(cargo);
    }
    // A step that asks an adapter gets this very runner, not another version on the `PATH`.
    if name == "harness"
        && let Ok(own) = std::env::current_exe()
    {
        return own;
    }
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let path = env.get(OsStr::new("PATH")).cloned().unwrap_or_default();
    std::env::split_paths(&path)
        .map(|folder| folder.join(&file))
        .find(|candidate| candidate.is_file())
        .unwrap_or_else(|| PathBuf::from(name))
}

/// An environment folder of a project, the program folders in it, and the pack programs a
/// project installs there.
type ProjectBin = (
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
);

/// Every [`ProjectBin`].
const PROJECT_BINS: &[ProjectBin] = &[
    (".venv", &["bin", "Scripts"], &["pytest", "mypy"]),
    ("venv", &["bin"], &["pytest", "mypy"]),
    (
        "node_modules",
        &[".bin"],
        &["prettier", "eslint", "tsc", "svelte-check", "vitest"],
    ),
];

fn project_index(
    root: &Path,
    names: impl Iterator<Item = &'static str>,
    deadline: Option<Deadline>,
) -> Result<std::collections::BTreeSet<PathBuf>, HarnessError> {
    let Some(limit) = deadline else {
        return crate::git::tracked_in_folders(root, names);
    };
    let mut query = crate::git::index_command(root, names);
    let output = match list_output(&mut query, Some(limit))? {
        Listing::Output(output) => output,
        Listing::StartError(error) => return Err(crate::git::start_error(&error)),
    };
    if output.status != Some(0) {
        return Err(HarnessError::Environment {
            what: "test discovery: `git ls-files` failed".to_owned(),
            install: "check the Git index in a clean checkout".to_owned(),
        });
    }
    Ok(crate::git::paths(&String::from_utf8_lossy(&output.stdout)).collect())
}

/// `env` with the folders that hold the project's own copy of `program` first on its `PATH`:
/// those of `folder`, then of each folder above it up to `root`. A step that names no pinned
/// `tool` runs there, so it finds the copy that sees the project's dependencies. A folder
/// that git tracks is not an installed environment and is left out, and so is every folder
/// for a program the packs do not expect there.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when a `PATH` entry cannot join a path list, or git
/// cannot run.
pub fn with_project_bins(
    env: Env,
    (root, folder): (&Path, &Path),
    program: &str,
) -> Result<Env, HarnessError> {
    project_bins_before(env, (root, folder), program, None)
}

/// Resolve the project tools within the same deadline as their test list.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] if the query fails, expires or gives an invalid path.
pub(crate) fn project_bins_before(
    mut env: Env,
    (root, folder): (&Path, &Path),
    program: &str,
    deadline: Option<Deadline>,
) -> Result<Env, HarnessError> {
    let homes = PROJECT_BINS
        .iter()
        .filter(|(_, _, programs)| programs.contains(&program));
    let mut found: Vec<(PathBuf, PathBuf)> = folder
        .ancestors()
        .take_while(|above| above.starts_with(root))
        .flat_map(|above| {
            homes.clone().flat_map(move |(home, bins, _)| {
                bins.iter()
                    .map(move |bin| (above.join(home), above.join(home).join(bin)))
            })
        })
        .filter(|(_, bin)| bin.is_dir())
        .collect();
    if found.is_empty() {
        return Ok(env);
    }
    let lower = |path: &Path| PathBuf::from(path.to_string_lossy().to_lowercase());
    let paths = project_index(root, homes.map(|entry| entry.0), deadline)?;
    let tracked: Vec<PathBuf> = paths.iter().map(|path| lower(path)).collect();
    found.retain(|(home, _)| {
        let home = lower(home.strip_prefix(root).unwrap_or(home));
        !tracked.iter().any(|path| path.starts_with(&home))
    });
    let tail = env.remove(OsStr::new("PATH")).unwrap_or_default();
    let entries = found
        .into_iter()
        .map(|(_, bin)| bin)
        .chain(std::env::split_paths(&tail));
    let path = std::env::join_paths(entries).map_err(|error| HarnessError::Environment {
        what: format!("cannot build the project PATH: {error}"),
        install: "remove the path separator from the project folder's name".to_owned(),
    })?;
    env.insert(OsString::from("PATH"), path);
    Ok(env)
}

/// `env` with the settings of `program` that the harness gives. npm runs its scripts with the
/// system shell, unless the step's own `env` names another.
#[must_use]
pub fn with_program_settings(mut env: Env, program: &str) -> Env {
    if program == "npm" {
        let shell = if cfg!(windows) { "cmd.exe" } else { "/bin/sh" };
        env.entry(OsString::from("npm_config_script_shell"))
            .or_insert_with(|| OsString::from(shell));
    }
    env
}

/// Runs the program of `spec` and waits for it, or kills it at the timeout.
///
/// The log holds stdout, then stderr, then any runner note. Silent nonzero exits
/// leave the exit code in the log. Only the original streams reach the parser.
#[must_use]
pub fn run_program(spec: &ProgramSpec) -> ProgramRun {
    run_program_at(spec, Place::Local)
}

/// Run a planned program with the cancellation rules of the verifier, not the step environment.
pub(crate) fn run_program_at(spec: &ProgramSpec, place: Place) -> ProgramRun {
    let out_path = spec.log.with_extension("stdout");
    let err_path = spec.log.with_extension("stderr");
    let start = Instant::now();
    let files = File::create(&out_path).and_then(|out| Ok((out, File::create(&err_path)?)));
    let (out, err) = match files {
        Ok(pair) => pair,
        Err(error) => {
            let text = format!(
                "could not start: cannot create the log {}: {error}",
                spec.log.display()
            );
            return faulted(text, start.elapsed());
        }
    };
    let mut command = Command::new(&spec.program);
    let stop_group = prepare_group(&mut command, place);
    let child = command
        .args(&spec.args)
        .env_clear()
        .envs(&spec.env)
        .current_dir(&spec.cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::from(out))
        .stderr(Stdio::from(err))
        .spawn();
    let (mut run, cleanup_note) = match child {
        Ok(child) => wait(child, spec.timeout, start, stop_group),
        Err(error) => {
            let text = format!("could not start {}: {error}", spec.program.display());
            (faulted(text, start.elapsed()), None)
        }
    };
    for (path, stream) in [
        (&out_path, &mut run.output.stdout),
        (&err_path, &mut run.output.stderr),
    ] {
        match read_stream(path) {
            Ok(bytes) => *stream = bytes,
            Err(fault) => {
                run.fault.get_or_insert(fault);
            }
        }
    }
    if let Err(error) = write_log(spec, &run, cleanup_note.as_deref()) {
        let text = format!("could not write the log {}: {error}", spec.log.display());
        run.fault.get_or_insert(text);
    }
    run
}

/// Reads one stream file back. A failed read is a fault, so the parser never sees a stream
/// cut short.
fn read_stream(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|error| format!("could not read {}: {error}", path.display()))
}

fn faulted(text: String, wall: Duration) -> ProgramRun {
    ProgramRun {
        wall,
        fault: Some(text),
        ..ProgramRun::default()
    }
}

/// A group signal is available only when spawn creates a new group.
type StopGroup = fn(&Child) -> std::io::Result<()>;

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn prepare_group(command: &mut Command, place: Place) -> Option<StopGroup> {
    use std::os::unix::process::CommandExt;
    if place == Place::Local && !super::cancellation::is_supervised() {
        return None;
    }
    command.process_group(0);
    Some(signal_group)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn prepare_group(_: &mut Command, _: Place) -> Option<StopGroup> {
    None
}

/// A failed group signal is a timeout diagnostic. Keep it separate from a start failure.
fn wait(
    mut child: Child,
    timeout: Duration,
    start: Instant,
    stop_group: Option<StopGroup>,
) -> (ProgramRun, Option<String>) {
    match poll_before_reap(
        &mut child,
        start,
        timeout,
        super::cancellation::is_cancelled,
    ) {
        Ok(Some(status)) => (ended(status, start), None),
        Ok(None) => stop_unreaped(&mut child, start, stop_group),
        Err(error) => {
            let text = match stop_child(&mut child) {
                Ok(()) => format!("could not wait for the step: {error}"),
                Err(cleanup) => {
                    format!("could not wait for the step: {error}. Cleanup failed: {cleanup}")
                }
            };
            (faulted(text, start.elapsed()), None)
        }
    }
}

/// The unreaped leader reserves its group ID. Always stop and reap the direct child.
fn stop_unreaped(
    child: &mut Child,
    start: Instant,
    group: Option<StopGroup>,
) -> (ProgramRun, Option<String>) {
    let is_cancelled = super::cancellation::is_cancelled();
    let group_error = group.and_then(|stop| stop(child).err());
    let child_error = stop_child(child).err();
    if is_cancelled {
        let mut notes = vec![super::cancellation::diagnostics().cancelled.to_owned()];
        if let Some(error) = group_error {
            notes.push(format!(
                "Group signal failed or group already exited: {error}"
            ));
        }
        if let Some(error) = child_error {
            notes.push(format!("Could not reap the program: {error}"));
        }
        return (faulted(notes.join(". "), start.elapsed()), None);
    }
    timeout_result(start.elapsed(), group_error, child_error)
}

/// Keep both cleanup causes in the log. A program fault would override the timeout verdict.
fn timeout_result(
    wall: Duration,
    group_error: Option<std::io::Error>,
    child_error: Option<std::io::Error>,
) -> (ProgramRun, Option<String>) {
    let run = ProgramRun {
        timed_out: true,
        wall,
        ..ProgramRun::default()
    };
    let mut notes = Vec::new();
    if let Some(error) = group_error {
        let tag = super::cancellation::diagnostics().group_timeout;
        notes.push(format!(
            "{tag}: `/bin/kill` failed to signal the process group. It may have exited: {error}"
        ));
    }
    if let Some(error) = child_error {
        notes.push(format!(
            "step-reap-timeout: could not stop and reap the program: {error}"
        ));
    }
    let note = (!notes.is_empty()).then(|| notes.join("\n"));
    (run, note)
}

/// A stopped or blocked helper must not stall the next check.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn wait_for_signal(helper: &mut Child, limit: Duration) -> std::io::Result<()> {
    let error = match poll(helper, Instant::now(), limit) {
        Ok(Some(status)) if status.success() => return Ok(()),
        Ok(Some(status)) => return Err(std::io::Error::other(status.to_string())),
        Ok(None) => std::io::Error::new(std::io::ErrorKind::TimedOut, "signal helper timed out"),
        Err(error) => error,
    };
    stop_child(helper)?;
    Err(error)
}

/// Bypass the step's PATH and shell. A negative group ID must never be -1 or 0.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn signal_group(child: &Child) -> std::io::Result<()> {
    let id = child.id();
    if id <= 1 {
        return Err(std::io::Error::other("invalid group ID"));
    }
    let group = format!("-{id}");
    let start = Instant::now();
    stop_group_with(
        |signal, limit| send_signal(&group, signal, limit),
        || start.elapsed(),
        std::thread::sleep,
    )
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn stop_group_with(
    mut send: impl FnMut(&str, Duration) -> std::io::Result<()>,
    elapsed: impl Fn() -> Duration,
    mut wait: impl FnMut(Duration),
) -> std::io::Result<()> {
    // A helper can deliver TERM but fail to report it in time. Keep that
    // diagnostic and give the runner its second request while time remains.
    let reserve = CLEANUP_LIMIT / 4;
    let grace_limit = CLEANUP_LIMIT.saturating_sub(reserve);
    let remaining = || grace_limit.saturating_sub(elapsed());
    let mut grace = Ok(());
    for pause in [CLEANUP_LIMIT / 8, CLEANUP_LIMIT / 2] {
        let left = remaining();
        if left.is_zero() {
            grace = grace.and(Err(std::io::Error::other("TERM budget exhausted")));
            break;
        }
        let request = send("-TERM", left.min(CLEANUP_LIMIT / 4));
        grace = grace.and(request);
        // Give the runner time to forward shutdown after the helper returns.
        wait(pause.min(remaining()));
    }
    // Keep the leader unreaped and always force the original group to stop.
    send("-KILL", reserve + remaining()).and(grace)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn send_signal(group: &str, signal: &str, limit: Duration) -> std::io::Result<()> {
    let mut helper = Command::new("/bin/kill")
        .env_clear()
        .args([signal, "--", group])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    wait_for_signal(&mut helper, limit)
}

fn ended(status: ExitStatus, start: Instant) -> ProgramRun {
    ProgramRun {
        output: ProgramOutput {
            status: status.code(),
            ..ProgramOutput::default()
        },
        wall: start.elapsed(),
        ..ProgramRun::default()
    }
}

/// Writes the step log: stdout, stderr, then the runner's note.
fn write_log(
    spec: &ProgramSpec,
    run: &ProgramRun,
    cleanup_note: Option<&str>,
) -> std::io::Result<()> {
    let mut log = File::create(&spec.log)?;
    log.write_all(&run.output.stdout)?;
    if !run.output.stderr.is_empty() {
        writeln!(log, "--- stderr ---")?;
        log.write_all(&run.output.stderr)?;
    }
    // Match the parser's Unicode whitespace rule. Invalid UTF-8 produces a
    // replacement character in the parser, so it counts as output here.
    let blank = |bytes: &[u8]| std::str::from_utf8(bytes).is_ok_and(|text| text.trim().is_empty());
    if let Some(code) = run.output.status
        && code != 0
        && run.fault.is_none()
        && !run.timed_out
        && blank(&run.output.stdout)
        && blank(&run.output.stderr)
    {
        writeln!(
            log,
            "--- runner: exit code {code}. No diagnostic output. ---"
        )?;
    }
    if run.timed_out {
        writeln!(
            log,
            "--- harness: timeout after {} s. Workers outside the stopped process or group \
             may still run. ---",
            spec.timeout.as_secs()
        )?;
    }
    if let Some(note) = cleanup_note {
        writeln!(
            log,
            "{note}\nhelp: check the worker image and isolate the retry"
        )?;
    }
    if let Some(fault) = &run.fault {
        writeln!(log, "--- xtask: {fault} ---")?;
    }
    log.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn late_signal_helper_does_not_cancel_the_second_request() {
        let clock = std::cell::Cell::new(Duration::ZERO);
        let mut requests = Vec::new();
        let error = stop_group_with(
            |signal, limit| {
                requests.push(signal.to_owned());
                if requests.len() == 1 {
                    clock.set(limit);
                    Err(std::io::Error::other("late helper"))
                } else {
                    Ok(())
                }
            },
            || clock.get(),
            |pause| clock.set(clock.get() + pause),
        )
        .unwrap_err();
        assert_eq!(requests, ["-TERM", "-TERM", "-KILL"]);
        assert!(error.to_string().contains("late helper"), "{error}");
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn slow_signal_helpers_leave_time_for_forwarding_and_force() {
        let clock = std::cell::Cell::new(Duration::ZERO);
        let mut deliveries = Vec::new();
        let mut forced = None;
        stop_group_with(
            |signal, limit| {
                if signal == "-TERM" {
                    let cost = Duration::from_millis(90);
                    assert!(limit >= cost);
                    clock.set(clock.get() + cost);
                    deliveries.push(clock.get());
                } else {
                    assert_eq!(signal, "-KILL");
                    forced = Some((clock.get(), limit));
                }
                Ok(())
            },
            || clock.get(),
            |pause| clock.set(clock.get() + pause),
        )
        .unwrap();
        let (sent, limit) = forced.unwrap();
        assert_eq!(deliveries.len(), 2);
        // The fixture needs 175 ms to forward. Allow two 100 ms quota periods too.
        assert!(sent >= deliveries[1] + Duration::from_millis(375));
        assert!(limit >= CLEANUP_LIMIT / 4);
        assert_eq!(sent + limit, CLEANUP_LIMIT);
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn stalled_signal_helper_is_reaped_on_timeout() {
        // Hold the write end of the pipe open. The reader cannot reach EOF.
        let mut reader = Command::new("/bin/cat")
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let error = wait_for_signal(&mut reader, Duration::ZERO).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
        assert!(reader.try_wait().unwrap().is_some());
    }

    // Linux exposes the exited, unreaped state without consuming the leader's ID.
    #[cfg(target_os = "linux")]
    #[test]
    fn expired_group_is_signalled_before_reaping_an_exited_leader() {
        let mut command = Command::new("/bin/true");
        assert!(prepare_group(&mut command, Place::Ci).is_some());
        let mut child = command.spawn().unwrap();
        let status = format!("/proc/{}/status", child.id());
        let start = Instant::now();
        while !std::fs::read_to_string(&status)
            .unwrap()
            .contains("State:\tZ")
        {
            if start.elapsed() >= CLEANUP_LIMIT {
                stop_child(&mut child).unwrap();
                panic!("leader did not exit");
            }
            std::thread::yield_now();
        }
        let (run, note) = wait(
            child,
            Duration::ZERO,
            start,
            Some(|leader| {
                assert!(std::path::Path::new(&format!("/proc/{}", leader.id())).exists());
                Err(std::io::Error::other("signal before reap"))
            }),
        );
        assert!(run.timed_out);
        assert!(note.unwrap().contains("signal before reap"));
        assert!(!std::path::Path::new(&status).exists());
    }

    #[test]
    fn slow_reaping_keeps_the_timeout_and_both_causes() {
        let (run, note) = timeout_result(
            Duration::from_secs(3),
            Some(std::io::Error::other("fixture denial")),
            Some(std::io::Error::other("fixture reap failure")),
        );
        assert!(run.timed_out);
        assert!(run.fault.is_none(), "cleanup hid the timeout: {run:?}");
        let text = note.unwrap();
        assert!(text.contains("fixture denial"), "{text}");
        assert!(text.contains("fixture reap failure"), "{text}");
    }

    #[test]
    fn group_error_names_the_helper_and_keeps_the_timeout() {
        let fixture = crate::fixture::Fixture::new("group_cleanup");
        let spec = ProgramSpec {
            program: PathBuf::from("sample"),
            args: Vec::new(),
            env: Env::new(),
            cwd: fixture.root().to_path_buf(),
            timeout: Duration::from_secs(2),
            log: fixture.root().join("sample.log"),
        };
        let error = std::io::Error::other("fixture denial");
        let (run, note) = timeout_result(spec.timeout, Some(error), None);
        write_log(&spec, &run, note.as_deref()).unwrap();
        let log = std::fs::read_to_string(&spec.log).unwrap();
        assert!(log.contains("timeout after 2 s"), "{log}");
        assert!(log.contains("ci-group-timeout: `/bin/kill`"), "{log}");
        assert!(log.contains("fixture denial\nhelp: check"), "{log}");
        assert!(log.contains("isolate the retry"), "{log}");
    }

    #[test]
    fn only_blank_streams_get_a_silent_exit_note() {
        let fixture = crate::fixture::Fixture::new("silent_unicode");
        let spec = ProgramSpec {
            program: PathBuf::from("sample"),
            args: Vec::new(),
            env: Env::new(),
            cwd: fixture.root().to_path_buf(),
            timeout: Duration::from_secs(5),
            log: fixture.root().join("sample.log"),
        };
        let mut run = ProgramRun::default();
        run.output.status = Some(7);
        run.output.stderr = "\u{a0}\u{2003}".as_bytes().to_vec();
        write_log(&spec, &run, None).unwrap();
        let log = std::fs::read_to_string(&spec.log).unwrap();
        assert!(log.contains("exit code 7"), "{log:?}");
        run.output.stderr.clear();
        for bytes in ["界".as_bytes(), &[0xff]] {
            run.output.stdout = bytes.to_vec();
            write_log(&spec, &run, None).unwrap();
            assert_eq!(std::fs::read(&spec.log).unwrap(), bytes);
        }
    }

    #[test]
    fn ci_env_keeps_the_pinned_directory_first() {
        let root = Path::new("checkout");
        let own = BTreeMap::from([("PATH".to_owned(), "local".to_owned())]);
        let ci = BTreeMap::from([("PATH".to_owned(), "worker".to_owned())]);
        for place in [
            Place::Local,
            Place::Ci,
            Place::CiPullRequest,
            Place::CiDefaultTip,
        ] {
            let env = program_env(&[], root, place, (&own, &ci), &[]).unwrap();
            let paths: Vec<_> = std::env::split_paths(&env[OsStr::new("PATH")]).collect();
            let tail = if place == Place::Local {
                "local"
            } else {
                "worker"
            };
            assert_eq!(paths, [tools::bin_folder(root), PathBuf::from(tail)]);
        }
    }

    #[test]
    fn fixed_values_replace_equivalent_parent_names() {
        let mut env = Env::from([("test_endpoint".into(), "parent".into())]);
        let own = BTreeMap::from([("TEST_ENDPOINT".to_owned(), "fixed".to_owned())]);
        apply_fixed(&mut env, &own, System::Other);
        assert_eq!(env[OsStr::new("test_endpoint")], "parent");
        assert_eq!(env[OsStr::new("TEST_ENDPOINT")], "fixed");
        apply_fixed(&mut env, &own, System::Windows);
        assert_eq!(env, Env::from([("TEST_ENDPOINT".into(), "fixed".into())]));
    }

    #[test]
    fn windows_fixed_names_keep_the_path_and_cargo_lookups() {
        let own = BTreeMap::from([
            ("Cargo".to_owned(), "fixed-cargo".to_owned()),
            ("Path".to_owned(), "fixed-path".to_owned()),
        ]);
        let mut env = Env::from([
            ("CARGO".into(), "parent".into()),
            ("PATH".into(), "old".into()),
        ]);
        apply_fixed(&mut env, &own, System::Windows);
        assert_eq!(resolve_program("cargo", &env), PathBuf::from("fixed-cargo"));
        assert_eq!(env[OsStr::new("PATH")], "fixed-path");
        assert_eq!(env.len(), 2);
    }

    #[test]
    fn passthrough_keeps_named_and_prefixed_variables() {
        let list = [
            "VIRTUAL_ENV".to_owned(),
            "NODE_*".to_owned(),
            "*".to_owned(),
        ];
        assert!(passes_through(OsStr::new("VIRTUAL_ENV"), &list));
        assert!(passes_through(OsStr::new("NODE_OPTIONS"), &list));
        assert!(!passes_through(OsStr::new("VIRTUAL_ENVX"), &list));
        assert!(!passes_through(OsStr::new("GH_TOKEN"), &list));
    }

    #[test]
    fn cargo_resolves_to_the_cargo_variable() {
        let env = Env::from([
            (
                OsString::from("CARGO"),
                OsString::from("/toolchain/bin/cargo"),
            ),
            (OsString::from("PATH"), OsString::from("/nowhere")),
        ]);
        assert_eq!(
            resolve_program("cargo", &env),
            PathBuf::from("/toolchain/bin/cargo")
        );
        assert_eq!(resolve_program("nope", &env), PathBuf::from("nope"));
    }

    /// rustc finds MSVC `link.exe` through the Visual Studio setup COM server, registered
    /// under `%ProgramData%`, or through vswhere under `%ProgramFiles(x86)%`. Without them a
    /// Windows step linked with Git's `link.exe` and failed.
    #[test]
    fn windows_keeps_visual_studio_folders() {
        for (name, kept) in [
            ("PROGRAMDATA", "ProgramData"),
            ("ProgramFiles", "ProgramFiles"),
            ("programfiles(x86)", "ProgramFiles(x86)"),
        ] {
            assert_eq!(
                passes_on(OsStr::new(name), Place::Local, System::Windows),
                Some(OsString::from(kept)),
                "{name}"
            );
            assert_eq!(
                passes_on(OsStr::new(kept), Place::Local, System::Other),
                None
            );
        }
        assert_eq!(
            passes_on(OsStr::new("ProgramW6432"), Place::Local, System::Windows),
            None
        );
    }

    /// The project's own copy wins over the pinned one, the nearest folder first.
    #[test]
    fn project_programs_go_first() {
        let fixture = crate::fixture::Fixture::new("run_step_project_bins");
        let root = fixture.root();
        fixture.write(".harness/tools/bin/pytest", "");
        fixture.write(".venv/bin/pytest", "");
        fixture.write("app/node_modules/.bin/eslint", "");
        let pinned = tools::pinned_path(root, OsStr::new("/usr/bin")).unwrap();
        let env = Env::from([(OsString::from("PATH"), pinned)]);
        let run = |dir: &str, name: &str| {
            let env = with_project_bins(env.clone(), (root, &root.join(dir)), name).unwrap();
            resolve_program(name, &env)
        };
        assert_eq!(
            run("app", "eslint"),
            root.join("app/node_modules/.bin/eslint")
        );
        assert_eq!(run("app", "pytest"), root.join(".venv/bin/pytest"));
        assert_eq!(run("", "eslint"), PathBuf::from("eslint"));
        assert_eq!(
            resolve_program("pytest", &env),
            root.join(".harness/tools/bin/pytest")
        );
    }

    /// Only the pack programs a project installs come from its folders, and only from a folder
    /// that git does not track.
    #[test]
    fn a_project_folder_gives_its_own_tools_only() {
        let fixture = crate::fixture::Fixture::new("run_step_own_tools_only");
        fixture.git_init();
        let root = fixture.root();
        for name in ["node_modules/.bin", ".venv/bin", "app/node_modules/.bin"] {
            for program in ["cargo", "go", "npm", "git", "eslint", "pytest"] {
                fixture.write(&format!("{name}/{program}"), "");
            }
        }
        let env = Env::from([(OsString::from("PATH"), OsString::from("/none"))]);
        let run = |dir: &str, name: &str| {
            let env = with_project_bins(env.clone(), (root, &root.join(dir)), name).unwrap();
            resolve_program(name, &env)
        };
        for name in ["cargo", "go", "npm", "git"] {
            assert_eq!(run("app", name), PathBuf::from(name));
        }
        assert_eq!(run("", "eslint"), root.join("node_modules/.bin/eslint"));
        assert_eq!(run("", "pytest"), root.join(".venv/bin/pytest"));
        fixture.git(&["add", "--force", "app/node_modules", ".venv"]);
        assert_eq!(run("app", "eslint"), root.join("node_modules/.bin/eslint"));
        assert_eq!(run("", "pytest"), PathBuf::from("pytest"));
    }

    #[test]
    fn npm_scripts_run_with_the_system_shell() {
        let name = OsString::from("npm_config_script_shell");
        let set = with_program_settings(Env::new(), "npm");
        assert!(set.contains_key(&name));
        assert_eq!(with_program_settings(Env::new(), "cargo"), Env::new());
        let own = Env::from([(name, OsString::from("/bin/bash"))]);
        assert_eq!(with_program_settings(own.clone(), "npm"), own);
    }

    #[test]
    fn unreadable_stream_is_a_fault() {
        let missing = Path::new("/nonexistent/folder/step.stdout");
        let fault = read_stream(missing).unwrap_err();
        assert!(fault.contains("could not read"), "{fault}");
    }
}
