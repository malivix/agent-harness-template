//! Whole outputs of a run, byte for byte, from results made by hand. The expected texts are in
//! `tests/data/output/`.

use super::*;
use crate::checks::CheckOutput;
use crate::commands::verify::parse_options;
use crate::config::gates::{Action, Scope, Step};
use crate::config::quality::QualityFile;
use crate::engine::answer::{Gap, Reason};
use crate::message::tests::{assert_golden, golden};
use crate::message::{RUN_BYTES, RUN_LINES, RunText, Unmet};
use crate::record::Finding;
use crate::verify::plan::{self, PlannedStep};
use crate::verify::render::{self, StepEnd, step_row};
use std::path::PathBuf;

const RUN: &str = ".artifacts/verify/20261227T121522.288Z";
const HINT: &str = "remove `return`";
const LINK_HELP: &str = "correct the path, or remove the link";

mod samples;

fn step(id: &str, action: Action) -> Step {
    Step {
        id: id.to_owned(),
        action,
        tool: None,
        env: std::collections::BTreeMap::new(),
        ci_env: std::collections::BTreeMap::new(),
        shard_args: Vec::new(),
        env_passthrough: Vec::new(),
        scope: Scope::Workspace,
        packages: crate::config::gates::PackageFilter::All,
        when_changed: Vec::new(),
        timeout_s: None,
        defer_to_ci: false,
        report_only: false,
        pre_commit: crate::config::gates::PreCommit::Skip,
        reuse: crate::config::gates::PassReuse::Allowed,
        overlap: crate::config::gates::Overlap::Never,
        parse: crate::config::gates::ParseSpec::NONE,
        dir: None,
        uses: Vec::new(),
    }
}

fn check(id: &str) -> Step {
    step(id, Action::Check(id.to_owned()))
}

fn program(id: &str, words: &[&str]) -> Step {
    let action = Action::Program {
        program: words[0].to_owned(),
        args: words[1..].iter().map(|word| (*word).to_owned()).collect(),
    };
    step(id, action)
}

/// The row of `step`. Its findings of `QM-01` block, those of `QM-02` do not.
fn row(step: &Step, ending: &render::Ending, tail: &[&str]) -> Row {
    let row = |qm: &str, stage: &str| {
        format!(
            "[[row]]\nqm = \"{qm}\"\nstep = \"{}\"\ntier = \"fast\"\nmode = \"gate\"\n\
             stage = \"{stage}\"\nthreshold = \"0\"\ndirection = \"down\"\ntool = \"x\"\n",
            step.id
        )
    };
    let text = [
        "version = 1\n",
        &row("QM-01", "gate"),
        &row("QM-02", "report"),
    ];
    let tail: Vec<String> = tail.iter().map(|line| (*line).to_owned()).collect();
    let end = StepEnd {
        step,
        ending,
        wall: Duration::from_millis(1500),
        quality: &QualityFile::from_toml(&text.concat()).unwrap(),
        log: &Path::new(RUN).join(format!("{}.log", step.id)),
        tail: &tail,
    };
    step_row(&end).0
}

fn finding(qm: &str, place: Option<(&str, u32)>, message: &str, fix: &str) -> Finding {
    Finding {
        promoted_warning: false,
        test_id: None,
        columns: None,
        qm: qm.to_owned(),
        path: place.map(|(path, _)| PathBuf::from(path)),
        line: place.map(|(_, line)| line).filter(|line| *line > 0),
        value: None,
        limit: None,
        message: message.to_owned(),
        fix: fix.to_owned(),
    }
}

fn found(findings: Vec<Finding>) -> render::Ending {
    render::Ending::Checked(CheckOutput {
        examined: 40,
        findings,
        ..CheckOutput::default()
    })
}

/// The end of a program by the signal `number`.
fn killed(number: i32, findings: Vec<Finding>) -> render::Ending {
    render::Ending::Exited {
        status: None,
        signal: Some(number),
        parsed: Ok(CheckOutput {
            examined: 1,
            findings,
            ..CheckOutput::default()
        }),
    }
}

/// What the recorded output `name` says about its tests.
fn tests_of(name: &str) -> crate::parsers::evidence::TestsSeen {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/tests");
    let text = std::fs::read(folder.join(name)).unwrap();
    let output = crate::parsers::sample::output(1, &text, b"");
    let context = crate::parsers::sample::context(Path::new("/nonexistent"));
    crate::parsers::evidence::read(&output, &context)
}

fn stopped(limit: u64, name: &str) -> render::Ending {
    render::Ending::TimedOut {
        limit: Duration::from_secs(limit),
        seen: Box::new(tests_of(name)),
    }
}

fn exited(status: Option<i32>, examined: u64, findings: Vec<Finding>) -> render::Ending {
    render::Ending::Exited {
        status,
        signal: None,
        parsed: Ok(CheckOutput {
            examined,
            findings,
            ..CheckOutput::default()
        }),
    }
}

fn passed(ids: &[&str]) -> Vec<Row> {
    let one = |id: &&str| row(&check(id), &found(Vec::new()), &[]);
    ids.iter().map(one).collect()
}

/// The row of a check that did not start, as the plan makes it.
fn silent(id: &str, kind: RowKind, why: &str) -> Row {
    Row {
        report_findings: None,
        did_not_finish: false,
        id: id.to_owned(),
        kind,
        lines: vec![why.to_owned()],
        shown: Shown::default(),
    }
}

fn options(words: &[&str]) -> Options {
    let words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
    parse_options(&words).unwrap()
}

/// The text of a run of `tenths` of a second, put together as the end of a run does it.
fn text_of(words: &[&str], rows: &[Row], (measured, tenths): (Measured, u64)) -> RunText {
    let options = options(words);
    let first_run = Some("you are on `main`, and origin/HEAD is not set");
    let mut text = of_rows(Path::new(RUN), &options, rows, (&[], first_run));
    add_measures(&mut text, measured, None);
    text.verdict.wall = Duration::from_millis(tenths * 100);
    add_again(&mut text, &options);
    add_end(&mut text, &options, render::code_of(rows), &[]);
    text
}

fn run(words: &[&str], rows: &[Row], tenths: u64) -> String {
    let lines = text_of(words, rows, (Measured::default(), tenths)).lines();
    golden(&lines, render::code_of(rows))
}

fn link(place: (&str, u32), target: &str) -> Finding {
    let message = format!("the link target `{target}` does not exist");
    finding("QM-01", Some(place), &message, LINK_HELP)
}

#[test]
fn a_pass_with_checks_that_did_not_run() {
    let mut rows = passed(&["a", "b", "c", "d", "e", "f", "g", "h"]);
    for id in ["commits", "duplicates", "test-integrity"] {
        rows.push(silent(id, RowKind::Skip, "no merge base"));
    }
    rows.push(silent(
        "py-lint",
        RowKind::Skip,
        "not set up in this project",
    ));
    rows.push(silent("py-audit", RowKind::Defer, "runs in CI"));
    rows.push(silent("protected-diff", RowKind::Defer, "runs in CI"));
    assert_golden("01", &run(&[], &rows, 9));
}

#[test]
fn one_finding() {
    let clippy = program("clippy", &["cargo", "clippy"]);
    let place = Some(("src/lib.rs", 14));
    let mut one = finding(
        "QM-01",
        place,
        "clippy::needless_return: unneeded `return` statement",
        HINT,
    );
    one.columns = Some((5, 19));
    let mut rows = vec![row(&clippy, &exited(Some(101), 1, vec![one]), &[])];
    rows.extend(passed(&["fmt", "links"]));
    rows.push(silent("commits", RowKind::Skip, "no merge base"));
    rows.push(silent("test-all", RowKind::Defer, "runs in CI"));
    let mut text = text_of(&[], &rows, (Measured::default(), 20));
    text.blocks[0].problems[0].source = Some("    return words[0];".to_owned());
    assert_golden("02", &golden(&text.lines(), render::code_of(&rows)));
}

#[test]
fn time_limit_before_all_tests_finish_without_a_failure() {
    use crate::parsers::evidence::{BuildTime, TestsSeen};
    let test = program("runner-test", &["cargo", "test"]);
    let ending = render::Ending::TimedOut {
        limit: Duration::from_secs(230),
        seen: Box::new(TestsSeen {
            build: BuildTime::Took(Duration::from_secs(174)),
            passed: 1655,
            total: Some(1700),
            ..TestsSeen::default()
        }),
    };
    let mut rows = vec![row(&test, &ending, &[])];
    rows.extend(passed(&["fmt", "clippy"]));
    assert_golden("05", &run(&[], &rows, 2321));
}

#[test]
fn verify_outside_a_repository_shows_the_folder_and_next_action() {
    let error = crate::exit::HarnessError::Environment {
        what: "git rev-parse failed: fatal: not a git repository".to_owned(),
        install: "run it in a repository".to_owned(),
    };
    let lines = crate::message::stopped(&error, None).lines();
    let here = std::env::current_dir().unwrap();
    let text = golden(&lines, error.exit_code()).replace(here.to_str().unwrap(), "/example");
    assert_golden("10", &text);
}

#[test]
fn a_time_limit_quotes_what_the_program_said_last() {
    let test = program("runner-test", &["cargo", "test"]);
    let ending = render::Ending::TimedOut {
        limit: Duration::from_secs(238),
        seen: Box::default(),
    };
    let tail = [
        "test a::passes ... ok",
        "test guard::removes_the_folder has been running for over 60 seconds",
        "test guard::nothing_stays ... FAILED",
        "",
        "test b::passes ... ok",
    ];
    let slow = row(&test, &ending, &tail);
    let mut rows = vec![slow];
    rows.extend(passed(&["fmt"]));
    let warned = finding(
        "QM-02",
        Some(("src/a.rs", 3)),
        "lines 3-8 repeat src/b.rs:1-6",
        "",
    );
    rows.push(row(&check("duplicates"), &found(vec![warned; 25]), &[]));
    assert_golden("03", &run(&["fast", "--ci"], &rows, 4806));
}

/// The first real run of a pull request on CI that had no word about its failed tests.
#[test]
fn a_time_limit_names_the_endless_test_first_and_then_the_failed_ones() {
    let test = program("runner-test", &["python3", "tools/cargo_test_targets.py"]);
    let tail = ["test commands::init::tests::passes ... ok"];
    let slow = row(&test, &stopped(238, "ci-stopped.txt"), &tail);
    let rows = [slow];
    assert_golden("stopped-tests", &run(&["fast", "--ci"], &rows, 4806));
}

#[test]
fn a_time_limit_of_each_runner() {
    let rows = [
        row(
            &program("rs-test", &["cargo"]),
            &stopped(30, "nextest-stopped.txt"),
            &[],
        ),
        row(
            &program("py-test", &["pytest"]),
            &stopped(30, "pytest-stopped.txt"),
            &[],
        ),
        row(
            &program("go-test", &["gotestsum"]),
            &stopped(30, "go-test-stopped.txt"),
            &[],
        ),
        row(
            &program("ts-test", &["npm", "test"]),
            &stopped(30, "vitest-stopped.txt"),
            &[],
        ),
    ];
    assert_golden("stopped-runners", &run(&[], &rows, 300));
}

#[test]
fn many_failed_tests_are_one_list() {
    let test = |name: &str, line, why: &str| {
        let message = format!("test {name} failed: {why}");
        let place = Some(("tests/test_calc.py", line));
        finding("QM-01", place, &message, crate::parsers::generic::TEST_FIX)
    };
    let few = (1..=9).map(|at| test(&format!("test_{at}"), at, "assert 1 == 2"));
    let many = (1..=60).map(|at| test(&format!("test_{at}"), at, "assert 1 == 2"));
    let rows = [
        row(
            &program("few", &["pytest"]),
            &exited(Some(1), 40, few.collect()),
            &[],
        ),
        row(
            &program("many", &["pytest"]),
            &exited(Some(1), 400, many.collect()),
            &[],
        ),
    ];
    assert_golden("many-tests", &run(&[], &rows, 16));
}

#[test]
fn a_test_that_a_signal_ended_and_a_name_with_failed_in_it() {
    let test = |message: &str| finding("QM-01", None, message, crate::parsers::generic::TEST_FIX);
    let found = vec![
        test("test a.test.ts > says why it failed failed: expected 1 to be 2"),
        test("test demo tests::aborts failed: signal 6 (SIGABRT) stopped it"),
    ];
    let rows = [row(&program("test", &["demo"]), &killed(11, found), &[])];
    assert_golden("signal-tests", &run(&[], &rows, 16));
}

#[test]
fn five_failed_checks() {
    let test = |name: &str, line, why: &str| {
        let message = format!("test {name} failed: {why}");
        let place = Some(("tests/test_calc.py", line));
        finding("QM-01", place, &message, crate::parsers::generic::TEST_FIX)
    };
    let alarm = "move it out of the project or add it to .gitignore; for a false alarm, add the \
                 commit trailer `Not-a-secret: .env.local <why, at least 8 words>`";
    let tests = vec![
        test("test_add", 9, "assert -1 == 3, where -1 = add(1, 2)"),
        test("test_twice", 13, "assert 0 == 8, where 0 = twice(4)"),
        test("test_name", 17, "{'age': 36} != {'age': 37}"),
    ];
    let lint = |line, message: &str| {
        let fix = crate::parsers::generic::FIX;
        finding("QM-01", Some(("src/extra.py", line)), message, fix)
    };
    let lint = vec![
        lint(4, "Expected a parameter or the end of the parameter list"),
        lint(5, "Expected `)`, found newline"),
    ];
    let links = vec![
        link(("README.md", 23), "docs/nothing.md"),
        link(("README.md", 24), "docs/gone.md"),
    ];
    let secret = finding(
        "QM-01",
        Some((".env.local", 0)),
        "new environment file",
        alarm,
    );
    let drift = finding(
        "QM-01",
        Some((".github/workflows/scheduled.yml", 0)),
        "this file differs from what `cargo xtask sync` writes",
        "to get the generated file back, delete it and run `cargo xtask sync`",
    );
    let mut rows = passed(&["layout", "toml", "py-types"]);
    rows.extend([
        row(&check("links"), &found(links), &[]),
        row(&check("generated-drift"), &found(vec![drift]), &[]),
        row(&check("secrets"), &found(vec![secret]), &[]),
        row(
            &program("py-lint", &["ruff"]),
            &exited(Some(1), 1, lint),
            &[],
        ),
        row(
            &program("py-test", &["pytest"]),
            &exited(Some(1), 3, tests),
            &[],
        ),
        silent("commits", RowKind::Skip, "no merge base"),
        silent("py-format", RowKind::Skip, "not set up in this project"),
    ]);
    assert_golden("04", &run(&[], &rows, 16));
}

/// The others ran, so the last line has both. A failure among them would give exit code 1.
#[test]
fn a_missing_tool_is_the_result_of_its_check() {
    let missing = |id: &str, tool: &str| {
        let verdict = plan::Verdict::Missing(Unmet {
            fact: format!("{tool} is not installed"),
            place: ".harness/tools/bin".to_owned(),
            help: "install the tools: `cargo xtask tools install`".to_owned(),
        });
        let planned = PlannedStep {
            step: check(id),
            verdict,
            gate_diff: false,
        };
        render::verdict_row(&planned).unwrap()
    };
    let mut rows = vec![
        missing("py-lint", "ruff 0.17.6"),
        missing("py-security", "ruff 0.17.6"),
        missing("py-types", "mypy 2.4.1"),
    ];
    rows.extend(passed(&["fmt", "links"]));
    assert_golden("06", &run(&[], &rows, 3));
    let failed = render::Ending::Fault("could not start `cargo`".to_owned());
    rows.push(row(&program("test", &["cargo"]), &failed, &[]));
    assert_eq!(render::code_of(&rows), ExitCode::Failed);
    let last = "error: verify failed: test (did not start); 2 checks passed in 0.3 s; \
                3 did not run (py-lint, py-security, py-types)";
    assert!(run(&[], &rows, 3).contains(last), "{}", run(&[], &rows, 3));
}

#[test]
fn a_pass_with_many_warnings() {
    let lines = |number: u32| {
        let one = |line| {
            let what = format!("`parses_{line}` lost an assertion");
            let place = Some(("src/a.rs", line));
            let fix = "restore it, or add a `Test-change: <why>` trailer to the commit";
            finding("QM-02", place, &what, fix)
        };
        found((1..=number).map(one).collect())
    };
    let mut rows = vec![row(&check("test-integrity"), &lines(104), &[])];
    let links = (1..=4).map(|line| {
        let mut missing = link(("README.md", line), "guide.md");
        missing.qm = "QM-02".to_owned();
        missing
    });
    rows.push(row(&check("links"), &found(links.collect()), &[]));
    let line = |at: u32| crate::profile::Line {
        level: crate::measures::Level::Medium,
        row: "new-copies".to_owned(),
        text: format!("New copies: 9 equal lines at src/a.rs:{at}"),
        source: None,
        hint: " (limit: 0 new copies)".to_owned(),
    };
    let measured = Measured {
        finished: Finished {
            found: (1..=2).map(line).collect(),
            worse: 2,
            doubt: Some("1 file was not read in full: src/big.rs (too large)".to_owned()),
            profile: Some(Path::new(RUN).join("profile.md")),
            log: Some(Path::new(RUN).join("change-view.log")),
            ..Finished::default()
        },
        count: 2,
        unknown: None,
    };
    let text = text_of(&["test-integrity", "links"], &rows, (measured, 86));
    assert_golden("11", &golden(&text.lines(), render::code_of(&rows)));
}

#[test]
fn a_program_without_its_report_gives_no_result() {
    let mut novel = program("novel", &["bash", "-c", "echo checked nothing"]);
    novel.parse.parser = Some("junit".to_owned());
    novel.parse.report = Some(".harness/out/none.xml".to_owned());
    let ending = exited(Some(0), 0, Vec::new());
    let rows = [row(&novel, &ending, &["checked nothing"])];
    assert_golden("12", &run(&["novel"], &rows, 7));
}

#[test]
fn a_program_that_a_signal_ended() {
    let build = program("build", &["cargo", "build"]);
    let rows = [
        row(
            &build,
            &killed(6, Vec::new()),
            &["thread 'main' has overflowed its stack"],
        ),
        row(
            &program("pack", &["sh", "-c", "pack"]),
            &exited(Some(137), 1, Vec::new()),
            &["sh: line 1: 4711 Killed: 9"],
        ),
        row(
            &program("types", &["mypy", "src"]),
            &render::Ending::Fault("could not start mypy: No such file or directory".to_owned()),
            &[],
        ),
    ];
    assert_golden("crash", &run(&[], &rows, 31));
}

#[test]
fn two_hundred_findings() {
    let findings = (1..=200).map(|line| link(("docs/guide.md", line), "a.md"));
    let rows = [row(&check("links"), &found(findings.collect()), &[])];
    assert_golden("200-findings", &run(&[], &rows, 4));
}

/// `number` failed checks with `each` findings.
fn failing(number: usize, each: u32) -> Vec<Row> {
    let one = |at: usize| {
        let findings = (1..=each).map(|line| link(("docs/guide.md", line), &format!("{line}.md")));
        row(
            &check(&format!("check-{at}")),
            &found(findings.collect()),
            &[],
        )
    };
    (1..=number).map(one).collect()
}

#[test]
fn every_check_fails() {
    assert_golden("all-fail", &run(&[], &failing(12, 9), 52));
}

#[test]
fn a_named_check_that_did_not_run_is_no_pass() {
    let options = options(&["lint", "test"]);
    let mut rows = passed(&["lint"]);
    rows.push(silent("test", RowKind::Skip, "no changed path matches"));
    let not_run = [("test".to_owned(), "no changed path matches".to_owned())];
    let mut text = of_rows(Path::new(RUN), &options, &rows, (&not_run, None));
    text.verdict.wall = Duration::from_millis(300);
    text.verdict.required_unanswered = true;
    let code = super::super::one::gate_code(&rows, &text.verdict);
    assert_golden("incomplete", &golden(&text.lines(), code));
    text.verdict.required_unanswered = false;
    let optional = super::super::one::gate_code(&rows, &text.verdict);
    assert_golden("incomplete-report", &golden(&text.lines(), optional));
}

#[test]
fn a_run_that_only_reports_ends_with_0() {
    let rows: Vec<Row> = failing(1, 1);
    let options = options(&["fast", "--report-only"]);
    let mut text = of_rows(Path::new(RUN), &options, &rows, (&[], None));
    text.verdict.wall = Duration::from_millis(300);
    let text = golden(&text.lines(), ExitCode::Success);
    assert_golden("report-only", &text);
}

/// All of a run that fits is there; else at most 40 lines and 6,000 bytes. Every failed check keeps
/// its first finding and its name in the last line, also when that is longer.
#[test]
fn a_run_is_short_and_names_every_failed_check() {
    for number in [1, 2, 3, 7, 12, 19, 30] {
        for each in [1, 2, 6, 7, 200] {
            let rows = failing(number, each);
            let lines = text_of(&[], &rows, (Measured::default(), 1)).lines();
            let case = format!("{number} checks with {each} findings: {lines:#?}");
            let bytes: usize = lines.iter().map(|line| line.len() + 1).sum();
            let last = lines.last().unwrap();
            assert!(last.starts_with("error: verify failed: "), "{case}");
            // The error and its place, for each check, and the last line.
            if number * 2 < RUN_LINES - 2 {
                assert!(lines.len() <= RUN_LINES && bytes <= RUN_BYTES, "{case}");
            }
            for at in 1..=number {
                assert!(last.contains(&format!("check-{at} (")), "{case}");
                let head = format!("error[check-{at}]: ");
                let found = lines.iter().position(|line| line.starts_with(&head));
                let found = found.unwrap_or_else(|| panic!("no `{head}` in {case}"));
                assert!(
                    lines[found + 1].starts_with("  --> docs/guide.md:1"),
                    "{case}"
                );
            }
        }
    }
}

/// A CI worker runs a line that starts with `::` as a command, and a terminal obeys a colour code.
#[test]
fn a_name_or_an_output_starts_no_line_of_its_own() {
    let bad = "a\n::error::b\r\n\u{1b}[31m##[error]c\u{1b}[0m";
    let one = finding("QM-01", Some((bad, 1)), bad, bad);
    let test = program("test", &["sh"]);
    let failed = exited(Some(1), 1, Vec::new());
    let mut unread = found(Vec::new());
    if let render::Ending::Checked(output) = &mut unread {
        output.expected = Some(41);
        output.unread = vec![Gap::file(&Path::new(bad).into(), Reason::TooLarge)];
    }
    let rows = [
        row(&check("links"), &found(vec![one.clone()]), &[]),
        row(&check("many"), &found(vec![one; 9]), &[]),
        row(&check("part"), &unread, &[]),
        row(&test, &failed, &bad.split('\n').collect::<Vec<_>>()),
        silent("skipped", RowKind::Skip, bad),
    ];
    for shown in [&rows[..], &rows[4..]] {
        let lines = text_of(&[], shown, (Measured::default(), 1)).lines();
        let text = lines.join("\n");
        for line in text.lines() {
            let start = line.trim_start();
            assert!(
                !start.starts_with("::") && !start.starts_with("##["),
                "{text}"
            );
        }
        assert!(!text.contains(['\u{1b}', '\r']), "{text}");
        assert_eq!(text.lines().count(), lines.len());
    }
}

/// With many failed checks there is no room for all that their programs printed. The line that says
/// why stays.
#[test]
fn a_cut_run_says_why_each_program_failed() {
    let one = |at: usize| {
        let id = format!("tool-{at}");
        let step = program(&id, &["sh"]);
        let error = format!("Error: cause {at}");
        let tail = [
            "reading", "reading", &error, "reading", "reading", "reading",
        ];
        row(&step, &exited(Some(1), 1, Vec::new()), &tail)
    };
    for number in [6, 13, 30] {
        let rows: Vec<Row> = (1..=number).map(one).collect();
        let lines = text_of(&[], &rows, (Measured::default(), 1)).lines();
        for at in 1..=number {
            let head = format!("error[tool-{at}]: `sh` ended with exit code 1: Error: cause {at}");
            assert!(lines.contains(&head), "{number}: {lines:#?}");
        }
        let logs = format!("each check has its log: {RUN}/<check>.log");
        assert!(lines.iter().any(|line| line.contains(&logs)), "{lines:#?}");
    }
}

/// A compiler says where below what. Both can be far before the end of a log.
#[test]
fn a_program_shows_its_first_error_with_its_place() {
    let build = program("build", &["cargo", "test"]);
    let mut tail = vec![
        "error[E0425]: cannot find value `z` in this scope",
        "  --> src/lib.rs:2:21",
    ];
    tail.resize(40, "  more about the second error");
    tail.push("error: could not compile `demo`");
    let said = "the program exited with 101: error[E0425]: cannot find value `z` in this scope";
    let one = finding("QM-01", None, said, crate::parsers::generic::FIX);
    let row = row(&build, &exited(Some(101), 1, vec![one]), &tail);
    let quote = &row.shown.problems[0].quote;
    assert_eq!(quote[..2], tail[..2], "{quote:?}");
    assert_eq!(quote.last().unwrap(), tail.last().unwrap());
    assert!(quote.len() <= 16, "{quote:?}");
    assert_eq!(quote.iter().filter(|line| *line == "...").count(), 1);
}

/// The `pattern` of a step names a test of a runner that nobody else reads. Then the end of the
/// output is all that says why it failed.
#[test]
fn a_finding_without_a_place_and_a_reason_has_the_output() {
    let test = program("ts-test", &["npm", "test"]);
    let one = finding("QM-01", None, "adds", crate::parsers::generic::FIX);
    let tail = ["● adds", "  Expected: 3", "  Received: 2"];
    let shown = row(&test, &exited(Some(1), 1, vec![one]), &tail).shown;
    assert_eq!(shown.problems.len(), 1);
    assert_eq!(shown.problems[0].quote, tail);
    let log = format!("full log: {RUN}/ts-test.log");
    assert_eq!(shown.problems[0].notes, [log]);
}

/// pytest puts the values of a test into its name.
#[test]
fn a_test_with_failed_in_its_brackets_keeps_its_name() {
    let message = "test a test_p[x failed: y] failed: assert 1 == 2";
    let one = finding("QM-01", None, message, crate::parsers::generic::TEST_FIX);
    let shown = render::problem_of("py", &one);
    assert_eq!(
        shown.fact,
        "test `a test_p[x failed: y]` failed: assert 1 == 2"
    );
}

/// The runner writes under the output of a stopped program what it did to stop it. The program did
/// not say that.
#[test]
fn a_time_limit_does_not_quote_the_runner_as_the_program() {
    let slow = program("slow", &["sh"]);
    let ending = render::Ending::TimedOut {
        limit: Duration::from_secs(1),
        seen: Box::default(),
    };
    let tail = [
        "reading page 7",
        "--- harness: timeout after 1 s. Workers may still run. ---",
        "ci-group-timeout: `/bin/kill` failed to signal the process group.",
        "help: check the worker image and isolate the retry",
    ];
    let shown = row(&slow, &ending, &tail).shown;
    assert_eq!(shown.problems[0].quote, ["reading page 7"]);
    // A program that is not stopped can print such words itself.
    let failed = row(&slow, &exited(Some(1), 1, Vec::new()), &tail).shown;
    assert_eq!(failed.problems[0].quote, [tail[0], tail[2], tail[3]]);
}

/// A run can be green although a step is gone, so the text and the last line name it.
#[test]
fn a_step_that_the_change_removes_is_named() {
    let removed = |id: &str| PlannedStep {
        step: program(id, &["true"]),
        verdict: plan::Verdict::Removed,
        gate_diff: true,
    };
    let mut text = RunText {
        only_ci: vec!["audit".to_owned()],
        ..RunText::default()
    };
    add_removed(
        &mut text,
        &[removed("test"), removed("audit"), removed("lint")],
    );
    assert_eq!(
        text.lines(),
        [
            "warning[test]: did not run: this change takes it out of harness/gates.toml",
            "warning[lint]: did not run: this change takes it out of harness/gates.toml",
            "",
            "note: only CI runs: audit",
            "verify passed with warnings: test (removed), lint (removed); 0 checks in 0.0 s",
        ]
    );
}

/// The step is still in the file, and "not set up" would not say that this change stopped it.
#[test]
fn a_test_check_that_the_change_switches_off_is_named() {
    let why = format!("{SWITCHED_OFF}: `uses` in harness/gates.toml names nothing that is here");
    let planned = |id: &str, words: &[&str]| PlannedStep {
        step: program(id, words),
        verdict: plan::Verdict::Skip(why.clone()),
        gate_diff: true,
    };
    let mut text = RunText {
        not_run: vec![(why.clone(), vec!["unit".to_owned(), "lint".to_owned()])],
        ..RunText::default()
    };
    add_removed(
        &mut text,
        &[
            planned("unit", &["pytest"]),
            planned("lint", &["ruff", "check"]),
        ],
    );
    assert_eq!(
        text.lines(),
        [
            "warning[unit]: did not run its tests: this change switches it off: `uses` in \
             harness/gates.toml names nothing that is here",
            "",
            "note: did not run: lint (this change switches it off: `uses` in harness/gates.toml \
             names nothing that is here)",
            "verify passed with warnings: unit (switched off); 0 checks in 0.0 s",
        ]
    );
}

#[test]
fn changed_code_that_no_check_reads_is_named() {
    let mut text = RunText::default();
    add_outside(&mut text, &[]);
    assert_eq!(text, RunText::default());
    add_outside(&mut text, &["extra/b.py".into(), "extra/c.py".into()]);
    assert_eq!(
        text.lines(),
        [
            "warning[code]: no check reads 2 changed code files, such as extra/b.py",
            "  = help: add checks for the folder to harness/gates.toml, like those of another folder",
            "verify passed with warnings: code (2 files); 0 checks in 0.0 s",
        ]
    );
}

/// Four such lines in each run are read by nobody. A check asked for by name says what it needs.
#[test]
fn checks_that_are_not_set_up_are_one_line() {
    let rows = ["a", "b"].map(|id| {
        let why = format!("not set up in this project; to turn it on, add {id}.toml");
        silent(id, RowKind::Skip, &why)
    });
    let lines = |words: &[&str]| {
        let words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
        let options = parse_options(&words).unwrap();
        of_rows(Path::new(RUN), &options, &rows, (&[], None)).lines()
    };
    let plain = "note: did not run: a, b (not set up in this project)";
    assert_eq!(lines(&[])[0], plain);
    let named = "note: did not run: a (not set up in this project; to turn it on, add a.toml)";
    assert_eq!(lines(&["a", "b"])[0], named);
}
