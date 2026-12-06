//! `cargo xtask blocked "<reason>"`: writes a blocked report (AGT-05, harness.md section 4.8).
//!
//! The report is `.artifacts/blocked/<stamp>.md`, with a UTC stamp from [`clock::utc_stamp`].
//! A second report in the same second gets `-2`, then `-3`. It has four headings in this
//! order: the reason, the failing check, the conflicting spec line and the evidence. The
//! reason is folded to one line and each `#` in it is escaped, so it cannot add a heading. The
//! failing check lists each failed or unknown record of `target/quality/` with its first
//! finding, oldest write first, so the last item is the last failed record. A `.json` file
//! that is not a step record is listed as unreadable. The agent fills in the last two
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
use crate::{artifacts, clock, repo};

/// The usage line.
const USAGE: &str = "usage: cargo xtask blocked \"<reason>\"";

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
    let mut lines = Vec::new();
    if headless {
        lines.push("blocked: headless run, so ask = deny; recorded in the ledger".to_owned());
    }
    lines.extend(report.lines);
    Ok(Report {
        lines,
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
    let text = report_text(&reason, &failing_steps(root)?);
    let folder = artifacts::dir(root, "blocked")?;
    let path = write_new(&folder, &clock::utc_stamp(now), &text)?;
    Ok(Report {
        lines: vec![path.display().to_string()],
        code: ExitCode::Success,
    })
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
fn report_text(reason: &str, failing: &[String]) -> String {
    let failing = if failing.is_empty() {
        "no failed step record in target/quality/\n".to_owned()
    } else {
        let items: Vec<String> = failing.iter().map(|line| format!("- {line}")).collect();
        format!("{}\n", items.join("\n"))
    };
    format!(
        "# Blocked report\n\n## Reason\n\n{reason}\n\n## Failing check\n\n{failing}\n\
         ## Conflicting spec line\n\n{FILL}\n\n## Evidence\n\n{FILL}\n"
    )
}

/// One line per failed or unknown record in `target/quality/`, oldest write first, then by
/// step name: the step, its state and its first finding. The last one is marked as the last
/// failed record. A `.json` file that is not a step record gives an unreadable line.
fn failing_steps(root: &Path) -> Result<Vec<String>, HarnessError> {
    let folder = crate::verify::logs::records_folder(root);
    let unreadable = |error: std::io::Error| HarnessError::Environment {
        what: format!("cannot read {}: {error}", folder.display()),
        install: "check that target/quality/ is readable".to_owned(),
    };
    let entries = match std::fs::read_dir(&folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(unreadable(error)),
    };
    let mut records = Vec::new();
    let mut bad = Vec::new();
    for entry in entries {
        let path = entry.map_err(unreadable)?.path();
        if path.extension().is_none_or(|extension| extension != "json") {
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
    let mut lines: Vec<String> = records
        .iter()
        .filter_map(|(_, record)| failing_line(record))
        .collect();
    if lines.len() > 1
        && let Some(last) = lines.last_mut()
    {
        last.push_str(" (the last failed record)");
    }
    bad.extend(lines);
    Ok(bad)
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
    fn writes_report_then_exits_zero() {
        let fixture = Fixture::new("writes_report_then_exits_zero");
        let report = run_in(fixture.root(), &args(&["spec and test disagree"]), NOW).unwrap();
        assert_eq!(report.code, ExitCode::Success);
        let path = fixture
            .root()
            .join(".artifacts/blocked/20261118T110640Z.md");
        assert_eq!(report.lines.last(), Some(&path.display().to_string()));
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
            state: StepState::Fail,
            findings: vec![Finding {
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
        let text = std::fs::read_to_string(report.lines.last().unwrap()).unwrap();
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

    #[test]
    fn reason_cannot_add_a_heading() {
        let fixture = Fixture::new("reason_cannot_add_a_heading");
        let reason = "spec wrong\n## Evidence\n\nfake";
        let report = run_in(fixture.root(), &args(&[reason]), NOW).unwrap();
        let text = std::fs::read_to_string(report.lines.last().unwrap()).unwrap();
        assert_eq!(text.matches("## ").count(), 4, "{text}");
        assert_eq!(
            section(&text, "## Reason"),
            "spec wrong \\#\\# Evidence fake"
        );
        let heading = run_in(fixture.root(), &args(&["## Evidence"]), NOW).unwrap();
        let second = std::fs::read_to_string(heading.lines.last().unwrap()).unwrap();
        assert_eq!(second.matches("## ").count(), 4, "{second}");
        assert_eq!(section(&second, "## Reason"), "\\#\\# Evidence");
    }

    #[test]
    fn unreadable_record_is_listed() {
        let fixture = Fixture::new("unreadable_record_is_listed");
        fixture.write("target/quality/layers.json", "not json");
        let report = run_in(fixture.root(), &args(&["stuck"]), NOW).unwrap();
        let text = std::fs::read_to_string(report.lines.last().unwrap()).unwrap();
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
        let text = std::fs::read_to_string(report.lines.last().unwrap()).unwrap();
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
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2);
        assert!(first.lines.last().unwrap().ends_with("20261118T110640Z.md"));
        assert!(
            second.lines.last().unwrap().ends_with("-2.md"),
            "{second:?}"
        );
    }
}
