//! Reuse of a current diagnosis alongside the source comparison.
use super::{Evidence, Fixture, Reason, ask, fault};
use crate::engine::answer::{Newness, Outcome};
use crate::measures::{Catalog, UNITS};
use crate::parsers::facts::{Beside, Case};

const LINT: &str = "type-and-lint-findings";
const TSC: &str = "core.ts(1,10): error TS6133: 'lost' is declared but its value is never read.\n";
const VULTURE: &str = "core.py:1: unused function '_lost' (60% confidence)\n";

fn result(row: &str, path: &str, before: &str, head: &str, evidence: &Evidence) -> Outcome {
    let files = |text: &str| [(path.to_string(), text.to_string())].into_iter().collect();
    let case = Case {
        base: Some(files(before)),
        files: files(head),
        ..Case::default()
    };
    judged_case(row, &case, evidence)
}

fn judged_case(row: &str, case: &Case, evidence: &Evidence) -> Outcome {
    let catalog = Catalog::load().unwrap();
    let row = catalog.find(row).unwrap();
    let unit = UNITS
        .iter()
        .find(|e| e.unit.name() == row.unit)
        .unwrap()
        .unit;
    case.judge(
        row,
        unit,
        Beside {
            evidence: Some(evidence),
            ..Beside::NOTHING
        },
    )
    .unwrap()
    .outcome
}

#[test]
fn existing_reports_are_matched_to_the_right_definition() {
    let fixture = Fixture::new("unused_in_existing_reports");
    let reports = [
        (
            "check.vulture.txt",
            VULTURE,
            "core.py",
            "def _lost(): pass",
            "vulture",
        ),
        (
            "check.tsc.txt",
            TSC,
            "core.ts",
            "function lost() {}",
            "TS6133",
        ),
        (
            "check.deadcode.txt",
            "core.go:2:6: unreachable func: lost\n",
            "core.go",
            "package main\nfunc lost() {}",
            "deadcode",
        ),
        (
            "check.sarif",
            r#"{"runs":[{"tool":{"driver":{"name":"clippy"}},"results":[{"ruleId":"dead_code","message":{"text":"unused function"},"locations":[{"physicalLocation":{"artifactLocation":{"uri":"lib.rs"},"region":{"startLine":1}}}]}]}]}"#,
            "lib.rs",
            "fn lost() {}",
            "dead_code",
        ),
    ];
    for (name, text, path, code, rule) in reports {
        assert!(super::super::can_read(LINT, name), "{name}");
        fixture.write(name, text);
        let evidence = ask(&fixture, "tool_reports", LINT, &[&format!("report:{name}")]);
        assert_eq!(evidence.left_out, []);
        let answer = result(
            "unused-code",
            path,
            if path == "core.go" {
                "package main"
            } else {
                ""
            },
            code,
            &evidence,
        );
        let Outcome::Found { rows, .. } = answer else {
            panic!("{answer:?}")
        };
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].1, Newness::New);
        assert_eq!(rows[0].0.also_reported_by, Some(rule), "{rows:?}");
    }
}

#[test]
fn an_orphan_needs_a_former_caller_even_when_the_report_names_it() {
    let fixture = Fixture::new("lost_in_report");
    fixture.write("read.tsc.txt", TSC);
    let evidence = ask(&fixture, "tool_reports", LINT, &["report:read.tsc.txt"]);
    let head = "function lost() {}";
    let check = |old| result("orphans-of-change", "core.ts", old, head, &evidence);
    let Outcome::Found { rows, .. } = check("function lost() {} lost();") else {
        panic!()
    };
    assert_eq!(rows[0].0.also_reported_by, Some("TS6133"), "{rows:?}");
    assert!(matches!(check(head), Outcome::Clear { .. }));
    let live = result(
        "unused-code",
        "core.ts",
        "",
        "function lost() {} lost();",
        &evidence,
    );
    assert!(matches!(live, Outcome::Clear { .. }));
}

#[test]
fn a_cut_empty_or_unrecognized_log_cannot_clear_a_check() {
    for (name, text, reason) in [
        ("scan.vulture.txt", "", Reason::NothingShown),
        (
            "scan.vulture.txt",
            "module.py:2: unused function 'f' (",
            Reason::ReportCut,
        ),
        (
            "scan.tsc.txt",
            "core.ts(2): error TS6133: 'f' is declared",
            Reason::ReportCut,
        ),
        ("scan.deadcode.txt", "something else\n", Reason::UnknownForm),
        (
            "scan.tsc.txt",
            "core.ts(0,2): error TS6133: 'lost' is declared but its value is never read.\n",
            Reason::UnknownForm,
        ),
    ] {
        assert_eq!(fault(LINT, name, text), Some(reason), "{name}");
    }
    assert!(!super::super::can_read(LINT, "plain.txt"));
}

#[test]
fn facts_from_a_stale_or_missing_report_are_never_used() {
    use crate::adapters::{ADAPTERS, OldReports, Room};
    let fixture = Fixture::new("unused_old_report");
    let room = Room::open(fixture.root()).unwrap();
    let mut request = super::question(&room, "tool_reports", LINT);
    let path = fixture.root().join("scan.vulture.txt");
    let item = format!("report:{}", path.display());
    request.items.insert(LINT.to_owned(), vec![item.clone()]);
    let adapter = ADAPTERS
        .iter()
        .find(|own| own.name() == "tool_reports")
        .unwrap();
    let ask = || adapter.run(&request, &room).unwrap();
    assert_eq!(ask().left_out[0].reason(), Reason::ToolAbsent);
    fixture.write("scan.vulture.txt", VULTURE);
    let mut evidence = ask();
    assert_eq!(evidence.facts.len(), 1);
    evidence.forget(
        &request,
        &OldReports {
            head: vec![item],
            base: vec![],
        },
    );
    assert_eq!(evidence.left_out[0].reason(), Reason::OldReport);
    let got = result("unused-code", "core.py", "", "def _lost(): pass", &evidence);
    let Outcome::Found { rows, .. } = got else {
        panic!("{got:?}")
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0.also_reported_by, None);
}

#[test]
fn an_optional_report_preserves_the_key_of_a_saved_review() {
    use crate::ledger::verdicts::FindingKey;
    use crate::measures::MeasureId;

    let fixture = Fixture::new("stable_unused_review");
    fixture.write("read.tsc.txt", TSC);
    let mut evidence = ask(&fixture, "tool_reports", LINT, &["report:read.tsc.txt"]);
    let key = |report: &Evidence| {
        let row = MeasureId("unused-code");
        let answer = result(row.0, "core.ts", "", "function lost() {}", report);
        let Outcome::Found { rows, .. } = answer else {
            panic!("{answer:?}")
        };
        assert_eq!(rows.len(), 1);
        FindingKey::new(row, &rows[0].0)
    };
    let with_report = key(&evidence);
    evidence.facts.clear();
    assert_eq!(key(&evidence), with_report);
}

#[test]
fn a_current_junit_record_can_keep_a_generated_test_alive() {
    let fixture = Fixture::new("evidence_for_removed_test");
    let row = "requirement-test-links";
    let before = "def shelf(): return 1\ndef test_shelf(): assert shelf() == 1";
    let check = |file: &str| {
        fixture.write("read.xml",&format!(r#"<testsuite tests="1"><testcase file="{file}" classname="feature" name="test_shelf"/></testsuite>"#));
        let evidence = ask(&fixture, "test_reports", row, &["report:read.xml"]);
        assert_eq!(evidence.left_out, []);
        assert_eq!(evidence.facts.len(), 1);
        result("repair-by-removal", "feature.py", before, "", &evidence)
    };
    let other = check("other.py");
    assert!(matches!(other, Outcome::Found { .. }), "{other:?}");
    let kept = check("feature.py");
    assert!(matches!(kept, Outcome::Clear { .. }), "{kept:?}");
}

const API: &str = "- Api: changed from func(int, int) int to func(int) int\n";

#[test]
fn a_go_diagnosis_is_about_one_package_and_one_symbol() {
    let fixture = Fixture::new("existing_go_api");
    let name = "core/check.apidiff.txt";
    assert!(super::super::can_read(LINT, name));
    fixture.write(name, API);
    let mut evidence = ask(
        &fixture,
        "tool_reports",
        LINT,
        &["report:core/check.apidiff.txt"],
    );
    assert_eq!(evidence.left_out, []);
    assert_eq!(evidence.facts.len(), 1);
    let item = "report:core/check.apidiff.txt";
    evidence.facts[0].item = item.to_owned();
    evidence.done.insert(LINT.to_owned(), vec![item.to_owned()]);
    let check = |path: &str, symbol: &str, report: &Evidence| {
        let a = "package core\nfunc Api(n, step int) int { return n }".replace("Api", symbol);
        let b = "package core\nfunc Api(n int) int { return n }".replace("Api", symbol);
        let answer = result("breaking-interface-change", path, &a, &b, report);
        let Outcome::Found { rows, .. } = answer else {
            panic!("{answer:?}")
        };
        assert_eq!(rows.len(), 1);
        rows[0].0.also_reported_by
    };
    assert_eq!(check("core/a.go", "Api", &evidence), Some("apidiff"));
    assert_eq!(check("other/a.go", "Api", &evidence), None);
    assert_eq!(check("core/a.go", "Api2", &evidence), None);
    evidence.done.clear();
    assert_eq!(check("core/a.go", "Api", &evidence), None);
}

#[test]
fn an_incomplete_api_listing_cannot_confirm_a_change() {
    for (text, reason) in [
        ("", Reason::NothingShown),
        (API.trim_end(), Reason::ReportCut),
        ("- Api: changed from func(int) to \n", Reason::UnknownForm),
        ("Api: removed\n", Reason::UnknownForm),
        ("- Api: removed\ntrailing diagnostic\n", Reason::UnknownForm),
    ] {
        assert_eq!(
            fault(LINT, "scan.apidiff.txt", text),
            Some(reason),
            "{text:?}"
        );
    }
}

#[test]
fn a_completed_buf_diagnosis_confirms_the_same_message_field() {
    let fixture = Fixture::new("buf_existing_report");
    let file = "changes.buf.txt";
    let text = concat!(
        r#"{"path":"api/item.proto","start_line":2,"start_column":1,"end_line":2,"end_column":43,"type":"FIELD_NO_DELETE","message":"Previously present field \"2\" with name \"label\" on message \"Item\" was deleted."}"#,
        "\n"
    );
    fixture.write(file, text);
    let evidence = ask(&fixture, "tool_reports", LINT, &["report:changes.buf.txt"]);
    let old = "syntax = \"proto3\";\nmessage Item { int32 id = 1; string label = 2; }";
    let now = "syntax = \"proto3\";\nmessage Item { int32 id = 1; }";
    let check = |source: &str, facts: &Evidence| {
        let got = result("breaking-contract", source, old, now, facts);
        let Outcome::Found { rows, .. } = got else {
            panic!("{got:?}")
        };
        rows[0].0.also_reported_by
    };
    assert_eq!(check("api/item.proto", &evidence), Some("buf"));
    assert_eq!(check("api/other.proto", &evidence), None);
    let mut partial = evidence;
    partial.done.clear();
    assert_eq!(check("api/item.proto", &partial), None);
    for changed in [
        text.replace("label", "description"),
        text.replace("Item", "Other"),
        text.replace("FIELD_NO_DELETE", "FIELD_SAME_TYPE"),
    ] {
        fixture.write(file, &changed);
        let different = ask(&fixture, "tool_reports", LINT, &["report:changes.buf.txt"]);
        assert_eq!(check("api/item.proto", &different), None);
    }
    assert_eq!(fault(LINT, file, text.trim_end()), Some(Reason::ReportCut));
    assert_eq!(fault(LINT, file, ""), Some(Reason::NothingShown));
}

#[test]
fn rust_removals_need_a_complete_report_for_the_same_library() {
    let fixture = Fixture::new("rust_report");
    let file = "stock/check.semver.txt";
    let item = "report:stock/check.semver.txt";
    let text = concat!(
        "\n--- failure function_missing: pub fn removed or renamed ---\n\n",
        "Description:\nA publicly-visible function cannot be imported by its prior path.\n",
        "        ref: https://doc.rust-lang.org/cargo/reference/semver.html#item-remove\n",
        "       impl: https://github.com/obi1kenobi/cargo-semver-checks/tree/v0.52.0/src/lints/function_missing.ron\n",
        "\nFailed in:\n  function stock::fold, previously in file /tmp/old/src/lib.rs:1\n"
    );
    fixture.write(file, text);
    let mut evidence = ask(&fixture, "tool_reports", LINT, &[item]);
    assert_eq!(evidence.facts.len(), 1);
    evidence.facts[0].item = item.to_owned();
    evidence.done.insert(LINT.to_owned(), vec![item.to_owned()]);
    let check = |path: &str, symbol: &str, report: &Evidence| {
        let old = format!("pub fn {symbol}() {{}}\npub fn keep() {{}}");
        let files = |source: &str| {
            [
                (path.to_owned(), source.to_owned()),
                (
                    "stock/Cargo.toml".to_owned(),
                    "[package]\nname='stock'\nversion='1.0.0'".to_owned(),
                ),
            ]
            .into_iter()
            .collect()
        };
        let case = Case {
            base: Some(files(&old)),
            files: files("pub fn keep() {}"),
            ..Case::default()
        };
        let answer = judged_case("breaking-interface-change", &case, report);
        let Outcome::Found { rows, .. } = answer else {
            panic!("{answer:?}")
        };
        rows[0].0.also_reported_by
    };
    assert_eq!(
        check("stock/src/lib.rs", "fold", &evidence),
        Some("cargo-semver-checks")
    );
    assert_eq!(check("other/src/lib.rs", "fold", &evidence), None);
    assert_eq!(check("stock/src/lib.rs", "subtract", &evidence), None);
    fixture.write(file, &text.replace("stock::fold", "other::fold"));
    let mut other = ask(&fixture, "tool_reports", LINT, &[item]);
    other.facts[0].item = item.to_owned();
    other.done.insert(LINT.to_owned(), vec![item.to_owned()]);
    assert_eq!(check("stock/src/lib.rs", "fold", &other), None);
    evidence.done.clear();
    assert_eq!(check("stock/src/lib.rs", "fold", &evidence), None);
    assert_eq!(fault(LINT, file, text.trim_end()), Some(Reason::ReportCut));
    for malformed in [
        text.replace("function_missing", "trait_missing"),
        text.replace("stock::fold", "stock::inner::fold"),
        text.replace(":1\n", ":0\n"),
        format!("{text}another diagnostic\n"),
    ] {
        assert_eq!(fault(LINT, file, &malformed), Some(Reason::UnknownForm));
    }
}

#[test]
fn buf_type_changes_must_agree_in_both_directions() {
    let fixture = Fixture::new("buf_type_report");
    let text = concat!(
        r#"{"path":"item.proto","start_line":2,"type":"FIELD_SAME_TYPE","message":"Field \"2\" with name \"label\" on message \"Item\" changed type from \"string\" to \"int64\"."}"#,
        "\n"
    );
    fixture.write("read.buf.txt", text);
    let evidence = ask(&fixture, "tool_reports", LINT, &["report:read.buf.txt"]);
    let check = |left: &str, right: &str| {
        let msg = |t: &str| format!("syntax = \"proto3\";\nmessage Item {{ {t} label = 2; }}");
        let answer = result(
            "breaking-contract",
            "item.proto",
            &msg(left),
            &msg(right),
            &evidence,
        );
        let Outcome::Found { rows, .. } = answer else {
            panic!("{answer:?}")
        };
        rows[0].0.also_reported_by
    };
    assert_eq!(check("string", "int64"), Some("buf"));
    assert_eq!(check("int64", "string"), None);
    assert_eq!(check("string", "repeated string"), None);
}

#[test]
fn avro_is_bound_to_the_exact_writer_and_reader() {
    let fixture = Fixture::new("avro_evidence");
    let file = "read.messages.txt";
    let old = r#"{"type":"record","name":"Item","fields":[]}"#;
    let new = r#"{"type":"record","name":"Item","fields":[{"name":"tag","type":"string"}]}"#;
    let line = |a: &str, b: &str| {
        let digest = |s: &str| crate::sha256::hex(s.as_bytes());
        format!(
            "{}\n",
            serde_json::json!({"writer":digest(a),"reader":digest(b),"tool":"avro-1.12.1","result":"incompatible"})
        )
    };
    let files = |schema: &str| {
        [
            ("item.avsc".to_owned(), schema.to_owned()),
            (
                "harness/declared.toml".to_owned(),
                "[[message]]\nname='event'\npath='item.avsc'\nlevel='backward'".to_owned(),
            ),
        ]
        .into_iter()
        .collect()
    };
    let case = Case {
        base: Some(files(old)),
        files: files(new),
        ..Case::default()
    };
    let check = |data: &str| {
        fixture.write(file, data);
        let facts = ask(
            &fixture,
            "tool_reports",
            LINT,
            &["report:read.messages.txt"],
        );
        judged_case("message-schema-compatibility", &case, &facts)
    };
    let text = line(old, new);
    let broken = check(&text);
    assert!(
        matches!(&broken,Outcome::Found{rows,open,..} if rows.len()==1&&open.is_empty()),
        "{broken:?}"
    );
    let mut both = case.clone();
    for set in [&mut both.files, both.base.as_mut().unwrap()] {
        let config = set.get_mut("harness/declared.toml").unwrap();
        *config = config.replace("backward", "full");
    }
    fixture.write(file, &text);
    let partial = ask(
        &fixture,
        "tool_reports",
        LINT,
        &["report:read.messages.txt"],
    );
    let known = judged_case("message-schema-compatibility", &both, &partial);
    assert!(
        matches!(&known,Outcome::Found{rows,open,..} if rows.len()==1&&!open.is_empty()),
        "{known:?}"
    );
    for data in [
        line(new, old),
        line(old, &format!("{new} ")),
        text.repeat(2),
        text.trim_end().to_owned(),
        text.replace("avro-1.12.1", "avro-0"),
        text.replace("incompatible", "unknown"),
    ] {
        let got = check(&data);
        assert!(
            matches!(got, Outcome::Unknown { .. } | Outcome::NoneNew { .. }),
            "{got:?}"
        );
    }
}
