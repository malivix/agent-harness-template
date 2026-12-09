//! The `test-runs` hook: records the tests that failed in an agent's `cargo nextest` or
//! `cargo test` run, so `fails-first` can tell whether a new test ever failed (CODE-28).
//!
//! Claude Code sends a Bash call that exited 0 to `PostToolUse`, with the output in
//! `tool_response.stdout` and `tool_response.stderr`, and a call that exited non-zero to
//! `PostToolUseFailure`, with the output in `error`. The docs say a Bash `error` is a first
//! line `Exit code N`, then the command's output with stdout and stderr interleaved, and that
//! a long one is cut in the middle, which keeps nextest's closing `FAIL` summary lines
//! (<https://code.claude.com/docs/en/hooks>). The hook reads both shapes, and a
//! `tool_response` that is a plain string.
//!
//! A Bash call that pipes the output, such as `cargo nextest run | tail -5`, keeps only part
//! of it. So for a `cargo nextest run` call the hook also reads the failed test cases of the
//! `JUnit` report that `.config/nextest.toml` asks for, at `target/nextest/default/junit.xml` of
//! the checkout, when its root `timestamp` is no older than [`REPORT_MAX_AGE`]. A
//! `cargo test` run has no such report, so a piped one records only the lines left. A run that
//! writes no report, such as one stopped by a compile error, can record a fresh earlier report
//! again; those tests did fail in that checkout.
//!
//! [`failing_tests`] reads two line forms: nextest's `FAIL [ 0.01s] <binary> <test>` (also
//! `TIMEOUT`, `ABORT`, `LEAK-FAIL`, a `SIG...` status, a `TRY n` prefix, a `+ LEAK` mark and
//! a `(n/m)` counter) and libtest's `test <test> ... FAILED`. Each run with a failing test
//! appends one JSON line `{"checkout":"<path>","failed":[...]}` to [`RECORD`] under
//! `.harness/state/` of the main checkout, which git ignores. The checkout is the canonical
//! path of the checkout that ran the tests ([`checkout_key`]): the folder of the last
//! `cd <folder>` before the cargo words, else the payload `cwd`. Parallel worktrees often hold
//! tests of the same name, so [`recorded_failures`] reads only the lines of one checkout. A
//! `cd` to a folder that does not exist as written, such as `cd $WORKTREE`, names no
//! checkout, so the run records nothing and prints one line rather than guess. A run with no
//! failing test appends nothing. A failure that stops the build, such as a compile error,
//! names no test in the output.
//!
//! The file stays near [`MAX_RECORD_BYTES`]: past it, the hook keeps the newer half of the
//! lines before it appends. Parallel sessions append without a lock, so a line written during
//! that trim can be lost; the record is advice for a report row.

use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::Deserialize;
use serde_json::Value;

use super::reply::Reply;
use super::state::{checkout_root, state_dir};
use crate::parsers::test as junit;

/// The record file under `.harness/state/`. It was `test-runs.jsonl` while `sync` installed the
/// hook; the new name leaves those old records unread (ruling R-92).
pub const RECORD: &str = "failed-test-runs.jsonl";

/// The size past which the hook drops the older half of the record, 1 MiB.
pub const MAX_RECORD_BYTES: usize = 1024 * 1024;

/// The most test names one run records.
pub const MAX_NAMES_PER_RUN: usize = 500;

/// How old a nextest report may be and still belong to the call that just ended: the longest
/// Bash call Claude Code allows, 10 minutes. An older report of the same checkout only names
/// tests that did fail there.
pub const REPORT_MAX_AGE: Duration = Duration::from_secs(600);

/// The payload fields the hook reads. Other fields are ignored.
#[derive(Debug, Deserialize)]
struct BashPayload {
    tool_name: Option<String>,
    cwd: Option<PathBuf>,
    tool_input: Option<BashInput>,
    tool_response: Option<Value>,
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct BashInput {
    command: Option<String>,
}

/// One line of the record.
#[derive(Debug, Deserialize, serde::Serialize)]
struct Run {
    checkout: String,
    failed: Vec<String>,
}

/// The path of the record of the main checkout `root`.
#[must_use]
pub fn record_path(root: &Path) -> PathBuf {
    state_dir(root).join(RECORD)
}

/// Records the failing tests of a test run in the payload `bytes`. Any other call records
/// nothing. A problem prints one line on stderr.
pub(crate) fn test_runs(root: &Path, bytes: &[u8]) -> Reply {
    record_run(root, bytes, SystemTime::now())
}

/// [`test_runs`] at the time `now`, which dates the freshest report it reads.
fn record_run(root: &Path, bytes: &[u8], now: SystemTime) -> Reply {
    let Ok(payload) = serde_json::from_slice::<BashPayload>(bytes) else {
        return Reply::err(vec![
            "test-runs: the payload is not a hook payload".to_owned(),
        ]);
    };
    let command = payload
        .tool_input
        .as_ref()
        .and_then(|input| input.command.as_deref())
        .unwrap_or_default();
    if payload.tool_name.as_deref() != Some("Bash") || !is_test_run(command) {
        return Reply::default();
    }
    let cwd = payload.cwd.clone().filter(|cwd| cwd.is_absolute());
    let mut failed: BTreeSet<String> = failing_tests(&output_text(&payload)).into_iter().collect();
    let Some(checkout) = cwd
        .and_then(|cwd| command_folder(&cwd, command))
        .and_then(|folder| checkout_key(&folder))
    else {
        if failed.is_empty() {
            return Reply::default();
        }
        return Reply::err(vec![
            "test-runs: cannot tell which checkout ran the tests; nothing recorded".to_owned(),
        ]);
    };
    if is_nextest_run(command) {
        failed.extend(report_failures(Path::new(&checkout), now));
    }
    let mut failed: Vec<String> = failed.into_iter().collect();
    failed.truncate(MAX_NAMES_PER_RUN);
    if failed.is_empty() {
        return Reply::default();
    }
    match append(&record_path(root), &Run { checkout, failed }) {
        Ok(()) => Reply::default(),
        Err(error) => Reply::err(vec![format!("test-runs: {error}")]),
    }
}

/// True for a command that runs `cargo nextest` or `cargo test`.
fn is_test_run(command: &str) -> bool {
    let words: Vec<&str> = command.split_whitespace().collect();
    words
        .windows(2)
        .any(|pair| pair[0] == "cargo" && matches!(pair[1], "nextest" | "test"))
}

/// True for a command that runs `cargo nextest run`.
fn is_nextest_run(command: &str) -> bool {
    let words: Vec<&str> = command.split_whitespace().collect();
    words
        .windows(3)
        .any(|three| three == ["cargo", "nextest", "run"])
}

/// The folder the test run ran in: that of the last `cd <folder>` before the first `cargo`
/// word, joined to `cwd` when relative, else `cwd`. `None` when that folder does not exist as
/// written, such as `cd $WORKTREE` or a quoted path with a space.
fn command_folder(cwd: &Path, command: &str) -> Option<PathBuf> {
    let words: Vec<&str> = command
        .split_whitespace()
        .map(|word| word.trim_start_matches('('))
        .collect();
    let end = words
        .iter()
        .position(|word| *word == "cargo")
        .unwrap_or(words.len());
    let folder = words[..end]
        .windows(2)
        .rev()
        .find(|pair| pair[0] == "cd")
        .map(|pair| pair[1].trim_end_matches(';').trim_matches(['"', '\'']));
    let Some(folder) = folder else {
        return Some(cwd.to_path_buf());
    };
    let joined = cwd.join(folder);
    joined.is_dir().then_some(joined)
}

/// The record key of the checkout that holds `folder`: its canonical path.
#[must_use]
pub fn checkout_key(folder: &Path) -> Option<String> {
    let root = checkout_root(folder)?;
    let canonical = std::fs::canonicalize(root).ok()?;
    Some(canonical.to_string_lossy().into_owned())
}

/// The failed tests of the nextest report of `checkout`, when it is no older than
/// [`REPORT_MAX_AGE`] at `now`.
fn report_failures(checkout: &Path, now: SystemTime) -> Vec<String> {
    let started = now.checked_sub(REPORT_MAX_AGE).unwrap_or(now);
    std::fs::read_to_string(checkout.join(junit::REPORT))
        .ok()
        .and_then(|text| junit::failed_tests(&text, started))
        .unwrap_or_default()
}

/// The output of the call: `error`, then the `tool_response` text.
fn output_text(payload: &BashPayload) -> String {
    let mut text = payload.error.clone().unwrap_or_default();
    match &payload.tool_response {
        Some(Value::String(response)) => {
            text.push('\n');
            text.push_str(response);
        }
        Some(Value::Object(response)) => {
            for key in ["stdout", "stderr", "output"] {
                if let Some(part) = response.get(key).and_then(Value::as_str) {
                    text.push('\n');
                    text.push_str(part);
                }
            }
        }
        Some(_) | None => {}
    }
    text
}

/// The names of the tests that `output` reports as failed, once each, sorted.
#[must_use]
pub fn failing_tests(output: &str) -> Vec<String> {
    let found: BTreeSet<String> = output
        .lines()
        .filter_map(|line| nextest_failure(line).or_else(|| libtest_failure(line)))
        .map(str::to_owned)
        .collect();
    found.into_iter().collect()
}

/// The test of a nextest status line such as `FAIL [   0.008s] (3/9) xtask hook::tests::a`.
fn nextest_failure(line: &str) -> Option<&str> {
    let line = line.trim();
    let line = match line.strip_prefix("TRY ") {
        Some(rest) => rest.split_once(' ')?.1.trim_start(),
        None => line,
    };
    let (status, rest) = line.split_once(' ')?;
    let failed = matches!(status, "FAIL" | "TIMEOUT" | "ABORT" | "LEAK-FAIL")
        || (status.starts_with("SIG") && status.len() > 3);
    if !failed {
        return None;
    }
    // nextest marks a test that also leaked a handle as `FAIL + LEAK`.
    let rest = match rest.trim_start().strip_prefix('+') {
        Some(mark) => mark.trim_start().split_once(' ')?.1,
        None => rest,
    };
    let rest = rest.trim_start().strip_prefix('[')?.split_once(']')?.1;
    let mut words = rest.split_whitespace();
    let mut binary = words.next()?;
    if binary.starts_with('(') && binary.ends_with(')') {
        binary = words.next()?;
    }
    let test = words.next()?;
    (!binary.is_empty() && words.next().is_none()).then_some(test)
}

/// The test of a libtest line `test <name> ... FAILED`.
fn libtest_failure(line: &str) -> Option<&str> {
    let name = line
        .trim()
        .strip_prefix("test ")?
        .strip_suffix(" ... FAILED")?;
    (!name.is_empty() && !name.contains(' ')).then_some(name)
}

/// Appends `run` as one line to the record at `path`, first dropping the older half of the
/// lines when the file is past [`MAX_RECORD_BYTES`].
fn append(path: &Path, run: &Run) -> Result<(), String> {
    let parent = path.parent().unwrap_or(path);
    std::fs::create_dir_all(parent)
        .map_err(|e| format!("cannot make {}: {e}", parent.display()))?;
    let old = std::fs::read_to_string(path).unwrap_or_default();
    if old.len() > MAX_RECORD_BYTES {
        let lines: Vec<&str> = old.lines().collect();
        let kept = lines[lines.len() / 2..].join("\n");
        std::fs::write(path, format!("{kept}\n"))
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    }
    let line = serde_json::to_string(run).map_err(|e| e.to_string())?;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    writeln!(file, "{line}").map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// Every test name the record at `path` holds for the checkout `checkout`, a
/// [`checkout_key`]. A missing file holds none, and a line that is not a record line, such as
/// one with no checkout, is skipped.
#[must_use]
pub fn recorded_failures(path: &Path, checkout: &str) -> BTreeSet<String> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.lines()
        .filter_map(|line| serde_json::from_str::<Run>(line).ok())
        .filter(|run| run.checkout == checkout)
        .flat_map(|run| run.failed)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Planted fault, exact form: nextest's final status line.
    #[test]
    fn reads_a_nextest_fail_line() {
        let output = "     Summary [   0.008s] 2 tests run: 1 passed, 1 failed, 0 skipped\n        FAIL [   0.008s] ff tests::fails_here\n";
        assert_eq!(failing_tests(output), ["tests::fails_here"]);
    }

    /// Planted fault, written another way: libtest's line, nextest with a counter, a retry,
    /// a signal and an integration-test binary.
    #[test]
    fn reads_the_other_failure_forms() {
        let output = "test tests::inner::also_fails ... FAILED\n\
            \x20       FAIL [   0.008s] (3/9) ff tests::counted\n\
            \x20 TRY 1 FAIL [   0.008s] ff tests::retried\n\
            \x20    SIGSEGV [   0.008s] ff tests::crashed\n\
            \x20    TIMEOUT [  60.001s] ff tests::slow\n\
            \x20       FAIL [   0.008s] ff::it integ_fails\n\
            \x20FAIL + LEAK [   0.116s] ff tests::leaked\n";
        assert_eq!(
            failing_tests(output),
            [
                "integ_fails",
                "tests::counted",
                "tests::crashed",
                "tests::inner::also_fails",
                "tests::leaked",
                "tests::retried",
                "tests::slow",
            ]
        );
    }

    #[test]
    fn passing_lines_and_prose_are_no_failure() {
        let output = "        PASS [   0.008s] ff tests::passes_here\n\
            test tests::passes ... ok\n\
            test result: FAILED. 1 passed; 2 failed; 0 ignored\n\
            FAIL to read the file\n\
            error: test failed, to rerun pass `--lib`\n";
        assert_eq!(failing_tests(output), Vec::<String>::new());
    }

    #[test]
    fn only_cargo_test_runs_count() {
        assert!(is_test_run("cargo nextest run --locked -p xtask"));
        assert!(is_test_run("cd /r && cargo test --locked 2>&1 | tail"));
        assert!(!is_test_run("cargo xtask verify fast"));
        assert!(!is_test_run("echo cargo-test"));
    }

    fn fixture(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/hook-fixtures")
            .join(name);
        if dir.exists() {
            std::fs::remove_dir_all(&dir).unwrap();
        }
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A fixture folder that is a checkout: it holds a `.git` file.
    fn checkout(name: &str) -> (PathBuf, String) {
        let root = fixture(name);
        std::fs::write(root.join(".git"), "gitdir: elsewhere\n").unwrap();
        let key = checkout_key(&root).unwrap();
        (root, key)
    }

    /// A Bash payload of `command`, run in `cwd`, with `error` as its output.
    fn payload(cwd: &Path, command: &str, error: &str) -> Vec<u8> {
        serde_json::json!({
            "tool_name": "Bash",
            "cwd": cwd,
            "tool_input": { "command": command },
            "error": error,
        })
        .to_string()
        .into_bytes()
    }

    /// The time 2026-11-29T05:43:20Z, five minutes after the sample reports' `timestamp`.
    const AFTER_SAMPLES: u64 = 1_795_931_000;

    fn at(seconds: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
    }

    #[test]
    fn records_both_payload_shapes_and_reads_them_back() {
        let (root, key) = checkout("test-runs-record");
        let failure = payload(
            &root,
            "cargo nextest run --locked",
            "Exit code 100\n        FAIL [   0.008s] ff tests::a\n",
        );
        let success = serde_json::json!({
            "tool_name": "Bash",
            "cwd": root,
            "tool_input": { "command": "cargo test --locked | tail" },
            "tool_response": { "stdout": "test tests::b ... FAILED\n", "stderr": "", "interrupted": false },
        })
        .to_string()
        .into_bytes();
        let other = payload(&root, "ls", "FAIL [ 0.1s] ff tests::c");
        for bytes in [&failure, &success, &other] {
            let reply = record_run(&root, bytes, at(AFTER_SAMPLES));
            assert_eq!((reply.out.len(), reply.err.len(), reply.exit), (0, 0, 0));
        }
        let text = std::fs::read_to_string(record_path(&root)).unwrap();
        assert_eq!(
            text,
            format!(
                "{{\"checkout\":\"{key}\",\"failed\":[\"tests::a\"]}}\n{{\"checkout\":\"{key}\",\"failed\":[\"tests::b\"]}}\n"
            )
        );
        let names: Vec<String> = recorded_failures(&record_path(&root), &key)
            .into_iter()
            .collect();
        assert_eq!(names, ["tests::a", "tests::b"]);
    }

    /// Planted fault, exact form: two worktrees fail a test of the same name, and each reads
    /// back only its own run.
    #[test]
    fn each_checkout_reads_only_its_own_runs() {
        let (root, main_key) = checkout("test-runs-main");
        let worktree = root.join(".worktrees/feat-x");
        std::fs::create_dir_all(&worktree).unwrap();
        std::fs::write(worktree.join(".git"), "gitdir: elsewhere\n").unwrap();
        let worktree_key = checkout_key(&worktree).unwrap();
        let line = "        FAIL [   0.008s] ff tests::same_name\n";
        let bytes = payload(&worktree, "cargo nextest run --locked", line);
        record_run(&root, &bytes, at(AFTER_SAMPLES));
        let path = record_path(&root);
        assert_eq!(
            recorded_failures(&path, &worktree_key)
                .into_iter()
                .collect::<Vec<_>>(),
            ["tests::same_name"]
        );
        assert_eq!(recorded_failures(&path, &main_key), BTreeSet::new());
    }

    /// Planted fault, written another way: a `cd` into the worktree before the cargo words, and
    /// an old record line with no checkout, which matches none.
    #[test]
    fn a_cd_before_cargo_names_the_checkout() {
        let (root, main_key) = checkout("test-runs-cd");
        let worktree = root.join(".worktrees/feat-y");
        std::fs::create_dir_all(worktree.join("xtask")).unwrap();
        std::fs::write(worktree.join(".git"), "gitdir: elsewhere\n").unwrap();
        let command = format!(
            "cd {}/xtask && cargo test --locked 2>&1 | tail",
            worktree.display()
        );
        let bytes = payload(&root, &command, "test tests::moved ... FAILED\n");
        record_run(&root, &bytes, at(AFTER_SAMPLES));
        let path = record_path(&root);
        let mut text = std::fs::read_to_string(&path).unwrap();
        text.push_str("{\"failed\":[\"tests::old\"]}\n");
        std::fs::write(&path, text).unwrap();
        let worktree_key = checkout_key(&worktree).unwrap();
        assert_eq!(
            recorded_failures(&path, &worktree_key)
                .into_iter()
                .collect::<Vec<_>>(),
            ["tests::moved"]
        );
        assert_eq!(recorded_failures(&path, &main_key), BTreeSet::new());
    }

    /// A piped nextest run lost its `FAIL` lines; the checkout's fresh report still names the
    /// failed test, and a stale one names none.
    #[test]
    fn a_piped_nextest_run_reads_the_fresh_report() {
        let (root, key) = checkout("test-runs-report");
        let report = root.join(junit::REPORT);
        std::fs::create_dir_all(report.parent().unwrap()).unwrap();
        std::fs::write(
            &report,
            include_str!("../../tests/data/parsers/test-failing.xml"),
        )
        .unwrap();
        let bytes = payload(
            &root,
            "cargo nextest run --locked 2>&1 | tail -1",
            "Exit code 100\nerror: test run failed\n",
        );
        record_run(&root, &bytes, at(AFTER_SAMPLES + 3600));
        assert_eq!(
            recorded_failures(&record_path(&root), &key),
            BTreeSet::new()
        );
        record_run(&root, &bytes, at(AFTER_SAMPLES));
        assert_eq!(
            recorded_failures(&record_path(&root), &key)
                .into_iter()
                .collect::<Vec<_>>(),
            ["tests::adds"]
        );
    }

    #[test]
    fn only_a_nextest_run_reads_the_report() {
        assert!(is_nextest_run("cd x && cargo nextest run -p xtask"));
        assert!(!is_nextest_run("cargo test --locked"));
        assert!(!is_nextest_run("cargo nextest list"));
    }

    #[test]
    fn a_relative_cd_joins_the_cwd() {
        let (root, _) = checkout("test-runs-relative-cd");
        std::fs::create_dir_all(root.join(".worktrees/feat-z")).unwrap();
        assert_eq!(
            command_folder(&root, "(cd .worktrees/feat-z && cargo test)"),
            Some(root.join(".worktrees/feat-z"))
        );
        assert_eq!(command_folder(&root, "cargo test"), Some(root.clone()));
    }

    /// A `cd` the hook cannot resolve records nothing rather than file the run under the
    /// payload's checkout.
    #[test]
    fn an_unresolved_cd_records_nothing() {
        let (root, key) = checkout("test-runs-unresolved-cd");
        let failing = "test tests::lost ... FAILED\n";
        let bytes = payload(&root, "cd $WORKTREE && cargo test --locked", failing);
        let reply = record_run(&root, &bytes, at(AFTER_SAMPLES));
        assert_eq!(
            reply.err,
            ["test-runs: cannot tell which checkout ran the tests; nothing recorded"]
        );
        assert_eq!(
            recorded_failures(&record_path(&root), &key),
            BTreeSet::new()
        );
        let passing = payload(&root, "cd $WORKTREE && cargo test --locked", "ok\n");
        let quiet = record_run(&root, &passing, at(AFTER_SAMPLES));
        assert_eq!((quiet.out.len(), quiet.err.len()), (0, 0));
    }

    #[test]
    fn a_full_record_keeps_its_newer_half() {
        let root = fixture("test-runs-cap");
        let path = record_path(&root);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let line = format!("{{\"failed\":[\"{}\"]}}\n", "x".repeat(100));
        std::fs::write(&path, line.repeat(MAX_RECORD_BYTES / line.len() + 2)).unwrap();
        append(
            &path,
            &Run {
                checkout: "/r".to_owned(),
                failed: vec!["newest".to_owned()],
            },
        )
        .unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.len() < MAX_RECORD_BYTES / 2 + 2 * line.len(),
            "{}",
            text.len()
        );
        assert!(text.ends_with("{\"checkout\":\"/r\",\"failed\":[\"newest\"]}\n"));
    }

    #[test]
    fn bad_payload_prints_one_line() {
        let reply = test_runs(Path::new("/r"), b"{");
        assert_eq!(reply.err, ["test-runs: the payload is not a hook payload"]);
    }
}
