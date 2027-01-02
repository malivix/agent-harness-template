//! The tests of the `render` module, in their own file.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use super::*;
use crate::config::gates::Step;
use crate::config::gates::{Action, PackageFilter, Scope};
use crate::engine::answer::{Gap, Reason};
use crate::message::{Place, Problem};
use crate::record::Finding;
use crate::verify::logs;

const LOGS: &str = ".artifacts/verify/20261129T000000Z";

fn step(id: &str) -> Step {
    Step {
        id: id.to_owned(),
        action: Action::Check(id.to_owned()),
        tool: None,
        env: BTreeMap::new(),
        ci_env: BTreeMap::new(),
        shard_args: Vec::new(),
        env_passthrough: Vec::new(),
        scope: Scope::Workspace,
        packages: PackageFilter::All,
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

fn finding(qm: &str) -> Finding {
    Finding {
        promoted_warning: false,
        test_id: None,
        columns: None,
        qm: qm.to_owned(),
        path: Some(PathBuf::from("src/lib.rs")),
        line: Some(4),
        value: None,
        limit: None,
        message: "bad thing".to_owned(),
        fix: "do the fix".to_owned(),
    }
}

fn quality(stage: &str) -> QualityFile {
    QualityFile::from_toml(&format!(
        "version = 1\n[[row]]\nqm = \"QM-50\"\nstep = \"demo\"\ntier = \"fast\"\n\
         mode = \"report\"\nstage = \"{stage}\"\nthreshold = \"0\"\ndirection = \"down\"\n\
         tool = \"xtask\"\n"
    ))
    .unwrap()
}

fn row_for(step: &Step, ending: &Ending, quality: &QualityFile, tail: &[String]) -> Row {
    let log = Path::new(LOGS).join("demo.log");
    step_row(&StepEnd {
        step,
        ending,
        wall: Duration::from_millis(1500),
        quality,
        log: &log,
        tail,
    })
    .0
}

fn checked(examined: u64, findings: Vec<Finding>) -> Ending {
    Ending::Checked(CheckOutput {
        expected: None,
        unread: Vec::new(),
        examined,
        findings,
        skipped: None,
        note: None,
    })
}

fn row(kind: RowKind) -> Row {
    Row {
        report_findings: None,
        did_not_finish: false,
        id: "demo".to_owned(),
        kind,
        lines: vec!["summary".to_owned()],
        shown: Shown::default(),
    }
}

#[test]
fn examined_nothing_prints_the_step_fix() {
    let quality = QualityFile::from_toml("version = 1\n").unwrap();
    let doctest = step("doctest");
    let row = row_for(&doctest, &checked(0, Vec::new()), &quality, &[]);
    assert_eq!(row.kind, RowKind::Unknown);
    assert_eq!(
        row.lines[1],
        "fix: add a doc example to a public item of the changed crate; if it has one, the \
         output was cut, so read the log"
    );
    let other = row_for(&step("demo"), &checked(0, Vec::new()), &quality, &[]);
    assert_eq!(other.lines[1], UNKNOWN_FIX);
}

/// A failing row with `extra` output lines, a fix line and a log line.
fn long_failure(id: &str, extra: usize) -> Row {
    let mut lines = vec!["exited with 1".to_owned()];
    lines.extend((1..=extra).map(|index| format!("output line {index}")));
    lines.push(format!("fix: repair {id}"));
    lines.push(log_line(&Path::new(LOGS).join(format!("{id}.log"))));
    Row {
        report_findings: None,
        did_not_finish: false,
        id: id.to_owned(),
        kind: RowKind::Fail,
        lines,
        shown: Shown::default(),
    }
}

#[test]
fn record_lines_hold_every_row() {
    let rows = vec![
        row(RowKind::Pass),
        row(RowKind::Skip),
        long_failure("demo", 1),
    ];
    let lines = record_lines(&rows, Path::new(LOGS));
    assert_eq!(
        lines,
        [
            "PASS      demo: summary".to_owned(),
            "SKIP      demo: summary".to_owned(),
            "FAIL      demo: exited with 1".to_owned(),
            "output line 1".to_owned(),
            "fix: repair demo".to_owned(),
            format!("log: {LOGS}/demo.log"),
            format!("1 passed, 1 failed, 0 unknown, 0 deferred, 1 skipped. Logs: {LOGS}"),
        ]
    );
}

#[test]
fn record_lines_cut_a_long_failure_to_200_lines() {
    let rows = vec![row(RowKind::Pass), long_failure("demo", 5000)];
    let lines = record_lines(&rows, Path::new(LOGS));
    assert_eq!(lines[0], "PASS      demo: summary");
    let failing = &lines[1..lines.len() - 1];
    assert_eq!(failing.len(), 200);
    assert_eq!(failing[0], "FAIL      demo: exited with 1");
    assert!(failing.iter().any(|line| line == "fix: repair demo"));
    assert!(
        failing
            .iter()
            .any(|line| line == &format!("log: {LOGS}/demo.log"))
    );
    assert!(
        lines
            .last()
            .unwrap()
            .starts_with("1 passed, 1 failed, 0 unknown")
    );
}

#[test]
fn raw_tail_cannot_supply_a_fix_or_log_line() {
    let ending = Ending::TimedOut {
        limit: Duration::from_secs(1),
        seen: Box::default(),
    };
    let tail = vec!["log: retrying".to_owned(), "fix: custom message".to_owned()];
    let failed = row_for(&step("demo"), &ending, &quality("gate"), &tail);
    for marker in ["fix: ", "log: "] {
        assert_eq!(
            failed
                .lines
                .iter()
                .filter(|l| l.starts_with(marker))
                .count(),
            1
        );
    }
    assert!(failed.lines.join("\n").contains("log: retrying"));
}

#[test]
fn fail_without_diagnostics_prints_log_tail() {
    let text = (1..=50)
        .map(|index| format!("log line {index}"))
        .collect::<Vec<_>>()
        .join("\n");
    let tail = logs::last_lines(&text, 20);
    let ending = Ending::Exited {
        status: Some(1),
        signal: None,
        parsed: Ok(CheckOutput {
            examined: 4,
            findings: Vec::new(),
            ..CheckOutput::default()
        }),
    };
    let failing = row_for(&step("demo"), &ending, &quality("gate"), &tail);
    assert_eq!(failing.kind, RowKind::Fail);
    let count = failing.lines.len();
    let expected: Vec<String> = (31..=50).map(|index| format!("log line {index}")).collect();
    assert_eq!(failing.lines[count - 21..count - 1], expected[..]);
    assert_eq!(failing.lines[count - 1], format!("log: {LOGS}/demo.log"));
}

#[test]
fn unknown_row_when_examined_is_zero() {
    let ending = Ending::Exited {
        status: Some(0),
        signal: None,
        parsed: Ok(CheckOutput::default()),
    };
    let unknown = row_for(&step("demo"), &ending, &quality("gate"), &[]);
    assert_eq!(unknown.kind, RowKind::Unknown);
    assert_eq!(code_of(&[unknown]), ExitCode::Failed);
}

#[test]
fn report_row_never_fails() {
    let mut demo = step("demo");
    demo.report_only = true;
    let ending = checked(
        3,
        vec![finding("QM-50"), finding("QM-50"), finding("QM-50")],
    );
    let report = row_for(&demo, &ending, &quality("gate"), &[]);
    assert_eq!(report.kind, RowKind::Report);
    assert_eq!(code_of(&[report]), ExitCode::Success);
}

#[test]
fn report_row_that_examined_nothing_says_that_it_broke() {
    let mut demo = step("demo");
    demo.report_only = true;
    let unknown = row_for(&demo, &checked(0, Vec::new()), &quality("report"), &[]);
    assert_broke(&unknown);
}

#[test]
fn finding_on_non_gate_row_passes() {
    let ending = checked(2, vec![finding("QM-50")]);
    let passing = row_for(&step("demo"), &ending, &quality("report"), &[]);
    assert_eq!(passing.kind, RowKind::Pass);
    let failing = row_for(&step("demo"), &ending, &quality("gate"), &[]);
    assert_eq!(failing.kind, RowKind::Fail);
    assert!(
        failing
            .lines
            .contains(&"src/lib.rs:4: demo: bad thing; do the fix".to_owned())
    );
}

/// A report finding prints on a passing run, so the agent and the reviewer see it, and the
/// run still passes (owner decision 2026-12-02).
#[test]
fn report_findings_print_on_a_passing_run() {
    let ending = checked(2, vec![finding("QM-50")]);
    let passing = row_for(&step("demo"), &ending, &quality("report"), &[]);
    assert_eq!(
        passing.shown,
        Shown {
            result: "1 finding".to_owned(),
            problems: vec![
                Problem::new("demo", "bad thing")
                    .at(Some(Place::new(Path::new("src/lib.rs"), Some(4))))
                    .help("do the fix")
            ],
            log: Some(format!("{LOGS}/demo.log")),
            ..Shown::default()
        }
    );
    assert_eq!(code_of(&[passing]), ExitCode::Success);
}

#[test]
fn finding_without_qm_row_is_unknown() {
    let ending = checked(2, vec![finding("QM-99")]);
    let unknown = row_for(&step("demo"), &ending, &quality("gate"), &[]);
    assert_eq!(unknown.kind, RowKind::Unknown);
    assert!(
        unknown
            .lines
            .iter()
            .any(|line| line.starts_with("fix: ") && line.contains("HAR-10")),
        "{:?}",
        unknown.lines
    );
}

#[test]
fn branch_copy_is_judged_by_its_base_rows() {
    let mut copy = step("demo-branch");
    copy.report_only = true;
    let ending = checked(1, vec![finding("QM-50")]);
    let row = row_for(&copy, &ending, &quality("gate"), &[]);
    assert_eq!(row.kind, RowKind::Report, "{:?}", row.lines);
}

#[test]
fn gate_diff_row_never_fails() {
    let diff = gate_diff_row("fmt", "the branch removed or changed this step");
    assert_eq!(diff.kind, RowKind::GateDiff);
    assert_eq!(code_of(&[diff]), ExitCode::Success);
}

#[test]
fn last_line_format() {
    let mut rows = Vec::new();
    rows.extend((0..3).map(|_| row(RowKind::Pass)));
    rows.push(row(RowKind::Fail));
    rows.push(row(RowKind::Defer));
    rows.extend((0..2).map(|_| row(RowKind::Skip)));
    assert_eq!(
        last_line(&rows, Path::new(LOGS)),
        format!("3 passed, 1 failed, 0 unknown, 1 deferred, 2 skipped. Logs: {LOGS}")
    );
}

#[test]
fn exit_code_one_on_any_bad_state() {
    assert_eq!(code_of(&[row(RowKind::Fail)]), ExitCode::Failed);
    assert_eq!(code_of(&[row(RowKind::Unknown)]), ExitCode::Failed);
    assert_eq!(code_of(&[row(RowKind::Skip)]), ExitCode::Success);
    assert_eq!(ExitCode::Failed as u8, 1);
}

/// A report that broke has one line, prints on a passing run and fails nothing.
fn assert_broke(row: &Row) {
    assert_eq!(row.kind, RowKind::Report, "{row:?}");
    assert!(row.did_not_finish, "{row:?}");
    assert_eq!(code_of(std::slice::from_ref(row)), ExitCode::Success);
    assert!(row.lines[0].starts_with("broke: "), "{row:?}");
    let line = row.shown.line.as_deref().unwrap();
    assert!(line.starts_with("broke: "), "{line}");
    assert!(
        line.contains("; it only reports, so nothing fails"),
        "{line}"
    );
    assert_eq!(line.lines().count(), 1, "{line}");
}

/// Every way to end without a result, for a check whose rows all report.
#[test]
fn a_check_whose_rows_only_report_cannot_fail_a_run() {
    let mut demo = step("demo");
    demo.action = Action::Check("duplicates".to_owned());
    let limit = Duration::from_secs(1);
    for ending in [
        Ending::Fault("no such file".to_owned()),
        Ending::TimedOut {
            limit,
            seen: Box::default(),
        },
        Ending::DeadlineBeforeStart { limit },
        checked(0, Vec::new()),
        checked(1, vec![finding("QM-99")]),
        Ending::Exited {
            status: Some(0),
            signal: None,
            parsed: Err("bad JSON".to_owned()),
        },
    ] {
        let row = row_for(&demo, &ending, &quality("report"), &[]);
        assert_eq!(row.kind, RowKind::Report, "{row:?}");
        assert!(row.did_not_finish, "{row:?}");
        assert!(row_for(&demo, &ending, &quality("gate"), &[]).kind.fails());
        // A program finds true faults, also when its rows only report.
        demo.action = Action::Program {
            program: "tool".to_owned(),
            args: Vec::new(),
        };
        assert!(
            row_for(&demo, &ending, &quality("report"), &[])
                .kind
                .fails()
        );
        demo.action = Action::Check("duplicates".to_owned());
    }
}

fn report_step() -> Step {
    let mut demo = step("demo");
    demo.report_only = true;
    demo
}

fn exited(status: Option<i32>, examined: u64, findings: Vec<Finding>) -> Ending {
    Ending::Exited {
        status,
        signal: None,
        parsed: Ok(CheckOutput {
            expected: None,
            unread: Vec::new(),
            examined,
            findings,
            skipped: None,
            note: None,
        }),
    }
}

#[test]
fn report_row_ended_by_signal_says_that_it_broke() {
    let ending = exited(None, 3, Vec::new());
    let row = row_for(&report_step(), &ending, &quality("report"), &[]);
    assert_broke(&row);
}

#[test]
fn report_row_timeout_says_that_it_broke() {
    let ending = Ending::TimedOut {
        limit: Duration::from_secs(1),
        seen: Box::default(),
    };
    let row = row_for(&report_step(), &ending, &quality("report"), &[]);
    assert_broke(&row);
    let gate = row_for(&step("demo"), &ending, &quality("gate"), &[]);
    assert_eq!(gate.kind, RowKind::Fail);
}

#[test]
fn report_row_nonzero_exit_without_findings_says_that_it_broke() {
    let ending = exited(Some(2), 3, Vec::new());
    let row = row_for(&report_step(), &ending, &quality("report"), &[]);
    assert_broke(&row);
}

#[test]
fn report_row_nonzero_exit_with_findings_reports() {
    let ending = exited(Some(1), 2, vec![finding("QM-50"), finding("QM-50")]);
    let row = row_for(&report_step(), &ending, &quality("report"), &[]);
    assert_eq!(row.kind, RowKind::Report);
}

/// An audit that found something, or that could not run, must not look like a pass.
#[test]
fn a_green_run_shows_what_a_report_step_found() {
    let findings = vec![finding("QM-50"); 5];
    let rows = quality("report");
    let found = row_for(&report_step(), &exited(Some(1), 5, findings), &rows, &[]);
    let clean = row_for(&report_step(), &exited(Some(0), 5, Vec::new()), &rows, &[]);
    assert_eq!(found.shown.result, "5 findings");
    assert_eq!(found.shown.problems.len(), 5);
    assert_eq!(clean.shown, Shown::default());
    let both = [found, clean];
    assert_eq!(code_of(&both), ExitCode::Success);
    let last = last_line(&both, Path::new("logs"));
    assert!(last.starts_with("1 passed, 0 failed"), "{last}");
    assert!(last.contains(", 1 with findings to read."), "{last}");
}

/// The advisory service was away. That is no vulnerability, and no pass.
#[test]
fn an_audit_that_broke_says_so() {
    let mut audit = report_step();
    audit.parse.pattern = Some("^Found".to_owned());
    let mut broke = finding("QM-50");
    broke.message = format!("{}1: no network", crate::parsers::generic::EXITED);
    let ending = exited(Some(1), 1, vec![broke]);
    let row = row_for(&audit, &ending, &quality("report"), &[]);
    assert_eq!(row.kind, RowKind::Report);
    assert!(row.lines[0].starts_with("DID NOT FINISH"), "{row:?}");
    assert!(row.lines[1].contains("no network"), "{row:?}");
    assert_eq!(row.shown.result, "did not finish");
    assert_eq!(
        row.shown.problems[0].fact,
        "did not finish, so it checked nothing: it ended with exit code 1: no network"
    );
}

#[test]
fn cut_always_keeps_line_zero() {
    let mut lines = vec!["FAIL      demo: header".to_owned()];
    lines.extend((0..300).map(|index| format!("fix: step {index}")));
    let kept = cut(lines, FAIL_MAX);
    assert!(kept.len() <= FAIL_MAX);
    assert_eq!(kept[0], "FAIL      demo: header");
    assert!(kept.iter().any(|line| line.contains("lines cut")));
}

#[expect(clippy::unnecessary_wraps, reason = "a ParserFn returns a Result")]
fn never(
    _: &crate::checks::ProgramOutput,
    _: &ParseContext<'_>,
) -> Result<CheckOutput, crate::exit::HarnessError> {
    Ok(CheckOutput::default())
}

#[test]
fn timed_out_reports_the_limit() {
    let run = ProgramRun {
        timed_out: true,
        wall: Duration::from_millis(1400),
        ..ProgramRun::default()
    };
    let context = ParseContext {
        spec: &crate::config::gates::ParseSpec::NONE,
        root: Path::new("."),
        folder: Path::new("."),
        started: std::time::SystemTime::now(),
        old: None,
        merge_base: None,
        question: None,
    };
    let ending = program_ending(&run, Duration::from_secs(1), never, &context);
    assert_eq!(
        ending,
        Ending::TimedOut {
            limit: Duration::from_secs(1),
            seen: Box::default(),
        }
    );
}

#[test]
fn skipped_output_renders_as_a_skip_row() {
    let ending = Ending::Checked(CheckOutput {
        skipped: Some("not a pull request event: push".to_owned()),
        ..CheckOutput::default()
    });
    let made = row_for(&step("demo"), &ending, &quality("gate"), &[]);
    assert_eq!(made.kind, RowKind::Skip);
    assert_eq!(made.lines, ["not a pull request event: push"]);
}

#[test]
fn skipped_output_with_a_gate_finding_still_fails() {
    let ending = Ending::Checked(CheckOutput {
        expected: None,
        unread: Vec::new(),
        examined: 1,
        findings: vec![finding("QM-50")],
        skipped: Some("not a pull request event: push".to_owned()),
        note: None,
    });
    let made = row_for(&step("demo"), &ending, &quality("gate"), &[]);
    assert_eq!(made.kind, RowKind::Fail);
}

#[test]
fn skipped_output_with_a_nonzero_exit_still_fails() {
    let ending = Ending::Exited {
        status: Some(2),
        signal: None,
        parsed: Ok(CheckOutput {
            expected: None,
            unread: Vec::new(),
            examined: 1,
            findings: Vec::new(),
            skipped: Some("nothing to do".to_owned()),
            note: None,
        }),
    };
    let made = row_for(&step("demo"), &ending, &quality("gate"), &[]);
    assert_eq!(made.kind, RowKind::Fail);
}

/// A step that could not start names `tools install` only when it pins a tool; else it names
/// the program, which `tools install` would skip.
#[test]
fn a_fault_fix_names_the_program_of_an_unpinned_step() {
    let mut unpinned = step("lint");
    unpinned.action = Action::Program {
        program: "eslint".to_owned(),
        args: Vec::new(),
    };
    let text = fault_fix(&unpinned);
    assert!(text.contains("install eslint"), "{text}");
    assert!(!text.contains("tools install with"), "{text}");
    let mut pinned = unpinned;
    pinned.tool = Some("eslint".to_owned());
    assert!(fault_fix(&pinned).contains("cargo xtask tools install"));
}

/// 3 of 40 files were read. The others are named `src/f03.rs` to `src/f39.rs`.
fn three_of_40() -> CheckOutput {
    let unread = (3..40).map(|number| {
        let path = Path::new(&format!("src/f{number:02}.rs")).into();
        Gap::file(&path, Reason::TooLarge)
    });
    CheckOutput {
        examined: 3,
        expected: Some(40),
        unread: unread.collect(),
        ..CheckOutput::default()
    }
}

#[test]
fn a_check_that_reads_3_of_40_files_is_unknown_and_names_37() {
    let row = row_for(
        &step("demo"),
        &Ending::Checked(three_of_40()),
        &quality("gate"),
        &[],
    );
    assert_eq!(row.kind, RowKind::Unknown);
    assert_eq!(row.shown.result, "no result");
    let problem = &row.shown.problems[0];
    assert_eq!(problem.fact, "no result: 37 of 40 files were not read");
    let notes = problem.notes.join("\n");
    assert!((3..40).all(|number| notes.contains(&format!("src/f{number:02}.rs"))));
    assert_eq!(code_of(std::slice::from_ref(&row)), ExitCode::Failed);
    let printed = record_lines(&[row], Path::new(LOGS)).join("\n");
    assert!(
        printed.starts_with("UNKNOWN   demo: 3 of 40 examined, 37 not read"),
        "{printed}"
    );
    for number in 3..40 {
        assert!(
            printed.contains(&format!("src/f{number:02}.rs")),
            "{number}"
        );
    }
    assert!(printed.contains("too large: src/f03.rs, "), "{printed}");
}

#[test]
fn a_report_only_step_never_fails_for_what_it_did_not_read() {
    let ending = Ending::Checked(three_of_40());
    let row = row_for(&report_step(), &ending, &quality("report"), &[]);
    assert_eq!(row.kind, RowKind::Report);
    assert!(row.lines[0].contains("3 of 40 examined"), "{:?}", row.lines);
    assert_eq!(code_of(&[row]), ExitCode::Success);
}

/// Its findings cannot fail the run. The files are named all the same, also when none was read.
#[test]
fn a_step_whose_rows_only_report_names_what_it_did_not_read_and_does_not_fail() {
    for examined in [0, 3] {
        let ending = Ending::Checked(CheckOutput {
            examined,
            expected: Some(examined + 37),
            ..three_of_40()
        });
        let row = row_for(&step("demo"), &ending, &quality("report"), &[]);
        assert_eq!(row.kind, RowKind::Report);
        let problem = &row.shown.problems[0];
        let all = examined + 37;
        assert_eq!(problem.fact, format!("37 of {all} files were not read"));
        assert!(row.shown.result.ends_with(", not all read"), "{row:?}");
        assert_eq!(code_of(std::slice::from_ref(&row)), ExitCode::Success);
        let printed = row.lines.join("\n");
        assert!(printed.contains("37 not read"), "{printed}");
        assert!(printed.contains("too large: src/f03.rs, "), "{printed}");
    }
}

#[test]
fn a_missing_count_is_unknown_also_without_a_name_and_with_a_skip_reason() {
    let output = CheckOutput {
        examined: 0,
        expected: Some(2),
        skipped: Some("nothing to do".to_owned()),
        ..CheckOutput::default()
    };
    let row = row_for(
        &step("demo"),
        &Ending::Checked(output),
        &quality("gate"),
        &[],
    );
    assert_eq!(row.kind, RowKind::Unknown);
    assert_eq!(row.lines[0], "0 of 2 examined, 2 not read");
    assert!(row.lines.iter().any(|line| line == "2 without a name"));
}

#[test]
fn a_failing_finding_stays_the_answer_when_a_file_was_not_read() {
    let mut output = three_of_40();
    output.findings = vec![finding("QM-50")];
    let of = |stage| {
        let ending = Ending::Checked(output.clone());
        row_for(&step("demo"), &ending, &quality(stage), &[])
    };
    assert_eq!(of("gate").kind, RowKind::Fail);
    let report = of("report");
    assert_eq!(report.kind, RowKind::Report);
    let shown = "src/lib.rs:4: demo: bad thing; do the fix";
    assert!(report.lines.iter().any(|line| line == shown));
}

#[test]
fn a_long_list_of_unread_files_says_how_many_are_left_out() {
    let path = Path::new("src/a.rs").into();
    let output = CheckOutput {
        unread: vec![Gap::file(&path, Reason::Unreadable); 5_000],
        ..CheckOutput::default()
    };
    let lines = unread_lines(&output);
    assert!(lines.len() < 30, "{}", lines.len());
    assert_eq!(lines.last().unwrap(), "4,800 more");
}

/// The step `measures`, as a project writes it.
fn measures_row(output: CheckOutput) -> Row {
    let mut measures = report_step();
    measures.id = "engine".to_owned();
    measures.action = Action::Check("measures".to_owned());
    let ending = Ending::Checked(output);
    row_for(&measures, &ending, &quality("report"), &[])
}

#[test]
fn the_step_measures_says_how_many_files_it_read_and_never_passes() {
    let read = |examined, expected| {
        measures_row(CheckOutput {
            examined,
            expected,
            ..CheckOutput::default()
        })
    };
    let most = read(1_204, Some(1_207));
    assert_eq!(most.kind, RowKind::Report);
    assert_eq!(most.lines, ["1,204 of 1,207 files read in 1.5 s"]);
    assert_eq!(read(7, Some(7)).kind, RowKind::Report);
    let nothing = read(0, Some(0));
    assert_eq!(
        (nothing.kind, nothing.lines),
        (RowKind::Report, vec!["nothing to read".to_owned()])
    );
    // The engine is broken.
    assert_broke(&read(0, Some(3)));
    assert_broke(&read(0, None));
}

/// A file that nobody can read is no fault of the engine. One that nobody names is.
#[test]
fn the_step_measures_names_the_files_when_none_can_be_read() {
    let row = |paths: &[&str], expected| {
        let gap = |path: &&str| Gap::file(&Arc::from(Path::new(*path)), Reason::NotText);
        measures_row(CheckOutput {
            expected: Some(expected),
            unread: paths.iter().map(gap).collect(),
            ..CheckOutput::default()
        })
    };
    let named = row(&["a.py", "b.py"], 2);
    assert_eq!(named.kind, RowKind::Report);
    assert_eq!(named.lines[0], "0 of 2 files read in 1.5 s");
    assert_eq!(named.lines[1], "not readable as text: a.py, b.py");
    assert!(named.lines[2].starts_with("log: "), "{named:?}");
    for broken in [row(&["a.py"], 2), row(&[""], 1)] {
        assert_broke(&broken);
    }
}

/// A project can forget `report_only`. The step still only reports.
#[test]
fn the_step_measures_cannot_stop_a_change() {
    let mut measures = step("measures");
    measures.action = Action::Check("measures".to_owned());
    let ending = Ending::Checked(three_of_40());
    let row = row_for(&measures, &ending, &quality("gate"), &[]);
    assert_eq!(row.kind, RowKind::Report);
}

#[test]
fn no_eligible_release_does_not_make_a_readable_manifest_unreadable() {
    let path = Arc::from(Path::new("go.mod"));
    let ending = Ending::Checked(CheckOutput {
        examined: 5,
        expected: Some(6),
        unread: vec![Gap::file(&path, Reason::NoEligibleRelease)],
        ..CheckOutput::default()
    });
    let row = row_for(&step("demo"), &ending, &quality("report"), &[]);
    assert_eq!(row.kind, RowKind::Report);
    let problem = &row.shown.problems[0];
    assert_eq!(
        problem.fact,
        "no stable release qualifies under the date rule"
    );
    assert!(problem.notes.join("\n").contains("go.mod"));
    assert!(row.shown.result.ends_with("release comparison unavailable"));
    assert!(
        problem
            .helps
            .join(" ")
            .contains("a stable release qualifies")
    );
    assert!(!problem.helps.join(" ").contains("make each file readable"));
}

#[test]
fn the_two_date_rules_share_a_message_even_when_another_package_is_missing() {
    let path = Arc::from(Path::new("go.mod"));
    let other = Arc::from(Path::new("Cargo.lock"));
    for mixed in [true, false] {
        let mut unread = vec![Gap::file(&path, Reason::NoEligibleRelease)];
        if mixed {
            unread.push(Gap::file(&other, Reason::ItemLeftOut));
        }
        let ending = Ending::Checked(CheckOutput {
            examined: 2,
            expected: Some(2 + unread.len() as u64),
            unread,
            ..CheckOutput::default()
        });
        let row = row_for(&step("demo"), &ending, &quality("report"), &[]);
        let problem = &row.shown.problems[0];
        let help = problem.helps.join(" ");
        assert!(!help.contains("make each file readable"), "{help}");
        assert!(!help.contains("seven days"), "{help}");
        let notes = problem.notes.join("\n");
        assert!(notes.contains("go.mod"));
        if mixed {
            assert!(notes.contains("Cargo.lock") && notes.contains(Reason::ItemLeftOut.text()));
        }
    }
}

#[test]
fn licence_gaps_offer_help_for_the_policy_report_and_package() {
    let mut check = step("demo");
    check.action = Action::Program {
        program: "harness".into(),
        args: vec!["adapter".into(), "licences".into()],
    };
    check.parse.parser = Some("facts".into());
    for (reason, help) in [
        (Reason::NothingDeclared, "licence_allow"),
        (Reason::NotRecorded, "licence_report.py"),
        (Reason::ItemLeftOut, "metadata"),
    ] {
        for examined in [0, 1] {
            let ending = Ending::Checked(CheckOutput {
                examined,
                expected: Some(examined + 1),
                unread: vec![Gap::whole(reason)],
                ..CheckOutput::default()
            });
            let row = row_for(&check, &ending, &quality("report"), &[]);
            let problem = &row.shown.problems[0];
            assert!(problem.helps.join(" ").contains(help), "{problem:?}");
            assert!(!problem.fact.contains("file"), "{problem:?}");
        }
    }
}

#[test]
fn build_gaps_name_the_missing_settings_and_keep_other_findings() {
    let mut check = step("demo");
    check.action = Action::Program {
        program: "harness".into(),
        args: vec!["adapter".into(), "builds".into()],
    };
    check.parse.parser = Some("facts".into());
    for (reason, help) in [
        (Reason::NothingDeclared, "budget"),
        (Reason::NoBaseReport, "base"),
        (Reason::UnclearLink, "compiler"),
        (Reason::OtherTree, "commit"),
    ] {
        for examined in [0, 1] {
            let ending = Ending::Checked(CheckOutput {
                examined,
                expected: Some(examined + 1),
                unread: vec![Gap::file(&Arc::from(Path::new("linux/app.zip")), reason)],
                ..CheckOutput::default()
            });
            let row = row_for(&check, &ending, &quality("report"), &[]);
            let problem = &row.shown.problems[0];
            assert!(problem.helps.join(" ").contains(help), "{problem:?}");
            assert!(
                problem.notes.join(" ").contains("linux/app.zip"),
                "{problem:?}"
            );
            assert!(!problem.fact.contains("file"), "{problem:?}");
        }
    }
}
