//! Runs one program step: a cleared environment, output straight to files, and a timeout.
//!
//! The step's stdout and stderr go to files through [`Stdio::from`], never through a pipe, so
//! a stuck child of the step cannot block the runner. The runner polls the child with
//! [`Child::try_wait`] and calls [`Child::kill`] at the timeout. That kills the step's own
//! process only: a process group needs `unsafe`, which the harness crates forbid, so a
//! grandchild may outlive the kill. The log says so.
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
use crate::config::tools;
use crate::exit::HarnessError;
use crate::verify::plan::Place;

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

/// How often the runner asks whether the step has ended.
const POLL: Duration = Duration::from_millis(10);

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
/// then the step's own `env`. `GH_TOKEN` never passes, because only xtask reads the reviews.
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
    let mut env = Env::new();
    for (name, value) in parent {
        if let Some(kept) = passes(name, place) {
            env.insert(kept, value.clone());
        } else if passes_through(name, passthrough) {
            env.insert(name.clone(), value.clone());
        }
    }
    for (name, value) in own {
        env.insert(OsString::from(name), OsString::from(value));
    }
    let tail = env.remove(OsStr::new("PATH")).unwrap_or_default();
    env.insert(
        OsString::from("PATH"),
        tools::pinned_path(tools_root, &tail)?,
    );
    Ok(env)
}

/// True when `[repo] env_passthrough` names the variable `name`.
fn passes_through(name: &OsStr, passthrough: &[String]) -> bool {
    let Some(name) = name.to_str() else {
        return false;
    };
    passthrough
        .iter()
        .any(|entry| match entry.strip_suffix('*') {
            Some(prefix) => !prefix.is_empty() && name.starts_with(prefix),
            None => entry == name,
        })
}

/// The name the parent variable `name` passes into a step under, or `None` when it stays out.
fn passes(name: &OsStr, place: Place) -> Option<OsString> {
    let system = if cfg!(windows) {
        System::Windows
    } else {
        System::Other
    };
    passes_on(name, place, system)
}

/// The system a step runs on, for [`passes_on`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum System {
    /// Windows: names ignore case, and [`WINDOWS_ALLOWED`] passes too.
    Windows,
    /// Any other system.
    Other,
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

/// The program a step names, as harness.md section 6 resolves it.
///
/// `cargo` is the `CARGO` variable of `env`. Any other name is the first file of that name on
/// the `PATH` of `env`, which starts with `.harness/tools/bin` of the main checkout. A name
/// found nowhere comes back as is, and the start then fails.
#[must_use]
pub fn resolve_program(name: &str, env: &Env) -> PathBuf {
    if name == "cargo"
        && let Some(cargo) = env.get(OsStr::new("CARGO"))
    {
        return PathBuf::from(cargo);
    }
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let path = env.get(OsStr::new("PATH")).cloned().unwrap_or_default();
    std::env::split_paths(&path)
        .map(|folder| folder.join(&file))
        .find(|candidate| candidate.is_file())
        .unwrap_or_else(|| PathBuf::from(name))
}

/// The folders that hold the programs of a project's own environment.
const PROJECT_BINS: &[&str] = &[
    ".venv/bin",
    ".venv/Scripts",
    "venv/bin",
    "node_modules/.bin",
];

/// `env` with the project's own program folders first on its `PATH`: those of `folder`, then
/// of each folder above it up to `root`. A step that names no pinned `tool` runs there, so it
/// finds the copy that sees the project's dependencies.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when a `PATH` entry cannot join a path list.
pub fn with_project_bins(mut env: Env, root: &Path, folder: &Path) -> Result<Env, HarnessError> {
    let tail = env.remove(OsStr::new("PATH")).unwrap_or_default();
    let entries = folder
        .ancestors()
        .take_while(|above| above.starts_with(root))
        .flat_map(|above| PROJECT_BINS.iter().map(|bin| above.join(bin)))
        .filter(|bin| bin.is_dir())
        .chain(std::env::split_paths(&tail));
    let path = std::env::join_paths(entries).map_err(|error| HarnessError::Environment {
        what: format!("cannot build the project PATH: {error}"),
        install: "remove the path separator from the project folder's name".to_owned(),
    })?;
    env.insert(OsString::from("PATH"), path);
    Ok(env)
}

/// Runs the program of `spec` and waits for it, or kills it at the timeout.
///
/// The log holds stdout, then stderr, then the runner's note on a kill. The two streams also
/// come back in [`ProgramRun::output`] for the parser.
#[must_use]
pub fn run_program(spec: &ProgramSpec) -> ProgramRun {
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
    let child = Command::new(&spec.program)
        .args(&spec.args)
        .env_clear()
        .envs(&spec.env)
        .current_dir(&spec.cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::from(out))
        .stderr(Stdio::from(err))
        .spawn();
    let mut run = match child {
        Ok(child) => wait(child, spec.timeout, start),
        Err(error) => {
            let text = format!("could not start {}: {error}", spec.program.display());
            faulted(text, start.elapsed())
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
    if let Err(error) = write_log(spec, &run) {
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

/// Polls `child` until it ends or `timeout` passes, then kills it.
fn wait(mut child: Child, timeout: Duration, start: Instant) -> ProgramRun {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return ended(status, start),
            Ok(None) if start.elapsed() >= timeout => return kill(&mut child, start),
            Ok(None) => std::thread::sleep(POLL),
            Err(error) => {
                let mut run = kill(&mut child, start);
                run.timed_out = false;
                run.fault = Some(format!("could not wait for the step: {error}"));
                return run;
            }
        }
    }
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

/// Kills the step's own process and reaps it.
fn kill(child: &mut Child, start: Instant) -> ProgramRun {
    let killed = child.kill();
    let reaped = child.wait();
    let fault = match (killed, reaped) {
        (_, Err(error)) => Some(format!("could not reap the killed step: {error}")),
        (Err(error), Ok(_)) => Some(format!("could not kill the step: {error}")),
        (Ok(()), Ok(_)) => None,
    };
    ProgramRun {
        timed_out: true,
        wall: start.elapsed(),
        fault,
        ..ProgramRun::default()
    }
}

/// Writes the step log: stdout, stderr, then the runner's note.
fn write_log(spec: &ProgramSpec, run: &ProgramRun) -> std::io::Result<()> {
    let mut log = File::create(&spec.log)?;
    log.write_all(&run.output.stdout)?;
    if !run.output.stderr.is_empty() {
        writeln!(log, "--- stderr ---")?;
        log.write_all(&run.output.stderr)?;
    }
    if run.timed_out {
        writeln!(
            log,
            "--- xtask: killed the step after {} s, at its timeout. xtask kills the step's own \
             process only, so a process the step started may still run. ---",
            spec.timeout.as_secs()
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
            let env = with_project_bins(env.clone(), root, &root.join(dir)).unwrap();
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

    #[test]
    fn unreadable_stream_is_a_fault() {
        let missing = Path::new("/nonexistent/folder/step.stdout");
        let fault = read_stream(missing).unwrap_err();
        assert!(fault.contains("could not read"), "{fault}");
    }
}
