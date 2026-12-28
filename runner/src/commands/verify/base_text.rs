//! One text for the two passes of a CI pull request: what the checks of the default branch found,
//! and what the branch's own checks found.

use std::path::Path;
use std::time::Duration;

use super::Options;
use super::outcome::Outcome;
use super::text::{self, add_again};
use crate::config::quality::{QualityFile, Stage};
use crate::exit::{ExitCode, HarnessError};
use crate::message::{Block, Level, Problem, RunText, stopped};
use crate::record::{Finding, StepRecord, StepState};
use crate::verify::logs;
use crate::verify::render::{problem_of, result_of, stage_of};

/// How many lines of the first pass a message quotes when its records do not say what failed.
const QUOTED: usize = 15;

/// What the merge-base run left behind.
#[derive(Debug)]
pub(super) struct BaseRun {
    pub(super) code: ExitCode,
    /// The steps that it was asked for.
    pub(super) steps: Vec<String>,
    /// The folder of their records.
    pub(super) records: std::path::PathBuf,
    /// Its whole output. An older runner can have written it, so nothing reads a meaning from it.
    pub(super) output: String,
    /// The file that has the output, relative to the repository.
    pub(super) log: Option<String>,
}

/// Puts what the merge-base run found before the result of the branch pass. `target` is the branch
/// that the checks come from. The exit code is the worse of the two, so neither hides the other.
pub(super) fn joined(
    root: &Path,
    (base, target): (&BaseRun, &str),
    branch: Result<Outcome, HarnessError>,
    (options, wall): (&Options, Duration),
) -> Outcome {
    let branch = branch.unwrap_or_else(|error| Outcome {
        text: stopped(&error, Some(root)),
        code: error.exit_code(),
    });
    // A failure counts more than a tool that is missing.
    let is_failed = base.code == ExitCode::Failed && branch.text.verdict.has_missing_tools;
    let code = if is_failed {
        base.code
    } else {
        super::base_run::worse(base.code, branch.code)
    };
    let mut text = base_text(root, base, target);
    let own = branch.text;
    text.blocks.extend(own.blocks);
    text.blocks
        .sort_by_key(|block| block.level == Level::Warning);
    text.verdict.failed.extend(own.verdict.failed);
    text.verdict.warned.extend(own.verdict.warned);
    text.verdict.passed += own.verdict.passed;
    let mut text = RunText {
        blocks: text.blocks,
        verdict: crate::message::Verdict {
            failed: text.verdict.failed,
            warned: text.verdict.warned,
            passed: text.verdict.passed,
            wall,
            ..own.verdict
        },
        ..own
    };
    if text.verdict.warned.len() > 1 {
        text.warned_at = None;
    }
    add_again(&mut text, options);
    Outcome { text, code }
}

/// The problems and the counts of the merge-base run.
fn base_text(root: &Path, base: &BaseRun, target: &str) -> RunText {
    let mut text = RunText::default();
    let found = format!("found by the checks of `{target}`");
    // Records of another run could be there when this one stopped early.
    let is_judged = matches!(base.code, ExitCode::Success | ExitCode::Failed);
    let quality = QualityFile::load(root).ok();
    for id in base.steps.iter().filter(|_| is_judged) {
        let Some(record) = read(&base.records, id) else {
            continue;
        };
        let gates = |one: &&Finding| {
            let stage = quality.as_ref().and_then(|all| stage_of(all, id, &one.qm));
            stage != Some(Stage::Report)
        };
        let all: Vec<&Finding> = record.findings.iter().collect();
        let (level, findings) = match record.state {
            StepState::Fail | StepState::Unknown => {
                let gating: Vec<&Finding> = all.iter().copied().filter(gates).collect();
                let none = gating.is_empty();
                (Level::Error, if none { all } else { gating })
            }
            StepState::Ok => (Level::Warning, all),
            StepState::Skipped => continue,
        };
        text.verdict.passed += usize::from(level == Level::Warning);
        if findings.is_empty() && level == Level::Warning {
            continue;
        }
        let mut result = result_of(&findings, record.examined);
        let mut problems: Vec<Problem> = findings.iter().map(|one| problem_of(id, one)).collect();
        if problems.is_empty() {
            "no result".clone_into(&mut result);
            problems.push(quote(Problem::new(id, "no result"), base));
        }
        let own = &mut text.verdict;
        let list = if level == Level::Error {
            &mut own.failed
        } else {
            &mut own.warned
        };
        list.push((id.clone(), result));
        text.blocks.push(Block {
            level,
            problems,
            notes: vec![found.clone()],
            ..Block::default()
        });
    }
    if base.code != ExitCode::Success && text.verdict.failed.is_empty() {
        let name = format!("{} `{target}`", text::OTHER_CHECKS);
        let end = format!("exit code {}", base.code as u8);
        let fact = format!("{name} ended with {end}");
        let problem = Problem {
            check: None,
            ..quote(Problem::new("", fact), base)
        };
        text.blocks.push(Block::error(vec![problem]));
        text.verdict.failed.push((name, end));
    }
    text
}

fn quote(mut problem: Problem, base: &BaseRun) -> Problem {
    problem.quote = logs::last_lines(&base.output, QUOTED);
    problem.notes = base
        .log
        .iter()
        .map(|log| format!("full log: {log}"))
        .collect();
    problem
}

fn read(folder: &Path, id: &str) -> Option<StepRecord> {
    let text = std::fs::read_to_string(folder.join(format!("{id}.json"))).ok()?;
    StepRecord::from_json(&text).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::verify::parse_options;
    use crate::fixture::Fixture;
    use crate::message::Verdict;
    use crate::message::tests::{assert_golden, golden};

    const LINKS: &str = r#"{"step":"links","examined":9,"wall_ms":1,"state":"STATE","findings":[
        {"qm":"QM-01","path":"README.md","line":23,"value":null,"limit":null,
         "message":"the link target `docs/nothing.md` does not exist",
         "fix":"correct the path, or remove the link"}]}"#;

    /// Both passes of a pull request, with `records` of the first one.
    fn both(name: &str, code: ExitCode, records: &[(&str, &str)]) -> (Outcome, String) {
        let fixture = Fixture::new(name);
        for (id, text) in records {
            fixture.write(&format!("target/quality/{id}.json"), text);
        }
        let base = BaseRun {
            code,
            steps: vec!["commits".to_owned(), "links".to_owned()],
            records: fixture.root().join("target/quality"),
            output: "FAIL      links: 1 failing findings\n::error::x\n".to_owned(),
            log: Some("target/merge-base.log".to_owned()),
        };
        let problem = Problem::new("fmt", "the file is not formatted").help("run `cargo fmt`");
        let branch = Outcome {
            text: RunText {
                blocks: vec![Block::error(vec![problem])],
                verdict: Verdict {
                    failed: vec![("fmt".to_owned(), "1 finding".to_owned())],
                    passed: 4,
                    ..Verdict::default()
                },
                ..RunText::default()
            },
            code: ExitCode::Failed,
        };
        let words = ["fast".to_owned(), "--ci".to_owned()];
        let whole = (
            &parse_options(&words).unwrap(),
            Duration::from_millis(61_300),
        );
        let done = joined(fixture.root(), (&base, "main"), Ok(branch), whole);
        let text = golden(&done.text.lines(), done.code);
        (done, text)
    }

    #[test]
    fn both_passes_of_a_pull_request_have_one_last_line() {
        let records = [
            ("links", &*LINKS.replace("STATE", "fail")),
            (
                "commits",
                r#"{"step":"commits","examined":2,"wall_ms":1,"state":"ok","findings":[]}"#,
            ),
        ];
        let (done, text) = both("base_text_records", ExitCode::Failed, &records);
        assert_eq!(done.code, ExitCode::Failed);
        assert_golden("two-passes", &text);
    }

    /// An older program can fail without a record that says why. Its text then stands behind a mark.
    #[test]
    fn a_first_pass_without_a_reason_is_quoted_and_fails() {
        let (done, text) = both("base_text_quote", ExitCode::Environment, &[]);
        assert_eq!(done.code, ExitCode::Environment);
        assert!(text.contains("\n  | ::error::x\n"), "{text}");
        assert!(
            text.contains("\n  = note: full log: target/merge-base.log\n"),
            "{text}"
        );
        let last = done.text.verdict.line();
        assert!(
            last.starts_with(
                "error: verify failed: the checks of `main` (exit code 4), fmt (1 finding); "
            ),
            "{last}"
        );
    }

    #[test]
    fn a_failure_of_the_first_pass_counts_more_than_a_missing_tool() {
        let fixture = Fixture::new("base_text_missing_tool");
        let base = BaseRun {
            code: ExitCode::Failed,
            steps: Vec::new(),
            records: fixture.root().join("target/quality"),
            output: String::new(),
            log: None,
        };
        let branch = Outcome {
            text: RunText {
                verdict: Verdict {
                    not_run: vec!["lint".to_owned()],
                    has_missing_tools: true,
                    ..Verdict::default()
                },
                ..RunText::default()
            },
            code: ExitCode::Environment,
        };
        let options = parse_options(&["fast".to_owned(), "--ci".to_owned()]).unwrap();
        let whole = (&options, Duration::ZERO);
        let done = joined(fixture.root(), (&base, "main"), Ok(branch), whole);
        assert_eq!(done.code, ExitCode::Failed);
    }

    /// A finding that does not block in the first pass stays visible after a pass.
    #[test]
    fn a_warning_of_the_first_pass_is_named() {
        let records = [("links", &*LINKS.replace("STATE", "ok"))];
        let (done, _) = both("base_text_warning", ExitCode::Success, &records);
        let warned = [("links".to_owned(), "1 finding".to_owned())];
        assert_eq!(done.text.verdict.warned, warned);
        assert_eq!(done.text.verdict.passed, 5);
    }
}
