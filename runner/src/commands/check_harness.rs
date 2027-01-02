//! `cargo xtask check-harness` and `cargo xtask check <id>` (harness.md).
//!
//! Both use the same problem blocks as verification. The last line stays
//! `harness: ok` or `harness: N problems`.

use crate::checks::{self, CHECKS, CheckContext, CheckEntry, ReadingCell};
use crate::commands::Report;
use crate::config::gates::GatesFile;
use crate::config::project::Project;
use crate::exit::{ExitCode, HarnessError};
use crate::message::{Block, Level, Message};
use crate::profile::clean;
use crate::record::Finding;
use crate::{git, repo};

/// The usage line of `check`.
const CHECK_USAGE: &str = "usage: cargo xtask check <id>";

/// Runs every registered check with `harness = true`.
pub(super) fn run_harness(args: &[String]) -> Result<Report, HarnessError> {
    if let Some(arg) = args.first() {
        let arg = crate::message::plain(arg);
        return Err(HarnessError::Usage(format!(
            "check-harness takes no arguments, got `{arg}`\nusage: cargo xtask check-harness"
        )));
    }
    let mut report = with_context(|context| run_harness_with(CHECKS, context))?;
    // CI runs each tier alone and accepts such a file, so this is no problem of the harness.
    let gates = GatesFile::load(&repo::toplevel()?)?;
    if let Err(clash) = crate::commands::verify::one::check_ids(&gates) {
        let verdict = report.messages.pop();
        report
            .messages
            .push(Message::Line(format!("note: {clash}")));
        report.messages.extend(verdict);
    }
    Ok(report)
}

/// Runs the one registered check named by the argument.
pub(super) fn run_check(args: &[String]) -> Result<Report, HarnessError> {
    let entry = select(CHECKS, args)?;
    with_context(|context| run_entries(&[entry], context))
}

/// Builds the context of the current checkout and runs `body` on it. It loads
/// `harness/gates.toml` for the default branch, so a broken gates file exits 3.
fn with_context(
    body: impl FnOnce(&CheckContext<'_>) -> Result<Report, HarnessError>,
) -> Result<Report, HarnessError> {
    let root = repo::toplevel()?;
    let gates = GatesFile::load(&root)?;
    crate::config::quality::QualityFile::load(&root)?.check_report_steps(&gates)?;
    let project = Project::load(&root)?;
    let (merge_base, changed) = if crate::vcs::is_git(&root, &project) {
        // As `verify` does. A branch that names itself would be its own merge base.
        let configured = || {
            let named = project.workspace.default_branch.clone();
            named.unwrap_or(gates.default_branch)
        };
        // After a rename of the default branch, `origin/HEAD` can name one that is gone.
        let trusted = git::origin_head(&root)?.filter(|name| git::branch_exists(&root, name));
        let default = trusted.unwrap_or_else(configured);
        let merge_base = git::merge_base(&root, &default)?;
        let changed = git::changed_files(&root, merge_base.as_deref(), git::Changes::WorkingTree)?;
        (merge_base, changed)
    } else {
        (None, crate::snapshot::change_set(&root)?.0)
    };
    let policy = Project::load_trusted(&root, merge_base.as_deref(), &project)?;
    let reading = ReadingCell::without_rows(&root);
    body(&CheckContext {
        reading: Some(&reading),
        root: &root,
        merge_base: merge_base.as_deref(),
        staged: false,
        ci: false,
        changed_files: &changed,
        packages: &[],
        approval: None,
        place: crate::verify::plan::Place::Local,
        project: &project,
        policy: &policy,
    })
}

/// Runs every entry of `registry` with `harness = true`.
fn run_harness_with(
    registry: &[CheckEntry],
    context: &CheckContext<'_>,
) -> Result<Report, HarnessError> {
    let entries: Vec<&CheckEntry> = registry.iter().filter(|entry| entry.harness).collect();
    run_entries(&entries, context)
}

/// The entry named by the one argument of `check`.
fn select<'a>(registry: &'a [CheckEntry], args: &[String]) -> Result<&'a CheckEntry, HarnessError> {
    let [id] = args else {
        return Err(HarnessError::Usage(CHECK_USAGE.to_owned()));
    };
    checks::find(registry, id).ok_or_else(|| {
        let known = registry.iter().map(|entry| entry.id);
        let mut hints = Vec::new();
        if let Some(near) = crate::message::near(id, known) {
            hints.push(format!(
                "a check with a similar name exists: `cargo xtask check {near}`"
            ));
        }
        hints.push("see the built-in checks: `cargo xtask check --help`".to_owned());
        HarnessError::Usage(crate::message::wrong_command(
            &format!("no such check: `{id}`"),
            &hints,
        ))
    })
}

/// Runs `entries` in order and renders their findings. A check that needs a merge base is
/// skipped when there is none. The first error stops the run.
pub(crate) fn run_entries(
    entries: &[&CheckEntry],
    context: &CheckContext<'_>,
) -> Result<Report, HarnessError> {
    let mut messages = Vec::new();
    let mut problems = 0_usize;
    for entry in entries {
        if entry.needs_merge_base && context.merge_base.is_none() {
            messages.push(Message::Line(format!(
                "note: did not run: {} (nothing to compare with)",
                entry.id
            )));
            continue;
        }
        let output = (entry.run)(context, &mut checks::CheckRun::default())?;
        if let Some(reason) = &output.skipped {
            messages.push(Message::Line(format!(
                "note: did not run: {} ({reason})",
                entry.id
            )));
        }
        if !output.findings.is_empty() {
            let found = output
                .findings
                .iter()
                .map(|finding| crate::verify::render::problem_of(entry.id, finding))
                .collect();
            let mut block = Block::error(found);
            if entry.id == checks::commits::ID {
                block.level = Level::Warning;
            } else {
                problems += block.problems.len();
            }
            messages.push(Message::Check(Box::new(block)));
        }
    }
    let code = if problems == 0 {
        messages.push(Message::Line("harness: ok".to_owned()));
        ExitCode::Success
    } else {
        messages.push(Message::Line(format!(
            "harness: {}",
            crate::message::count(problems, "problem")
        )));
        ExitCode::Failed
    };
    Ok(Report { messages, code })
}

/// One problem as `path:line: check-id: message; fix`. A finding with no line drops `:line`,
/// and one with no path starts at the check ID.
pub(crate) fn problem_line(id: &str, finding: &Finding) -> String {
    let name = |path: &std::path::Path| path.to_string_lossy().into_owned();
    let place = match (&finding.path, finding.line) {
        (Some(path), Some(line)) => format!("{}:{line}: ", name(path)),
        (Some(path), None) => format!("{}: ", name(path)),
        (None, _) => String::new(),
    };
    // The message and the fix can hold a file name too.
    clean(&format!(
        "{place}{id}: {}; {}",
        finding.message, finding.fix
    ))
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::checks::{CheckContext, CheckEntry, CheckOutput};
    use crate::record::Finding;

    fn finding(path: Option<&str>, line: Option<u32>) -> Finding {
        Finding {
            promoted_warning: false,
            test_id: None,
            columns: None,
            qm: "QM-96".to_owned(),
            path: path.map(PathBuf::from),
            line,
            value: None,
            limit: None,
            message: "bad thing".to_owned(),
            fix: "do this".to_owned(),
        }
    }

    /// The fix of a check can name the file once more.
    #[test]
    fn a_line_break_in_a_file_name_starts_no_line_anywhere() {
        let mut one = finding(Some("src/a\n::error::x.py"), Some(1));
        one.fix = "add `Not-a-secret: src/a\n::error::x.py <why>`".to_owned();
        let line = problem_line("secrets", &one);
        assert!(!line.contains('\n'), "{line}");
        assert_eq!(line.matches("src/a?::error::x.py").count(), 2, "{line}");
    }

    #[test]
    fn a_file_name_starts_no_line_of_its_own() {
        let line = problem_line("links", &finding(Some("x\n::error::pwn.md"), Some(3)));
        assert_eq!(line, "x?::error::pwn.md:3: links: bad thing; do this");
    }

    #[expect(clippy::unnecessary_wraps, reason = "a CheckFn returns a Result")]
    fn passing(
        _: &CheckContext<'_>,
        _: &mut crate::checks::CheckRun,
    ) -> Result<CheckOutput, HarnessError> {
        Ok(CheckOutput {
            examined: 1,
            findings: Vec::new(),
            ..CheckOutput::default()
        })
    }

    #[expect(clippy::unnecessary_wraps, reason = "a CheckFn returns a Result")]
    fn failing(
        _: &CheckContext<'_>,
        _: &mut crate::checks::CheckRun,
    ) -> Result<CheckOutput, HarnessError> {
        Ok(CheckOutput {
            examined: 2,
            findings: vec![finding(Some("a.md"), Some(3)), finding(None, None)],
            ..CheckOutput::default()
        })
    }

    fn broken(
        _: &CheckContext<'_>,
        _: &mut crate::checks::CheckRun,
    ) -> Result<CheckOutput, HarnessError> {
        Err(HarnessError::Config {
            path: PathBuf::from("harness/gates.toml"),
            line: None,
            message: "broken".to_owned(),
        })
    }

    fn entry(id: &'static str, run: crate::checks::CheckFn) -> CheckEntry {
        CheckEntry {
            id,
            run,
            harness: true,
            needs_merge_base: false,
        }
    }

    fn context() -> CheckContext<'static> {
        CheckContext {
            reading: None,
            root: Path::new("."),
            merge_base: None,
            staged: false,
            ci: false,
            changed_files: &[],
            packages: &[],
            approval: None,
            place: crate::verify::plan::Place::Local,
            project: &crate::config::project::DEFAULTS,
            policy: &crate::config::project::DEFAULTS,
        }
    }

    #[test]
    fn a_direct_check_reports_the_problem_place_and_help() {
        let registry = [entry("pass", passing), entry("demo", failing)];
        let report = run_harness_with(&registry, &context()).unwrap();
        assert_eq!(report.code, ExitCode::Failed);
        assert_eq!(
            report.lines().join("\n") + "\n",
            include_str!("../../tests/data/output/check.txt")
        );
    }

    #[test]
    fn last_line_ok() {
        let registry = [entry("pass", passing)];
        let report = run_harness_with(&registry, &context()).unwrap();
        assert_eq!(
            report.lines().last().map(String::as_str),
            Some("harness: ok")
        );
        assert_eq!(report.code, ExitCode::Success);
    }

    #[test]
    fn last_line_counts_problems() {
        let registry = [entry("pass", passing), entry("demo", failing)];
        let report = run_harness_with(&registry, &context()).unwrap();
        assert_eq!(
            report.lines().last().map(String::as_str),
            Some("harness: 2 problems")
        );
        assert_eq!(report.code, ExitCode::Failed);
    }

    #[test]
    fn unknown_check_id_is_usage() {
        let registry = [entry("pass", passing), entry("demo", failing)];
        let error = select(&registry, &["nope".to_owned()]).unwrap_err();
        assert_eq!(error.exit_code(), ExitCode::Usage);
        assert!(error.to_string().contains("nope"));
        let close = select(&registry, &["dmeo".to_owned()]).unwrap_err();
        assert!(
            close.to_string().contains("`cargo xtask check demo`"),
            "{close}"
        );
    }

    #[test]
    fn config_error_is_exit_three() {
        let registry = [entry("pass", passing), entry("broken", broken)];
        let error = run_harness_with(&registry, &context()).unwrap_err();
        assert_eq!(error.exit_code(), ExitCode::Config);
    }

    #[test]
    fn check_runs_one_entry_even_outside_check_harness() {
        let mut demo = entry("demo", failing);
        demo.harness = false;
        let registry = [entry("pass", passing), demo];
        assert_eq!(
            run_harness_with(&registry, &context()).unwrap().code,
            ExitCode::Success
        );
        let chosen = select(&registry, &["demo".to_owned()]).unwrap();
        let report = run_entries(&[chosen], &context()).unwrap();
        assert_eq!(report.code, ExitCode::Failed);
    }

    #[test]
    fn merge_base_check_is_skipped_without_one() {
        let mut demo = entry("demo", failing);
        demo.needs_merge_base = true;
        let report = run_entries(&[&demo], &context()).unwrap();
        assert_eq!(
            report.lines(),
            [
                "note: did not run: demo (nothing to compare with)",
                "harness: ok"
            ]
        );
    }

    #[test]
    fn check_needs_exactly_one_id() {
        let registry = [entry("pass", passing)];
        assert_eq!(
            select(&registry, &[]).unwrap_err().exit_code(),
            ExitCode::Usage
        );
        let two = ["pass".to_owned(), "pass".to_owned()];
        assert_eq!(
            select(&registry, &two).unwrap_err().exit_code(),
            ExitCode::Usage
        );
    }
}
