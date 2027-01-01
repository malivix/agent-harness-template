//! The adapters read what the tools write, and say so when they cannot.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

use super::super::{ADAPTERS, ChangedLines, Evidence, Request, RequestProbe, Room};
use crate::engine::BitSet;
use crate::engine::answer::{BaseCoverage, Coverage, LinkCount, Origin, Reason, SideCoverage};
use crate::fixture::Fixture;

const CLEAN: &str = r#"{"runs": [{"tool": {"driver": {"name": "ruff"}}, "results": [],
    "artifacts": [{"location": {"uri": "a.py"}}],
    "invocations": [{"executionSuccessful": true}]}]}"#;

fn question(room: &Room, adapter: &str, row: &str) -> Request {
    Request {
        format: 1,
        id: String::new(),
        adapter: adapter.to_owned(),
        tree: String::new(),
        bases: vec![String::new()],
        changed: Vec::new(),
        rows: vec![row.to_owned()],
        items: BTreeMap::new(),
        probes: Vec::new(),
        seed: 1,
        deadline_s: 60,
        folder: room.folder().display().to_string(),
        label: String::new(),
    }
}

fn ask(fixture: &Fixture, adapter: &str, row: &str, items: &[&str]) -> Evidence {
    ask_about(fixture, (adapter, row), items, Vec::new())
}

fn ask_about(
    fixture: &Fixture,
    (adapter, row): (&str, &str),
    items: &[&str],
    changed: Vec<ChangedLines>,
) -> Evidence {
    let room = Room::open(fixture.root()).unwrap();
    let place = |item: &&str| match item.strip_prefix("report:") {
        Some(name) => format!("report:{}", fixture.root().join(name).display()),
        None => (*item).to_owned(),
    };
    let request = Request {
        changed,
        items: BTreeMap::from([(row.to_owned(), items.iter().map(place).collect())]),
        ..question(&room, adapter, row)
    };
    let adapter = ADAPTERS.iter().find(|own| own.name() == adapter).unwrap();
    adapter.run(&request, &room).unwrap()
}

/// Why the only report was left out, or `None` when it was read.
fn fault(row: &str, name: &str, text: &str) -> Option<Reason> {
    // Tests run at the same time in one process, so each call has a folder of its own.
    static CALLS: AtomicU32 = AtomicU32::new(0);
    let call = CALLS.fetch_add(1, Ordering::Relaxed);
    let fixture = Fixture::new(&format!("reports_fault_{}_{call}", std::process::id()));
    fixture.write(name, text);
    let unit = if row == "test-time" {
        "test_reports"
    } else {
        "tool_reports"
    };
    let evidence = ask(&fixture, unit, row, &[&format!("report:{name}")]);
    evidence.left_out.first().map(super::super::LeftOut::reason)
}

#[test]
fn a_log_without_findings_must_show_that_the_tool_looked() {
    let lint = |text: &str| fault("type-and-lint-findings", "a.sarif", text);
    assert_eq!(lint(CLEAN), None);
    assert_eq!(
        lint(&CLEAN.replace("true", "false")),
        Some(Reason::ToolFailed)
    );
    // A linter whose pattern fits no file ends well too.
    let no_file = CLEAN.replace(r#"{"location": {"uri": "a.py"}}"#, "");
    assert_eq!(lint(&no_file), Some(Reason::NothingShown));
    let no_list = CLEAN.replace("artifacts", "x");
    assert_eq!(lint(&no_list), Some(Reason::NothingShown));
    // An end that nobody tells is no failure, and the list of files stands for the work.
    assert_eq!(lint(&CLEAN.replace("executionSuccessful", "x")), None);
    assert_eq!(
        lint(&CLEAN.replace(r#""results": []"#, r#""results": null"#)),
        Some(Reason::ToolFailed)
    );
    assert_eq!(lint(r#"{"runs": []}"#), Some(Reason::UnknownForm));
    assert_eq!(lint("{}"), Some(Reason::UnknownForm));
    // The rule for this row was never on.
    let format = |text: &str| fault("formatter-differences", "a.sarif", text);
    assert_eq!(format(CLEAN), Some(Reason::NothingShown));
    let on = CLEAN.replace(r#""ruff""#, r#""ruff", "rules": [{"id": "unformatted"}]"#);
    assert_eq!(format(&on), None);
    // A result of another rule shows that a file was read, when it names one.
    let with = |result: &str| {
        let other = on.replace("artifacts", "x");
        other.replace("[],", &format!("[{result}],"))
    };
    let other = found("E501", "a.py", 1, "long");
    assert_eq!(format(&with(&other)), None);
    for nowhere in [
        r#"{"ruleId": "E501", "message": {"text": "long"}}"#,
        r#"{"ruleId": "x", "kind": "notApplicable"}"#,
    ] {
        let reason = Some(Reason::NothingShown);
        assert_eq!(format(&with(nowhere)), reason, "{nowhere}");
    }
    let nothing = r#"{"ruleId": "x", "kind": "notApplicable"}"#;
    let nothing = no_file.replace("[],", &format!("[{nothing}],"));
    assert_eq!(lint(&nothing), Some(Reason::NothingShown));
    let unnamed = CLEAN.replace(r#"{"uri": "a.py"}"#, "{}");
    assert_eq!(lint(&unnamed), Some(Reason::NothingShown));
    // The settings of the tool are no file that it examined, unless the file is that too.
    let with_roles = |roles: &str| {
        let roles = format!(r#"{{"roles": [{roles}], "location""#);
        lint(&CLEAN.replace(r#"{"location""#, &roles))
    };
    let settings = r#""toolSpecifiedConfiguration""#;
    assert_eq!(with_roles(settings), Some(Reason::NothingShown));
    let target = format!(r#"{settings}, "analysisTarget""#);
    assert_eq!(with_roles(&target), None);
    assert_eq!(with_roles(""), None);
    let empty = CLEAN.replace("a.py", "");
    assert_eq!(lint(&empty), Some(Reason::NothingShown));
    // A finding that is gone is about an earlier run.
    let gone = found("E501", "gone.py", 1, "long");
    let gone = gone.replacen('{', r#"{"baselineState": "absent", "#, 1);
    let gone = no_file.replace("[],", &format!("[{gone}],"));
    assert_eq!(lint(&gone), Some(Reason::NothingShown));
}

/// Two tools can write one log, and the work of one says nothing about the other.
#[test]
fn no_run_of_a_log_stands_for_another() {
    let run = |tool: &str, files: &str, results: &str| {
        format!(
            r#"{{"tool": {{"driver": {{"name": "{tool}", "rules": [{{"id": "{tool}-rule"}}]}}}},
            "artifacts": [{files}], "results": [{results}]}}"#
        )
    };
    let both = |row, one: &str, two: &str| {
        let ways = [(one, two), (two, one)].map(|(one, two)| {
            let log = format!(r#"{{"runs": [{one}, {two}]}}"#);
            fault(row, "a.sarif", &log)
        });
        assert_eq!(ways[0], ways[1]);
        ways[0]
    };
    let file = r#"{"location": {"uri": "src/calc.py"}}"#;
    let row = "type-and-lint-findings";
    let (ruff, mypy) = (run("ruff", file, ""), run("mypy", "", ""));
    assert_eq!(both(row, &ruff, &mypy), Some(Reason::NothingShown));
    assert_eq!(both(row, &ruff, &run("mypy", file, "")), None);
    // Neither does a finding.
    let finds = run("ruff", "", &found("E1", "a.py", 1, "m"));
    assert_eq!(both(row, &finds, &mypy), Some(Reason::NothingShown));
    // A row with own rules asks only the tools that have one of them.
    let own = "formatter-differences";
    let format = |files| run("x", files, "").replace("x-rule", "unformatted");
    assert_eq!(both(own, &format(file), &mypy), None);
    assert_eq!(both(own, &format(""), &ruff), Some(Reason::NothingShown));
    assert_eq!(both(own, &ruff, &mypy), Some(Reason::NothingShown));
}

#[test]
fn a_report_that_cannot_be_used_is_left_out() {
    let fixture = Fixture::new("a_report_that_cannot_be_used_is_left_out");
    let row = "type-and-lint-findings";
    let ask = |items: &[&str]| {
        let evidence = ask(&fixture, "tool_reports", row, items);
        assert_eq!(evidence.done, BTreeMap::new());
        evidence.left_out[0].reason()
    };
    assert_eq!(ask(&["report:none.sarif"]), Reason::ToolAbsent);
    assert_eq!(ask(&[]), Reason::ToolAbsent);
    fixture.write("a.log", "all good");
    assert_eq!(ask(&["report:a.log"]), Reason::UnknownForm);
    std::fs::write(fixture.root().join("b.sarif"), b"{\"runs\": \"\xff\"}").unwrap();
    assert_eq!(ask(&["report:b.sarif"]), Reason::NotText);
    std::fs::create_dir(fixture.root().join("c.sarif")).unwrap();
    assert_eq!(ask(&["report:c.sarif"]), Reason::Unreadable);
}

/// One result of `rule` in `path`.
fn found(rule: &str, path: &str, line: u32, words: &str) -> String {
    format!(
        r#"{{"ruleId": "{rule}", "message": {{"text": "{words}"}}, "locations":
        [{{"physicalLocation": {{"artifactLocation": {{"uri": "{path}"}},
        "region": {{"startLine": {line}}}}}}}]}}"#
    )
}

fn log(results: &[String]) -> String {
    let results = format!(r#""results": [{}]"#, results.join(", "));
    CLEAN.replace(r#""results": []"#, &results)
}

/// Each fact as `path:line name = value, base`.
fn facts(fixture: &Fixture, changed: Vec<ChangedLines>) -> Vec<String> {
    let row = ("tool_reports", "type-and-lint-findings");
    let evidence = ask_about(fixture, row, &["report:a.sarif"], changed);
    let word = |fact: &super::super::EvidenceFact| {
        let (path, line) = (fact.path.as_deref().unwrap(), fact.line.unwrap());
        let name = fact.name.as_deref().unwrap();
        format!("{path}:{line} {name} = {}, {:?}", fact.value, fact.base)
    };
    evidence.facts.iter().map(word).collect()
}

fn changed(path: &str, old_path: Option<&str>, lines: &[(u32, u32)]) -> ChangedLines {
    ChangedLines {
        path: path.to_owned(),
        old_path: old_path.map(str::to_owned),
        lines: lines.to_vec(),
    }
}

#[test]
fn an_old_finding_stays_old_when_its_file_moves_or_its_words_change() {
    let fixture = Fixture::new("an_old_finding_stays_old_when_its_file_moves");
    let old = [found("C901", "old.py", 3, "`f` is too complex (11 > 10)")];
    fixture.write("a.base.sarif", &log(&old));
    fixture.write(
        "a.sarif",
        &log(&[found("C901", "new.py", 9, "`f` is too complex (12 > 10)")]),
    );
    let moved = || vec![changed("new.py", Some("old.py"), &[])];
    assert_eq!(facts(&fixture, moved()), ["new.py:9 C901 = 1, Some(1.0)"]);
    // A second one of the kind is new. Its place is the one in the change.
    let both = [
        found("C901", "new.py", 9, "`f`"),
        found("C901", "new.py", 40, "`g`"),
    ];
    fixture.write("a.sarif", &log(&both));
    let change = vec![changed("new.py", Some("old.py"), &[(38, 50)])];
    assert_eq!(facts(&fixture, change), ["new.py:40 C901 = 2, Some(1.0)"]);
}

#[test]
fn what_stands_in_the_change_comes_first() {
    let fixture = Fixture::new("what_stands_in_the_change_comes_first");
    let all = ["far.py", "near.py", "here.py"].map(|path| found("E1", path, 5, "m"));
    fixture.write("a.sarif", &log(&all));
    let change = vec![
        changed("near.py", None, &[(1, 2)]),
        changed("here.py", None, &[(4, 6)]),
    ];
    let first = facts(&fixture, change);
    assert_eq!(
        first,
        [
            "here.py:5 E1 = 1, None",
            "near.py:5 E1 = 1, None",
            "far.py:5 E1 = 1, None"
        ]
    );
}

/// No file of this checkout has such a path, so each finding would be new.
#[test]
fn a_base_report_with_the_paths_of_another_folder_says_nothing() {
    let fixture = Fixture::new("a_base_report_with_the_paths_of_another_folder_says_nothing");
    fixture.write("a.sarif", &log(&[found("E1", "a.py", 5, "m")]));
    let other = found("E1", "file:///elsewhere/a.py", 5, "m");
    fixture.write("a.base.sarif", &log(&[other]));
    assert_eq!(facts(&fixture, Vec::new()), ["a.py:5 E1 = 1, None"]);
}

#[test]
fn an_accepted_or_gone_finding_does_not_count() {
    let fixture = Fixture::new("an_accepted_or_gone_finding_does_not_count");
    let result = |more: &str| format!(r#"{{"ruleId": "A1", "message": {{"text": "m"}}{more}}}"#);
    let results = [
        result(""),
        result(""),
        result(r#", "kind": "pass""#),
        result(r#", "baselineState": "absent""#),
        result(r#", "suppressions": [{"kind": "inSource"}]"#),
        result(r#", "suppressions": [{"kind": "external", "status": "rejected"}]"#),
    ];
    fixture.write(
        "a.sarif",
        &CLEAN.replace("[]", &format!("[{}]", results.join(", "))),
    );
    let evidence = ask(
        &fixture,
        "tool_reports",
        "type-and-lint-findings",
        &["report:a.sarif"],
    );
    // The same words in the same file are one fact with its count.
    let facts: Vec<_> = evidence
        .facts
        .iter()
        .map(|fact| (fact.value, fact.base))
        .collect();
    assert_eq!(facts, [(3.0, None)]);
}

#[test]
fn a_property_that_nobody_declared_or_that_is_missing_opens_the_row() {
    let fixture = Fixture::new("a_property_that_nobody_declared_or_that_is_missing_opens_the_row");
    let end = r#"{"type": "info", "property": "p", "used": 9, "discarded": 1}"#;
    fixture.write("a.jsonl", end);
    let ask = |items: &[&str]| {
        let evidence = ask(&fixture, "test_reports", "broken-properties", items);
        let left = evidence.left_out.iter();
        left.map(|own| (own.item.clone(), own.reason()))
            .collect::<Vec<_>>()
    };
    assert_eq!(ask(&["report:a.jsonl", "property:p"]), []);
    let nothing = ("property:*".to_owned(), Reason::NothingDeclared);
    assert_eq!(ask(&["report:a.jsonl"]), [nothing]);
    let missing = ("property:q".to_owned(), Reason::NotReported);
    assert_eq!(
        ask(&["report:a.jsonl", "property:p", "property:q"]),
        [missing]
    );
}

#[test]
fn totals_that_do_not_fit_the_inputs_are_a_cut() {
    let line = r#"{"type": "test_case", "property": "p", "status": "passed", "features": {}}"#;
    let end = |used: u32| {
        format!(r#"{{"type": "info", "property": "p", "used": {used}, "discarded": 0}}"#)
    };
    for (used, wanted) in [(2, None), (3, Some(Reason::ReportCut))] {
        let fixture = Fixture::new("totals_that_do_not_fit_the_inputs_are_a_cut");
        fixture.write("a.jsonl", &format!("{line}\n{line}\n{}\n", end(used)));
        let items = ["report:a.jsonl", "property:p"];
        let evidence = ask(&fixture, "test_reports", "broken-properties", &items);
        assert_eq!(
            evidence.left_out.first().map(super::super::LeftOut::reason),
            wanted
        );
    }
}

#[test]
fn a_test_without_a_time_opens_the_row() {
    let text = r#"<testsuite tests="1"><testcase name="a" time="0.1"/></testsuite>"#;
    assert_eq!(fault("test-time", "a.xml", text), None);
    let without = text.replace(r#" time="0.1""#, "");
    assert_eq!(
        fault("test-time", "a.xml", &without),
        Some(Reason::PartUnread)
    );
    let none = r#"<testsuite tests="0"></testsuite>"#;
    assert_eq!(fault("test-time", "a.xml", none), Some(Reason::PartUnread));
}

/// The cases of one suite say nothing about those that another one says it had.
#[test]
fn no_suite_stands_for_another() {
    let full = r#"<testsuite tests="1"><testcase name="a" time="0.1"/></testsuite>"#;
    for (other, wanted) in [
        (
            r#"<testsuite tests="2"></testsuite>"#,
            Some(Reason::PartUnread),
        ),
        (r#"<testsuite tests="2"/>"#, Some(Reason::PartUnread)),
        (r#"<testsuite tests=" 2 "/>"#, Some(Reason::PartUnread)),
        (r#"<testsuite tests="x"/>"#, Some(Reason::PartUnread)),
        (r"<testsuite/>", None),
        // A package without tests, and a skipped test.
        (r#"<testsuite tests="0"/>"#, None),
        (
            r#"<testsuite tests="1"><testcase name="b"><skipped/></testcase></testsuite>"#,
            None,
        ),
    ] {
        for all in [[full, other], [other, full]] {
            let text = format!("<testsuites>{}</testsuites>", all.concat());
            assert_eq!(fault("test-time", "a.xml", &text), wanted, "{text}");
        }
    }
}

#[test]
fn both_checkers_say_how_much_is_known() {
    let fixture = Fixture::new("both_checkers_say_how_much_is_known");
    fixture.write("a.json", r#"{"correctCount": 9, "totalCount": 10}"#);
    fixture.write(
        "b.json",
        r#"{"typeCompleteness": {"exportedSymbolCounts":
            {"withKnownType": 6, "withAmbiguousType": 1, "withUnknownType": 1}}}"#,
    );
    fixture.write("c.json", r#"{"correctCount": 9}"#);
    let items = ["report:a.json", "report:b.json", "report:c.json"];
    let evidence = ask(&fixture, "tool_reports", "type-coverage", &items);
    let values: Vec<f64> = evidence.facts.iter().map(|fact| fact.value).collect();
    assert_eq!(values, [9.0, 10.0, 6.0, 8.0]);
    assert_eq!(evidence.left_out.len(), 1);
    assert!(Path::new(&evidence.left_out[0].item).ends_with("c.json"));
}

/// Silence about a report that is cut would pass for a look-alike.
#[test]
fn a_probe_with_a_cut_report_has_no_answer() {
    let fixture = Fixture::new("a_probe_with_a_cut_report_has_no_answer");
    let room = Room::open(fixture.root()).unwrap();
    let end = r#"{"type": "info", "property": "p", "used": 9, "discarded": 1}"#;
    let line = r#"{"type": "test_case", "property": "p", "status": "passed"}"#;
    let row = "broken-properties";
    let probes = [("whole", end), ("cut", line)].map(|(id, text)| {
        let folder = room.folder().join(id);
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("a.jsonl"), text).unwrap();
        RequestProbe {
            row: row.to_owned(),
            id: id.to_owned(),
            folder: id.to_owned(),
        }
    });
    let request = Request {
        probes: probes.to_vec(),
        ..question(&room, "test_reports", row)
    };
    let adapter = ADAPTERS.iter().find(|own| own.name() == "test_reports");
    let evidence = adapter.unwrap().run(&request, &room).unwrap();
    let answered: Vec<&String> = evidence.probe_facts.keys().collect();
    assert_eq!(answered, ["whole"]);
}

#[test]
fn the_base_is_covered_only_when_each_fact_brings_it() {
    let fixture = Fixture::new("the_base_is_covered_only_when_each_fact_brings_it");
    fixture.write("a.json", r#"{"correctCount": 9, "totalCount": 10}"#);
    let row = "type-coverage";
    let read = || ask(&fixture, "tool_reports", row, &["report:a.json"]);
    let alone = read();
    fixture.write("a.base.json", r#"{"correctCount": 9, "totalCount": 10}"#);
    let both = read();
    let catalog = crate::measures::Catalog::load().unwrap();
    let known = catalog.find(row).unwrap();
    assert_ne!(alone.coverage(known), both.coverage(known));
    // A row with a limit of its own compares nothing.
    let fixed = catalog.find("test-time").unwrap();
    assert_eq!(
        alone.coverage(fixed),
        Coverage::new(
            SideCoverage::new(
                BitSet::default(),
                BitSet::default(),
                Vec::new(),
                LinkCount::default()
            ),
            BaseCoverage::NotNeeded,
            Origin::Fresh
        )
    );
    let bases: Vec<_> = both.facts.iter().map(|fact| fact.base).collect();
    assert_eq!(bases, [Some(9.0), Some(10.0)]);
}

#[test]
fn a_coverage_report_goes_to_the_rows_about_coverage_only() {
    let rows = [
        "line-coverage",
        "error-paths-tested",
        "function-coverage",
        "branch-coverage",
        "crap",
    ];
    for path in ["out/lcov.info", "a.lcov", "cover.out"] {
        assert!(rows.iter().all(|row| super::can_read(row, path)), "{path}");
        assert!(!super::can_read("useless-operations", path), "{path}");
    }
    assert!(!super::can_read("crap", "out/lint.sarif"));
}

mod unused;

const WAIT: &str = "lock-across-wait";
const WAIT_LINT: &str = "clippy::await_holding_lock";

fn clippy(results: &[String]) -> String {
    log(results).replace("a.py", "src/a.rs").replace(
        r#""ruff""#,
        r#""clippy", "rules": [{"id":"clippy::await_holding_lock"}]"#,
    )
}

#[test]
fn the_guard_report_compares_the_count_in_each_rust_file() {
    let dir = Fixture::new("guard_report_comparison");
    let at = |line| found(WAIT_LINT, "src/a.rs", line, "guard held");
    let other = found("clippy::type_complexity", "src/b.rs", 5, "other");
    dir.write("guard.sarif", &clippy(&[at(3), other, at(7)]));
    dir.write("guard.base.sarif", &clippy(&[at(2)]));
    let report = ask(&dir, "tool_reports", WAIT, &["report:guard.sarif"]);
    assert!(report.left_out.is_empty(), "{report:?}");
    let [hit] = report.facts.as_slice() else {
        panic!("{report:?}")
    };
    assert_eq!(hit.path.as_deref(), Some("src/a.rs"));
    assert_eq!(hit.line, Some(3));
    assert_eq!(hit.value, 2.0);
    assert_eq!(hit.base, Some(1.0));
}

#[test]
fn a_clean_lock_report_needs_the_clippy_rule_and_an_examined_rust_file() {
    let check = |text: &str| fault(WAIT, "guard.sarif", text);
    let ok = clippy(&[]);
    assert_eq!(check(&ok), None);
    for text in [
        ok.replace(WAIT_LINT, "clippy::other"),
        ok.replace(r#""clippy""#, r#""rustc""#),
        ok.replace("src/a.rs", "notes.txt"),
        ok.replace("artifacts", "other"),
        ok.replace("true", "false"),
        ok.replace("executionSuccessful", "other"),
        ok.replace(r#""results": []"#, r#""results": null"#),
    ] {
        assert!(check(&text).is_some(), "{text}");
    }
}

#[test]
fn a_missing_location_does_not_clear_a_lock_report() {
    for entry in [
        found(WAIT_LINT, "src/a.rs", 0, "missing line"),
        found(WAIT_LINT, "notes.txt", 1, "wrong file"),
        found(WAIT_LINT, "", 3, "missing source"),
        found(WAIT_LINT, "src/a.rs", 2, "missing location").replace("locations", "lost"),
    ] {
        assert!(fault(WAIT, "guard.sarif", &clippy(&[entry])).is_some());
    }
}

#[test]
fn an_explicitly_disabled_guard_check_cannot_show_a_clean_file() {
    let descriptor = format!(r#"{{"id":"{WAIT_LINT}"}}"#);
    let ok = clippy(&[]);
    let off = ok.replace(
        &descriptor,
        &format!(r#"{{"id":"{WAIT_LINT}","defaultConfiguration":{{"enabled":false}}}}"#),
    );
    let override_off=ok.replace(r#""executionSuccessful": true"#,&format!(r#""executionSuccessful": true, "ruleConfigurationOverrides":[{{"descriptor":{descriptor},"configuration":{{"enabled":false}}}}]"#));
    for text in [off, override_off] {
        assert!(fault(WAIT, "guard.sarif", &text).is_some(), "{text}");
    }
}

#[test]
fn an_indexed_guard_diagnostic_has_to_resolve() {
    let result = found(WAIT_LINT, "src/a.rs", 4, "guard");
    let id = format!(r#""ruleId": "{WAIT_LINT}""#);
    let dir = Fixture::new("guard_report_indexes");
    for reference in [r#""rule":{"index":0}"#, r#""ruleIndex":0"#] {
        dir.write("guard.sarif", &clippy(&[result.replace(&id, reference)]));
        let report = ask(&dir, "tool_reports", WAIT, &["report:guard.sarif"]);
        assert_eq!(report.facts.len(), 1, "{report:?}");
        assert_eq!(report.facts[0].base, None);
    }
}

#[test]
fn missing_and_contradictory_lint_ids_leave_a_gap() {
    let result = found(WAIT_LINT, "src/a.rs", 4, "guard");
    let id = format!(r#""ruleId": "{WAIT_LINT}""#);
    for reference in [
        r#""ruleIndex":12"#,
        r#""rule":{}"#,
        r#""ruleId":"other","ruleIndex":0"#,
        r#""ruleIndex":"0""#,
    ] {
        let text = clippy(&[result.replace(&id, reference)]);
        assert!(fault(WAIT, "guard.sarif", &text).is_some(), "{text}");
    }
}

#[test]
fn a_rust_file_from_another_checkout_cannot_support_a_guard_comparison() {
    for uri in [
        "../other/a.rs",
        "file:///elsewhere/a.rs",
        "https://example.invalid/a.rs",
        "src/../other.rs",
    ] {
        let text = clippy(&[]).replace("src/a.rs", uri);
        assert!(fault(WAIT, "guard.sarif", &text).is_some(), "{text}");
        let report = clippy(&[found(WAIT_LINT, uri, 4, "guard")]);
        assert!(fault(WAIT, "guard.sarif", &report).is_some(), "{report}");
    }
}

#[test]
fn guard_paths_need_one_spelling_and_a_known_base() {
    let entry = found(WAIT_LINT, "src/a.rs", 4, "guard");
    for uri in [
        r#""uri": "src/a.rs","uriBaseId":"OTHER""#,
        r#""uri": "src/./a.rs""#,
        r#""uri": "src//a.rs""#,
    ] {
        let path = r#""uri": "src/a.rs""#;
        let text = clippy(&[]).replace(path, uri);
        assert!(fault(WAIT, "guard.sarif", &text).is_some(), "{text}");
        let report = clippy(&[entry.replace(path, uri)]);
        assert!(fault(WAIT, "guard.sarif", &report).is_some(), "{report}");
    }
}
