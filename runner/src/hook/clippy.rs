//! The `clippy` hook: lints the packages of the edited `.rs` files and hands the diagnostics
//! to the model (harness.md section 5.2).
//!
//! The hook runs `cargo clippy --locked -p <package>... --all-targets --message-format=short`
//! once, in the checkout that holds the files, found from each file and not from the payload
//! `cwd`, so an edit in a worktree lints the worktree's copy. A package is the nearest
//! `Cargo.toml` with a `[package]` name at or above a file; a payload whose files sit in two
//! checkouts lints the first only. cargo writes short diagnostics to stderr as
//! `path:line:col: level: message`; [`diagnostics`] keeps those lines once each, in order.
//!
//! With diagnostics, stdout gets one line of hook JSON that puts them in
//! `hookSpecificOutput.additionalContext`, at most [`MAX_CONTEXT_CHARS`] in all. Claude Code
//! adds that field next to the tool result (<https://code.claude.com/docs/en/hooks>), and Codex
//! adds it as developer context (<https://developers.openai.com/codex/hooks>). With none, the
//! hook prints nothing. When cargo stops before it lints, such as on a `Cargo.lock` that lacks
//! a dependency an edited `Cargo.toml` names, the model gets cargo's `error` lines and their
//! `-->` places instead ([`stop_lines`]), without cargo's `help` lines, since one of those says
//! to drop `--locked`. A timeout, or a cargo fault with no `error` line, prints one line on
//! stderr, which the model never sees. The hook exits 0 in every case, so it never blocks.
//!
//! The hook is synchronous: an async hook delivers on the next turn and has no enforced
//! timeout. [`CLIPPY_LIMIT`] stays under the 120 s hook timeout of the agent configs, with
//! room for the `cargo xtask` build.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::child::{self, GateOutcome};
use super::format::target;
use super::payload;
use super::reply::Reply;
use super::state::{checkout_root, state_dir, worktree_slug};

/// How long the clippy run may take before the hook kills it and reports nothing.
pub const CLIPPY_LIMIT: Duration = Duration::from_secs(60);

/// The most characters the model gets, header and cut line included, well under Claude
/// Code's 10,000 cap.
pub const MAX_CONTEXT_CHARS: usize = 4000;

/// What a clippy run that finished reports.
#[derive(Debug, PartialEq, Eq)]
enum Report {
    /// The `path:line:col` diagnostics; none when the code is clean.
    Diagnostics(Vec<String>),
    /// cargo's `error` lines, when it stopped before linting.
    Stopped(Vec<String>),
}

/// The packages one clippy run lints, in the checkout that holds them.
#[derive(Debug, Default, PartialEq, Eq)]
struct Run {
    worktree: PathBuf,
    packages: Vec<String>,
}

/// Runs clippy once for the packages of the edited `.rs` files of a `PostToolUse` payload.
/// Its output goes to a scratch pair under the state folder of `root`.
pub(crate) fn clippy(root: &Path, bytes: &[u8]) -> Reply {
    let (cwd, paths) = match payload::edited_files(bytes) {
        Ok(found) => found,
        Err(e) => return Reply::err(vec![format!("clippy: {e}")]),
    };
    let Some(cwd) = cwd else {
        if paths
            .iter()
            .any(|path| path.extension().is_some_and(|ext| ext == "rs"))
        {
            return Reply::err(vec![
                "clippy: the payload has no absolute `cwd`; nothing linted".to_owned(),
            ]);
        }
        return Reply::default();
    };
    let Some(run) = plan(&cwd, &paths) else {
        return Reply::default();
    };
    match run_clippy("cargo", root, &run, CLIPPY_LIMIT) {
        Ok(Report::Diagnostics(found)) if found.is_empty() => Reply::default(),
        Ok(Report::Diagnostics(found)) => {
            Reply::out(vec![hook_json(&context(&run.packages, &found))])
        }
        Ok(Report::Stopped(lines)) => {
            Reply::out(vec![hook_json(&stopped_context(&run.packages, &lines))])
        }
        Err(problem) => Reply::err(vec![format!("clippy: {problem}")]),
    }
}

/// The one run for the edit `paths`: the checkout of the first `.rs` file in a package, and
/// each package of that checkout once. `None` when no path is such a file.
fn plan(cwd: &Path, paths: &[PathBuf]) -> Option<Run> {
    let mut run: Option<Run> = None;
    for (worktree, package) in paths.iter().filter_map(|path| package_of(cwd, path)) {
        let run = run.get_or_insert_with(|| Run {
            worktree: worktree.clone(),
            packages: Vec::new(),
        });
        if run.worktree == worktree && !run.packages.contains(&package) {
            run.packages.push(package);
        }
    }
    run
}

/// The checkout and package of the edit `path`, or `None` for a path the hook skips: not a
/// `.rs` file, outside any checkout, or in no package.
fn package_of(cwd: &Path, path: &Path) -> Option<(PathBuf, String)> {
    let joined = cwd.join(path);
    let worktree = checkout_root(joined.parent()?)?;
    let file = target(&worktree, cwd, path).ok()?;
    let worktree = std::fs::canonicalize(&worktree).ok()?;
    let package = package_name(&file, &worktree)?;
    Some((worktree, package))
}

/// The `[package]` name of the nearest `Cargo.toml` at or above `file`, searched no higher
/// than `stop`.
pub(crate) fn package_name(file: &Path, stop: &Path) -> Option<String> {
    file.ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(stop))
        .find_map(|dir| {
            let text = std::fs::read_to_string(dir.join("Cargo.toml")).ok()?;
            let manifest: toml::Table = text.parse().ok()?;
            let name = manifest.get("package")?.get("name")?.as_str()?;
            Some(name.to_owned())
        })
}

/// Runs `program` as clippy for the packages of `run` and returns its report. A test passes a
/// stand-in for `cargo`.
///
/// # Errors
///
/// Returns one line when clippy could not start, ran past `limit`, or failed with no
/// diagnostic and no `error` line.
fn run_clippy(program: &str, root: &Path, run: &Run, limit: Duration) -> Result<Report, String> {
    let state = state_dir(root);
    // A missing folder is fine: the run falls back to a temp pair for cargo's output.
    let _made = std::fs::create_dir_all(&state);
    let logs = state.join(format!(
        "{}.{}.clippy",
        worktree_slug(&run.worktree),
        std::process::id()
    ));
    let mut args = vec!["clippy", "--locked"];
    for package in &run.packages {
        args.extend(["-p", package.as_str()]);
    }
    args.extend(["--all-targets", "--message-format=short"]);
    let ran = child::run_limited(child::program(program, &args, &run.worktree), &logs, limit);
    child::remove_logs(&logs);
    let stderr = ran.stderr_text();
    let found = diagnostics(&stderr);
    match ran.outcome {
        GateOutcome::Exited(0) => Ok(Report::Diagnostics(found)),
        GateOutcome::Exited(_) if !found.is_empty() => Ok(Report::Diagnostics(found)),
        GateOutcome::Exited(code) => {
            let stop = stop_lines(&stderr);
            if stop.is_empty() {
                Err(format!("{program} exited {code} with no diagnostic"))
            } else {
                Ok(Report::Stopped(stop))
            }
        }
        GateOutcome::TimedOut => Err(format!("{program} ran past {} s", limit.as_secs())),
        GateOutcome::FailedToStart => Err(format!("{program} could not start")),
    }
}

/// The `path:line:col: level: message` lines of cargo's short output, once each, in order.
/// A level is `warning` or `error`, with or without a code such as `error[E0425]`.
#[must_use]
pub fn diagnostics(stderr: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for line in stderr.lines().map(str::trim_end) {
        if is_diagnostic(line) && !found.iter().any(|seen| seen == line) {
            found.push(line.to_owned());
        }
    }
    found
}

/// cargo's `error` lines and their `-->` places, once each, in order: why it stopped before
/// linting.
#[must_use]
pub fn stop_lines(stderr: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for line in stderr.lines().map(str::trim_end) {
        let trimmed = line.trim_start();
        let keep = trimmed.starts_with("error:")
            || trimmed.starts_with("error[")
            || trimmed.starts_with("--> ");
        if keep && !found.iter().any(|seen| seen == line) {
            found.push(line.to_owned());
        }
    }
    found
}

/// True for `path:line:col: warning: ...` and `path:line:col: error[CODE]: ...`.
fn is_diagnostic(line: &str) -> bool {
    let mut parts = line.splitn(4, ':');
    let (Some(path), Some(row), Some(col), Some(rest)) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    let number = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let level = rest.strip_prefix(' ').unwrap_or_default();
    let level = level.split_once(':').map_or("", |(level, _)| level);
    let level = level.split_once('[').map_or(level, |(level, _)| level);
    !path.trim().is_empty() && number(row) && number(col) && matches!(level, "warning" | "error")
}

/// The `-p` flags of `packages`.
fn package_flags(packages: &[String]) -> String {
    let flags: Vec<String> = packages.iter().map(|name| format!("-p {name}")).collect();
    flags.join(" ")
}

/// The text the model gets: a header, the diagnostics, and a count of the lines cut, at
/// most [`MAX_CONTEXT_CHARS`] in all.
#[must_use]
pub fn context(packages: &[String], found: &[String]) -> String {
    let flags = package_flags(packages);
    let header = format!(
        "cargo clippy {flags} reports {} diagnostic(s) after this edit:",
        found.len()
    );
    capped(header, &flags, found)
}

/// The text the model gets when cargo stopped before linting: a header and cargo's `error`
/// lines, at most [`MAX_CONTEXT_CHARS`] in all.
#[must_use]
pub fn stopped_context(packages: &[String], lines: &[String]) -> String {
    let flags = package_flags(packages);
    let header = format!("cargo clippy {flags} stopped before linting after this edit:");
    capped(header, &flags, lines)
}

/// `header` and as many of `found` as fit, then a count of the lines cut, at most
/// [`MAX_CONTEXT_CHARS`] in all.
fn capped(header: String, flags: &str, found: &[String]) -> String {
    let tail = |cut: usize| {
        format!("... {cut} more; run `cargo clippy --locked {flags} --all-targets` for all")
    };
    // Room for the longest cut line, so the total never passes the cap.
    let budget = MAX_CONTEXT_CHARS.saturating_sub(tail(found.len()).len() + 1);
    let mut lines = vec![header];
    let mut chars = lines.iter().map(String::len).sum::<usize>();
    for line in found {
        chars += 1 + line.len();
        if chars > budget {
            break;
        }
        lines.push(line.clone());
    }
    let cut = found.len() + 1 - lines.len();
    if cut > 0 {
        lines.push(tail(cut));
    }
    lines.join("\n")
}

/// One line of `PostToolUse` hook JSON that adds `text` to the model's context.
fn hook_json(text: &str) -> String {
    serde_json::json!({
        "hookSpecificOutput": {
            "hookEventName": "PostToolUse",
            "additionalContext": text,
        }
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOISE: &str = "    Checking nexo v0.1.0 (/r/crates/nexo)\n\
        warning: `nexo` (lib) generated 1 warning\n\
        error: could not compile `nexo` (lib) due to 1 previous error\n\
        warning: build failed, waiting for other jobs to finish...\n\
        \x20   Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.40s\n";

    /// Planted fault, exact form: a plain warning line.
    #[test]
    fn keeps_a_warning_line() {
        let stderr = format!("{NOISE}crates/nexo/src/lib.rs:3:9: warning: unused variable: `x`\n");
        assert_eq!(
            diagnostics(&stderr),
            ["crates/nexo/src/lib.rs:3:9: warning: unused variable: `x`"]
        );
    }

    /// Planted fault, written another way: an error with a code, reported by two targets.
    #[test]
    fn keeps_a_coded_error_once() {
        let line = "xtask/src/a b.rs:12:5: error[E0425]: cannot find value `y` in this scope";
        let stderr = format!("{line}\n{NOISE}{line}\n");
        assert_eq!(diagnostics(&stderr), [line]);
    }

    #[test]
    fn cargo_noise_is_no_diagnostic() {
        assert_eq!(diagnostics(NOISE), Vec::<String>::new());
        assert_eq!(
            diagnostics("a.rs:x:1: warning: no line\n"),
            Vec::<String>::new()
        );
        assert_eq!(
            diagnostics("a.rs:1:2: note: not a level\n"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn context_stays_under_the_cap_and_counts_the_cut() {
        let found: Vec<String> = (0..200)
            .map(|n| format!("src/lib.rs:{n}:1: warning: {}", "w".repeat(40)))
            .collect();
        let packages = ["nexo".to_owned(), "xtask".to_owned()];
        let text = context(&packages, &found);
        assert!(text.len() <= MAX_CONTEXT_CHARS, "{}", text.len());
        let mut lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines.first().copied(),
            Some("cargo clippy -p nexo -p xtask reports 200 diagnostic(s) after this edit:")
        );
        let last = lines.pop().unwrap();
        let shown = lines.len() - 1;
        assert_eq!(&lines[1..], &found[..shown]);
        assert_eq!(
            last,
            format!(
                "... {} more; run `cargo clippy --locked -p nexo -p xtask --all-targets` for all",
                200 - shown
            )
        );
    }

    #[test]
    fn short_context_has_no_cut_line() {
        let found = ["a.rs:1:1: warning: w".to_owned()];
        assert_eq!(
            context(&["nexo".to_owned()], &found),
            "cargo clippy -p nexo reports 1 diagnostic(s) after this edit:\na.rs:1:1: warning: w"
        );
    }

    #[test]
    fn hook_json_carries_the_context() {
        let line = hook_json("a\nb");
        let value: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(value["hookSpecificOutput"]["hookEventName"], "PostToolUse");
        assert_eq!(value["hookSpecificOutput"]["additionalContext"], "a\nb");
        assert!(!line.contains('\n'));
    }

    #[test]
    fn package_of_a_workspace_file_is_its_crate() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let checkout = std::fs::canonicalize(checkout_root(root).unwrap()).unwrap();
        let found = package_of(root, Path::new("src/hook/clippy.rs")).unwrap();
        assert_eq!(found, (checkout, "harness-runner".to_owned()));
    }

    #[test]
    fn non_rust_and_missing_files_run_nothing() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert_eq!(package_of(root, Path::new("Cargo.toml")), None);
        assert_eq!(package_of(root, Path::new("src/missing.rs")), None);
        let reply = clippy(
            root,
            br#"{"tool_name":"Write","tool_input":{"file_path":"README.md"}}"#,
        );
        assert_eq!((reply.out.len(), reply.err.len(), reply.exit), (0, 0, 0));
    }

    #[test]
    fn plan_runs_each_package_once_in_one_checkout() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let checkout = std::fs::canonicalize(checkout_root(root).unwrap()).unwrap();
        let paths = [
            PathBuf::from("src/hook/clippy.rs"),
            PathBuf::from("README.md"),
            PathBuf::from("src/hook.rs"),
            PathBuf::from("tests/data/lints/rc_buffer/src/lib.rs"),
        ];
        let run = plan(root, &paths).unwrap();
        assert_eq!(run.worktree, checkout);
        assert_eq!(run.packages, ["harness-runner", "fixture-rc-buffer"]);
        assert_eq!(plan(root, &[PathBuf::from("README.md")]), None);
    }

    /// Runs [`run_clippy`] with `sh` in a fresh folder under `target/hook-fixtures/` that
    /// holds a `clippy` script, which `sh` runs in place of `cargo clippy`.
    #[cfg(unix)]
    fn fake_clippy(name: &str, script: &str, limit: Duration) -> Result<Report, String> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/hook-fixtures")
            .join(name);
        if dir.exists() {
            std::fs::remove_dir_all(&dir).unwrap();
        }
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("clippy"), script).unwrap();
        let run = Run {
            worktree: dir.clone(),
            packages: vec!["nexo".to_owned()],
        };
        run_clippy("sh", &dir, &run, limit)
    }

    #[cfg(unix)]
    #[test]
    fn run_clippy_maps_each_outcome() {
        let limit = Duration::from_secs(10);
        let found = "echo 'src/a.rs:1:1: warning: planted' >&2; exit 101\n";
        assert_eq!(
            fake_clippy("clippy-found", found, limit),
            Ok(Report::Diagnostics(vec![
                "src/a.rs:1:1: warning: planted".to_owned()
            ]))
        );
        let fault = "echo 'Segmentation fault' >&2; exit 101\n";
        assert_eq!(
            fake_clippy("clippy-fault", fault, limit),
            Err("sh exited 101 with no diagnostic".to_owned())
        );
        assert_eq!(
            fake_clippy("clippy-clean", "exit 0\n", limit),
            Ok(Report::Diagnostics(Vec::new()))
        );
        assert_eq!(
            fake_clippy("clippy-hung", "exec sleep 30\n", Duration::ZERO),
            Err("sh ran past 0 s".to_owned())
        );
    }

    /// cargo's stderr for a `Cargo.lock` that lacks a new dependency, from a run on
    /// 2026-12-03 with `thiserror = "2"` added to `crates/nexo-model/Cargo.toml`.
    const STALE_LOCK: &str = "error: cannot update the lock file /r/Cargo.lock because --locked was passed to prevent this\n\
        help: to generate the lock file without accessing the network, remove the --locked flag and use --offline instead.\n";

    /// cargo's stderr for a dependency written under `[lints]`, from the same day's run.
    const BAD_MANIFEST: &str = "error: invalid type: string \"2\", expected a map\n\
        \x20 --> crates/nexo-model/Cargo.toml:10:13\n\
        \x20  |\n\
        10 | thiserror = \"2\"\n\
        \x20  |             ^^^\n\
        error: failed to load manifest for workspace member `/r/crates/nexo-model`\n";

    /// Planted fault, exact form: the stale lock file stops cargo before it lints.
    #[cfg(unix)]
    #[test]
    fn a_stale_lock_file_is_a_stop_report() {
        let script = format!("printf '%s' '{STALE_LOCK}' >&2; exit 101\n");
        assert_eq!(
            fake_clippy("clippy-stale-lock", &script, Duration::from_secs(10)),
            Ok(Report::Stopped(vec![
                "error: cannot update the lock file /r/Cargo.lock because --locked was passed to prevent this".to_owned()
            ]))
        );
    }

    /// Planted fault, written another way: a manifest error, with its `-->` place.
    #[test]
    fn stop_lines_keep_errors_and_places_only() {
        assert_eq!(
            stop_lines(BAD_MANIFEST),
            [
                "error: invalid type: string \"2\", expected a map",
                "  --> crates/nexo-model/Cargo.toml:10:13",
                "error: failed to load manifest for workspace member `/r/crates/nexo-model`",
            ]
        );
        assert_eq!(
            stop_lines("    Checking nexo v0.1.0\nhelp: remove --locked\n"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn stopped_context_names_the_run_and_the_errors() {
        let lines = ["error: cannot update the lock file".to_owned()];
        assert_eq!(
            stopped_context(&["nexo-model".to_owned()], &lines),
            "cargo clippy -p nexo-model stopped before linting after this edit:\nerror: cannot update the lock file"
        );
    }

    #[test]
    fn run_clippy_reports_a_program_that_cannot_start() {
        let run = Run {
            worktree: PathBuf::from(env!("CARGO_MANIFEST_DIR")),
            packages: vec!["xtask".to_owned()],
        };
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/hook-fixtures");
        assert_eq!(
            run_clippy(
                "no-such-program-xtask",
                &root,
                &run,
                Duration::from_secs(10)
            ),
            Err("no-such-program-xtask could not start".to_owned())
        );
    }
}
