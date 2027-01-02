//! `cargo xtask blocked "<reason>"`: writes a blocked report (AGT-05, harness.md).
//!
//! The report is `.artifacts/blocked/<stamp>.md`, with a UTC stamp from [`clock::utc_stamp`].
//! A second report in the same second gets `-2`, then `-3`. It has four headings in this
//! order: the reason, the failing check, the conflicting spec line and the evidence. The
//! reason is folded to one line and each `#` in it is escaped, so it cannot add a heading. The
//! failing check lists the latest completed gate's FAIL and UNKNOWN rows in order. With no
//! gate archive, it reads individual step records. The agent fills in the last two
//! headings. The last line printed is the report path.
//!
//! The command also appends a `blocked` record to the ledger (`.harness/ledger/blocked.jsonl`,
//! design D-7). In a headless run (no terminal on stdin) it is the ask = deny path of design
//! D-6, and the first printed line says so.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use super::{Report, problem_line};
use crate::exit::{ExitCode, HarnessError};
use crate::record::{StepRecord, StepState};
use crate::verify::{GateRecord, failure, gate_record, logs};
use crate::{artifacts, clock, repo};

/// The usage line.
pub(super) const USAGE: &str = "usage: cargo xtask blocked \"<reason>\"";

/// The text of a heading the agent fills in.
const FILL: &str = "fill this in";

/// How many suffixes a report tries when its name is taken.
const TRIES: u32 = 100;

/// Writes a report for the current worktree at the real clock, and records it in the ledger
/// (design D-7). With no terminal on stdin the run is headless, where "ask" means deny (design
/// D-6): the report then says so. A ledger fault never changes the result.
pub(super) fn run(args: &[String]) -> Result<Report, HarnessError> {
    use std::io::IsTerminal as _;
    let root = repo::toplevel()?;
    let now = clock::now();
    let report = run_in(&root, args, now)?;
    let headless = !std::io::stdin().is_terminal();
    let reason = args
        .first()
        .map_or_else(String::new, |reason| one_line(reason));
    let mut entry =
        crate::ledger::Entry::new("blocked", "blocked", crate::ledger::Class::Blocked, now);
    entry.repo = crate::ledger::repo_name(&root);
    entry.session = crate::ledger::session_of(&std::env::vars_os().collect::<Vec<_>>());
    entry.summary = if headless {
        format!("headless (ask = deny): {reason}")
    } else {
        reason
    };
    // The ledger is a report: a write fault never changes the blocked report.
    let _ignored = crate::ledger::append(&crate::ledger::root_for(&root), &entry).is_ok();
    let mut messages = Vec::new();
    if headless {
        messages.push(crate::message::Message::Line(
            "blocked: headless run, so ask = deny; recorded in the ledger".to_owned(),
        ));
    }
    messages.extend(report.messages);
    Ok(Report {
        messages,
        code: report.code,
    })
}

/// Writes a report under `root`, named by `now` in Unix seconds.
fn run_in(root: &Path, args: &[String], now: u64) -> Result<Report, HarnessError> {
    let [reason] = args else {
        return Err(HarnessError::Usage(USAGE.to_owned()));
    };
    let reason = one_line(reason);
    if reason.is_empty() {
        return Err(HarnessError::Usage(USAGE.to_owned()));
    }
    let (failing, source) = failing_steps(root)?;
    let text = report_text(&reason, &failing, &source);
    let folder = artifacts::dir(root, "blocked")?;
    let path = write_new(&folder, &clock::utc_stamp(now), &text)?;
    Ok(Report::text(Vec::new(), ExitCode::Success).with_path(&path))
}

/// `reason` on one line, with each `#` escaped, so it stays inside its heading.
fn one_line(reason: &str) -> String {
    reason
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace('#', "\\#")
}

/// The report text.
fn report_text(reason: &str, failing: &[String], source: &str) -> String {
    let failing = if failing.is_empty() {
        "no failed step record\n".to_owned()
    } else {
        let items: Vec<String> = failing.iter().map(|line| format!("- {line}")).collect();
        format!("{}\n", items.join("\n"))
    };
    format!(
        "# Blocked report\n\n## Reason\n\n{reason}\n\n## Failing check\n\n{failing}\n\
         ## Conflicting spec line\n\n{FILL}\n\n## Evidence\n\n{source}{FILL}\n"
    )
}

/// Select the most recent completed gate. Report passes and interrupted runs have
/// no gate record. A broken record must never send the reader to an older result.
fn failing_steps(root: &Path) -> Result<(Vec<String>, String), HarnessError> {
    let parent = logs::verify_folder(root);
    let runs = match parent.symlink_metadata() {
        Err(error) if error.kind() == ErrorKind::NotFound => Vec::new(),
        Ok(meta) if meta.is_dir() => logs::run_folders(&parent)?,
        _ => return Ok((vec!["Gate archive unavailable.".to_owned()], String::new())),
    };
    if !runs.is_empty() {
        for run in runs.into_iter().rev() {
            let path = run.join(gate_record::FILE);
            let meta = path.symlink_metadata();
            if meta
                .as_ref()
                .is_err_and(|error| error.kind() == ErrorKind::NotFound)
            {
                continue;
            }
            // A passing partial run, such as the pre-commit hook's, left steps out, so the
            // run before it keeps the verdict (R-336).
            if GateRecord::read(&run)
                .ok()
                .flatten()
                .is_some_and(|gate| gate.code == 0 && gate.partial())
            {
                continue;
            }
            let relative = path.strip_prefix(root).unwrap_or(&path);
            let mut source = format!("Gate record: `{}`\n\n", relative.display());
            let lines = meta
                .ok()
                .filter(std::fs::Metadata::is_file)
                .and_then(|_| archived_failures(&run, &mut source))
                .unwrap_or_else(|| {
                    vec!["Failure details unavailable. Check the gate record and logs.".to_owned()]
                });
            return Ok((lines, source));
        }
        return Ok((
            vec!["No completed gate record is available.".to_owned()],
            String::new(),
        ));
    }
    let (mut warnings, mut lines) = record_lines(&logs::records_folder(root))?;
    mark_last(&mut lines);
    warnings.extend(lines);
    Ok((warnings, String::new()))
}

/// A successful run can have raw failures that became reports. The final rows
/// take precedence over those records. Never use text in a diagnostic as a path.
fn archived_failures(run: &Path, source: &mut String) -> Option<Vec<String>> {
    let gate = GateRecord::read(run).ok()??;
    if gate.code == 0 {
        return Some(Vec::new());
    }
    let path = run.join(failure::FILE);
    match path.symlink_metadata() {
        Err(error) if error.kind() == ErrorKind::NotFound => {
            // Older archives lack final states and order. List the raw observations
            // under evidence only. A raw failure may have become a report.
            let folder = run.join(logs::RECORDS);
            if folder.symlink_metadata().ok()?.is_dir() {
                let (warnings, lines) = record_lines(&folder).ok()?;
                if !lines.is_empty() || !warnings.is_empty() {
                    source.push_str(
                        "Raw step records. The final verdict for each step is unavailable.\n\n",
                    );
                    for line in warnings.into_iter().chain(lines) {
                        source.push_str("- ");
                        source.push_str(&line);
                        source.push('\n');
                    }
                    source.push('\n');
                }
            }
            return None;
        }
        Ok(meta) if meta.is_file() => {}
        _ => return None,
    }
    let failures: Vec<failure::Failure> =
        serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    let mut lines = Vec::new();
    for item in failures {
        let state = match item.state {
            StepState::Fail => "fail",
            StepState::Unknown => "unknown",
            StepState::Ok | StepState::Skipped => return None,
        };
        lines.push(one_line(&format!(
            "{} ({state}): {}",
            item.step, item.detail
        )));
    }
    mark_last(&mut lines);
    (!lines.is_empty()).then_some(lines)
}

fn mark_last(lines: &mut [String]) {
    if lines.len() > 1
        && let Some(last) = lines.last_mut()
    {
        last.push_str(" (the last failed record)");
    }
}

/// Return read errors separately from raw failures in file time order.
fn record_lines(folder: &Path) -> Result<(Vec<String>, Vec<String>), HarnessError> {
    let unreadable = |error: std::io::Error| HarnessError::Environment {
        what: format!("cannot read {}: {error}", folder.display()),
        install: "check that the step records are readable".to_owned(),
    };
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok((Vec::new(), Vec::new())),
        Err(error) => return Err(unreadable(error)),
    };
    let mut records = Vec::new();
    let mut bad = Vec::new();
    for entry in entries {
        let entry = entry.map_err(unreadable)?;
        let path = entry.path();
        if !entry.file_type().map_err(unreadable)?.is_file()
            || path.extension().is_none_or(|extension| extension != "json")
        {
            continue;
        }
        let name = path
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let text = std::fs::read_to_string(&path).map_err(unreadable)?;
        match StepRecord::from_json(&text) {
            Ok(record) => {
                let written = std::fs::metadata(&path)
                    .and_then(|meta| meta.modified())
                    .map_err(unreadable)?;
                records.push((written, record));
            }
            Err(error) => bad.push(format!("{name} (unreadable): not a step record: {error}")),
        }
    }
    records.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.step.cmp(&b.1.step)));
    bad.sort();
    let failures = records
        .iter()
        .filter_map(|(_, record)| failing_line(record))
        .map(|line| one_line(&line))
        .collect();
    Ok((bad.iter().map(|line| one_line(line)).collect(), failures))
}

fn failing_line(record: &StepRecord) -> Option<String> {
    let state = match record.state {
        StepState::Fail => "fail",
        StepState::Unknown => "unknown",
        StepState::Ok | StepState::Skipped => return None,
    };
    let first = record.findings.first().map_or_else(
        || "no finding".to_owned(),
        |finding| problem_line(&record.step, finding),
    );
    Some(format!("{} ({state}): {first}", record.step))
}

/// Writes `text` to `<stamp>.md` in `folder`, or to `<stamp>-<n>.md` when that is taken.
fn write_new(folder: &Path, stamp: &str, text: &str) -> Result<PathBuf, HarnessError> {
    let failed = |path: &Path, error: std::io::Error| HarnessError::Environment {
        what: format!("cannot write {}: {error}", path.display()),
        install: "check that the checkout folder is writable".to_owned(),
    };
    for attempt in 1..=TRIES {
        let name = if attempt == 1 {
            format!("{stamp}.md")
        } else {
            format!("{stamp}-{attempt}.md")
        };
        let path = folder.join(name);
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path);
        match file {
            Ok(mut file) => {
                use std::io::Write as _;
                file.write_all(text.as_bytes())
                    .map_err(|error| failed(&path, error))?;
                return Ok(path);
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(failed(&path, error)),
        }
    }
    Err(HarnessError::Environment {
        what: format!(
            "{TRIES} blocked reports named {stamp} exist in {}",
            folder.display()
        ),
        install: "remove the old reports under .artifacts/blocked/".to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;
    use crate::record::{Finding, StepRecord, StepState};

    const NOW: u64 = 1_795_000_000;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn the_report_path_keeps_tabs_and_command_names() {
        let fixture = Fixture::new("literal_report_path");
        let root = fixture.root().join("cargo xtask\tdemo");
        std::fs::create_dir(&root).unwrap();
        let report = run_in(&root, &args(&["disagreement"]), NOW).unwrap();
        let lines = report.lines();
        assert!(Path::new(lines.last().unwrap()).is_file(), "{lines:?}");
    }

    #[test]
    fn writes_report_then_exits_zero() {
        let fixture = Fixture::new("writes_report_then_exits_zero");
        let report = run_in(fixture.root(), &args(&["spec and test disagree"]), NOW).unwrap();
        assert_eq!(report.code, ExitCode::Success);
        let path = fixture
            .root()
            .join(".artifacts/blocked/20261118T110640Z.md");
        assert_eq!(report.lines().last(), Some(&path.display().to_string()));
        let text = std::fs::read_to_string(&path).unwrap();
        let headings: Vec<&str> = text
            .lines()
            .filter(|line| line.starts_with("## "))
            .collect();
        assert_eq!(
            headings,
            [
                "## Reason",
                "## Failing check",
                "## Conflicting spec line",
                "## Evidence"
            ]
        );
        let reason = text.split("## Reason\n\n").nth(1).unwrap();
        assert!(reason.starts_with("spec and test disagree\n"), "{text}");
        assert_eq!(text.matches(FILL).count(), 2, "{text}");
    }

    #[test]
    fn quotes_last_failing_step() {
        let fixture = Fixture::new("quotes_last_failing_step");
        let record = StepRecord {
            step: "layers".to_owned(),
            examined: 3,
            expected: None,
            unread: Vec::new(),
            state: StepState::Fail,
            findings: vec![Finding {
                promoted_warning: false,
                test_id: None,
                columns: None,
                qm: "QM-31".to_owned(),
                path: Some("crates/a/Cargo.toml".into()),
                line: Some(4),
                value: None,
                limit: None,
                message: "a depends on a higher layer".to_owned(),
                fix: "move the dependency down a layer".to_owned(),
            }],
        };
        fixture.write("target/quality/layers.json", &record.to_json().unwrap());
        fixture.write(
            "target/quality/fmt.json",
            "{\"step\":\"fmt\",\"examined\":1,\"state\":\"ok\",\"findings\":[]}",
        );
        let report = run_in(fixture.root(), &args(&["spec and test disagree"]), NOW).unwrap();
        let text = std::fs::read_to_string(report.lines().last().unwrap()).unwrap();
        let failing = text
            .split("## Failing check\n\n")
            .nth(1)
            .and_then(|rest| rest.split("\n## ").next())
            .unwrap();
        assert_eq!(
            failing.trim_end(),
            "- layers (fail): crates/a/Cargo.toml:4: layers: a depends on a higher layer; \
             move the dependency down a layer"
        );
    }

    fn section<'a>(text: &'a str, heading: &str) -> &'a str {
        text.split(&format!("{heading}\n\n"))
            .nth(1)
            .and_then(|rest| rest.split("\n## ").next())
            .unwrap()
            .trim_end()
    }

    fn gate(fixture: &Fixture, suffix: u8, code: u8) {
        fixture.write(
            &format!(".artifacts/verify/20261129T000000.000Z-{suffix}/gate.json"),
            &format!(
                r#"{{"tier":"fast","head":null,"clean":false,"code":{code},"lines":[],"steps":[],"staged":false}}"#
            ),
        );
    }

    #[test]
    fn an_interruption_between_renames_keeps_the_last_completed_failure() {
        use crate::snapshot;
        use crate::verify::plan::Tier;

        let fixture = Fixture::new("between_renames");
        let root = fixture.root();
        gate(&fixture, 2, 1);
        fixture.write(
            ".artifacts/verify/20261129T000000.000Z-2/failures.json",
            r#"[{"step":"build","state":"fail","detail":"missing input"}]"#,
        );
        let run = root.join(".artifacts/verify/20261129T000000.000Z-3");
        std::fs::create_dir(&run).unwrap();
        let success = GateRecord {
            tier: "fast".to_owned(),
            head: None,
            clean: false,
            code: 0,
            lines: Vec::new(),
            steps: Vec::new(),
            skip: Vec::new(),
            shard: None,
            staged: false,
            selection: None,
            advisory: None,
        };
        let check_previous = || {
            let (lines, source) = failing_steps(root).unwrap();
            assert_eq!(lines, ["build (fail): missing input"]);
            assert!(source.contains("20261129T000000.000Z-2"));
            assert_eq!(GateRecord::read(&run).unwrap(), None);
            assert_eq!(snapshot::read(root), None);
        };
        let current = snapshot::take(root).unwrap();
        let result = success.write_after(&run, || {
            snapshot::stage(root, Tier::Fast, &current)?;
            assert!(root.join(snapshot::FILE).is_file());
            check_previous();
            Err(HarnessError::Environment {
                what: "interrupted before gate rename".to_owned(),
                install: "retry".to_owned(),
            })
        });
        let error = result.unwrap_err();
        assert!(error.to_string().contains("interrupted before gate rename"));
        check_previous();
    }

    #[test]
    fn latest_completed_gate_wins_even_after_a_report_run() {
        let fixture = Fixture::new("latest_completed_gate");
        gate(&fixture, 2, 0);
        gate(&fixture, 10, 1);
        fixture.write(
            ".artifacts/verify/20261129T000000.000Z-10/failures.json",
            r#"[{"step":"zz","state":"fail","detail":"bad input"},
                 {"step":"aa","state":"unknown","detail":"no files\n## Reason"}]"#,
        );
        fixture.write(
            ".artifacts/verify/20261129T000000.000Z-11/timing.json",
            "{}",
        );
        fixture.write("target/quality/stale.json", "old");
        let report = run_in(fixture.root(), &args(&["stuck"]), NOW).unwrap();
        let text = std::fs::read_to_string(report.lines().last().unwrap()).unwrap();
        assert_eq!(
            section(&text, "## Failing check"),
            "- zz (fail): bad input\n- aa (unknown): no files \\#\\# Reason (the last failed record)"
        );
        assert!(section(&text, "## Evidence").contains("20261129T000000.000Z-10"));
        gate(&fixture, 12, 0);
        let clean = run_in(fixture.root(), &args(&["stuck"]), NOW).unwrap();
        let second = std::fs::read_to_string(clean.lines().last().unwrap()).unwrap();
        assert!(section(&second, "## Failing check").starts_with("no failed step"));
        assert!(!second.contains("bad input") && !second.contains("stale"));
    }

    /// R-336: a passing partial run, such as the pre-commit hook's, proves nothing about the
    /// steps it left out. The failing whole-tier run before it stays the verdict.
    #[test]
    fn a_passing_partial_run_does_not_hide_an_earlier_failure() {
        let fixture = Fixture::new("passing_partial_run");
        gate(&fixture, 2, 1);
        fixture.write(
            ".artifacts/verify/20261129T000000.000Z-2/failures.json",
            r#"[{"step":"test","state":"fail","detail":"bad sum"}]"#,
        );
        for (suffix, partial) in [
            (3, r#""selection":"pre-commit""#),
            (4, r#""skip":["test"]"#),
            (5, r#""shard":"1/2""#),
        ] {
            fixture.write(
                &format!(".artifacts/verify/20261129T000000.000Z-{suffix}/gate.json"),
                &format!(
                    r#"{{"tier":"fast","head":null,"clean":false,"code":0,"lines":[],"steps":[],"staged":true,{partial}}}"#
                ),
            );
        }
        fixture.write(
            ".artifacts/verify/20261129T000000.000Z-6/gate.json",
            r#"{"tier":"fast","head":null,"clean":false,"code":0,"lines":[],"steps":["fmt"],"staged":false}"#,
        );
        let report = run_in(fixture.root(), &args(&["stuck"]), NOW).unwrap();
        let text = std::fs::read_to_string(report.lines().last().unwrap()).unwrap();
        assert!(
            section(&text, "## Failing check").contains("- test (fail): bad sum"),
            "{text}"
        );
        assert!(section(&text, "## Evidence").contains("20261129T000000.000Z-2"));
    }

    #[test]
    fn missing_or_broken_failure_evidence_does_not_hide_the_blocker() {
        let fixture = Fixture::new("missing_failure_evidence");
        gate(&fixture, 2, 1);
        fixture.write("target/quality/stale.json", "old");
        for file in ["missing", "failures.json", "gate.json"] {
            fixture.write(
                &format!(".artifacts/verify/20261129T000000.000Z-2/{file}"),
                "bad",
            );
            let report = run_in(fixture.root(), &args(&["stuck"]), NOW).unwrap();
            let text = std::fs::read_to_string(report.lines().last().unwrap()).unwrap();
            assert!(
                section(&text, "## Failing check").contains("unavailable"),
                "{text}"
            );
            assert!(!text.contains("stale"), "{text}");
        }
    }

    #[test]
    fn unreadable_records_are_never_marked_as_the_last_failure() {
        let fixture = Fixture::new("multiple_unreadable");
        fixture.write("target/quality/one.json", "bad");
        fixture.write("target/quality/two.json", "bad");
        let report = run_in(fixture.root(), &args(&["stuck"]), NOW).unwrap();
        let text = std::fs::read_to_string(report.lines().last().unwrap()).unwrap();
        assert_eq!(text.matches("(unreadable)").count(), 2);
        assert!(!text.contains("last failed record"), "{text}");
    }

    #[test]
    fn old_archives_do_not_claim_that_copy_order_is_run_order() {
        let fixture = Fixture::new("old_archive");
        gate(&fixture, 2, 1);
        for id in ["zz", "aa"] {
            fixture.write(
                &format!(".artifacts/verify/20261129T000000.000Z-2/quality/{id}.json"),
                &format!(r#"{{"step":"{id}","examined":1,"state":"fail","findings":[]}}"#),
            );
        }
        let report = run_in(fixture.root(), &args(&["stuck"]), NOW).unwrap();
        let text = std::fs::read_to_string(report.lines().last().unwrap()).unwrap();
        assert!(text.contains("zz (fail)") && text.contains("aa (fail)"));
        assert!(!text.contains("last failed record"), "{text}");
    }

    #[test]
    fn unfinished_runs_and_raw_records_cannot_decide_the_final_verdict() {
        let fixture = Fixture::new("raw_reports");
        let archive = ".artifacts/verify/20261129T000000.000Z-2";
        let record = r#"{"step":"lint","examined":1,"state":"fail","findings":[]}"#;
        fixture.write("target/quality/lint.json", record);
        fixture.write(&format!("{archive}/quality/lint.json"), record);
        let first = run_in(fixture.root(), &args(&["stuck"]), NOW).unwrap();
        let incomplete = std::fs::read_to_string(first.lines().last().unwrap()).unwrap();
        assert!(
            !section(&incomplete, "## Failing check").contains("lint (fail)"),
            "{incomplete}"
        );
        fixture.write(
            &format!("{archive}/gate.json"),
            r#"{"tier":"fast","head":null,"clean":false,"code":1,"lines":["REPORT    lint: 1 finding","UNKNOWN   code: no checks"],"steps":[],"staged":false}"#,
        );
        let report = run_in(fixture.root(), &args(&["stuck"]), NOW).unwrap();
        let text = std::fs::read_to_string(report.lines().last().unwrap()).unwrap();
        assert!(
            !section(&text, "## Failing check").contains("lint (fail)"),
            "{text}"
        );
        assert!(
            section(&text, "## Evidence").contains("lint (fail)"),
            "{text}"
        );
    }

    #[test]
    fn reason_cannot_add_a_heading() {
        let fixture = Fixture::new("reason_cannot_add_a_heading");
        let reason = "spec wrong\n## Evidence\n\nfake";
        let report = run_in(fixture.root(), &args(&[reason]), NOW).unwrap();
        let text = std::fs::read_to_string(report.lines().last().unwrap()).unwrap();
        assert_eq!(text.matches("## ").count(), 4, "{text}");
        assert_eq!(
            section(&text, "## Reason"),
            "spec wrong \\#\\# Evidence fake"
        );
        let heading = run_in(fixture.root(), &args(&["## Evidence"]), NOW).unwrap();
        let second = std::fs::read_to_string(heading.lines().last().unwrap()).unwrap();
        assert_eq!(second.matches("## ").count(), 4, "{second}");
        assert_eq!(section(&second, "## Reason"), "\\#\\# Evidence");
    }

    #[test]
    fn unreadable_record_is_listed() {
        let fixture = Fixture::new("unreadable_record_is_listed");
        fixture.write("target/quality/layers.json", "not json");
        let report = run_in(fixture.root(), &args(&["stuck"]), NOW).unwrap();
        let text = std::fs::read_to_string(report.lines().last().unwrap()).unwrap();
        assert!(
            section(&text, "## Failing check")
                .starts_with("- layers.json (unreadable): not a step record: "),
            "{text}"
        );
    }

    #[test]
    fn last_written_failure_comes_last() {
        let fixture = Fixture::new("last_written_failure_comes_last");
        let failed = |step: &str| {
            format!("{{\"step\":\"{step}\",\"examined\":1,\"state\":\"fail\",\"findings\":[]}}")
        };
        fixture.write("target/quality/aa.json", &failed("aa"));
        fixture.write("target/quality/zz.json", &failed("zz"));
        let stamp = |name: &str, seconds: u64| {
            let file = std::fs::File::options()
                .write(true)
                .open(fixture.root().join("target/quality").join(name))
                .unwrap();
            file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds))
                .unwrap();
        };
        stamp("zz.json", 100);
        stamp("aa.json", 200);
        let report = run_in(fixture.root(), &args(&["stuck"]), NOW).unwrap();
        let text = std::fs::read_to_string(report.lines().last().unwrap()).unwrap();
        assert_eq!(
            section(&text, "## Failing check"),
            "- zz (fail): no finding\n- aa (fail): no finding (the last failed record)"
        );
    }

    #[test]
    fn empty_reason_exits_two() {
        let fixture = Fixture::new("empty_reason_exits_two");
        let error = run_in(fixture.root(), &args(&[""]), NOW).unwrap_err();
        assert_eq!(error.exit_code(), ExitCode::Usage);
        assert_eq!(error.to_string(), USAGE);
        assert!(!fixture.root().join(".artifacts").exists());
    }

    #[test]
    fn two_reports_in_one_second_do_not_collide() {
        let fixture = Fixture::new("two_reports_in_one_second_do_not_collide");
        let first = run_in(fixture.root(), &args(&["one"]), NOW).unwrap();
        let second = run_in(fixture.root(), &args(&["two"]), NOW).unwrap();
        let folder = fixture.root().join(".artifacts/blocked");
        assert_eq!(std::fs::read_dir(folder).unwrap().count(), 2);
        assert!(
            first
                .lines()
                .last()
                .unwrap()
                .ends_with("20261118T110640Z.md")
        );
        assert!(
            second.lines().last().unwrap().ends_with("-2.md"),
            "{second:?}"
        );
    }
}
