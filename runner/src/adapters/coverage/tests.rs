//! The adapter reads what coverage tools write, and says so when it cannot.

use std::collections::BTreeMap;

use super::super::{ADAPTERS, ChangedLines, Evidence, Request, RequestProbe, Room};
use crate::engine::answer::Reason;
use crate::fixture::Fixture;

/// The row that also reads the branches.
const ROW: &str = "branch-coverage";

const LCOV: &str = "TN:\nSF:src/a.py\nFN:1,2,one\nFNDA:0,one\nDA:1,1\nDA:2,0,checksum\n\
                    BRDA:2,0,to 3,-\nBRDA:2,0,to 4,1\nLF:2\nend_of_record\n";

fn ask(fixture: &Fixture, items: &[&str], changed: &[&str]) -> Evidence {
    // As in a run: the room of a request lies three folders below the root.
    let rooms = fixture.root().join(".artifacts/adapters");
    std::fs::create_dir_all(&rooms).unwrap();
    let room = Room::open(&rooms).unwrap();
    let place = |name: &&str| format!("report:{}", fixture.root().join(name).display());
    let request = Request {
        format: 1,
        id: String::new(),
        adapter: "coverage".to_owned(),
        tree: String::new(),
        bases: Vec::new(),
        changed: changed
            .iter()
            .map(|path| ChangedLines {
                path: (*path).to_owned(),
                old_path: None,
                lines: vec![(1, 9)],
            })
            .collect(),
        rows: vec![ROW.to_owned()],
        items: BTreeMap::from([(ROW.to_owned(), items.iter().map(place).collect())]),
        probes: Vec::new(),
        seed: 1,
        deadline_s: 60,
        folder: room.folder().display().to_string(),
        label: String::new(),
    };
    let mut adapters = ADAPTERS.iter();
    let adapter = adapters.find(|own| own.name() == "coverage").unwrap();
    adapter.run(&request, &room).unwrap()
}

fn seen(evidence: &Evidence) -> Vec<String> {
    let line = |fact: &super::EvidenceFact| {
        let [path, unit, name] = [&fact.path, &fact.unit, &fact.name]
            .map(|text| text.as_deref().unwrap_or("-").to_owned());
        format!("{path}:{} {unit} {name} {}", fact.line.unwrap(), fact.value)
    };
    evidence.facts.iter().map(line).collect()
}

/// Why the only report was left out, or `None` when it was read.
fn fault(name: &str, text: &str) -> Option<Reason> {
    let fixture = Fixture::new(&format!("coverage_fault_{name}"));
    fixture.write("go.mod", "module example.com/a\n");
    fixture.write("cover.info", text);
    let evidence = ask(&fixture, &["cover.info"], &["src/a.py"]);
    let left = evidence.left_out.first().map(super::LeftOut::reason);
    assert_eq!(left.is_none(), evidence.done.contains_key(ROW), "{name}");
    assert!(left.is_none() || evidence.facts.is_empty(), "{name}");
    left
}

#[test]
fn it_says_what_an_lcov_report_says() {
    let fixture = Fixture::new("coverage_lcov");
    fixture.write("src/a.py", "def one():\n    pass\n");
    fixture.write("cover.info", LCOV);
    let evidence = ask(&fixture, &["cover.info"], &["src/a.py"]);
    let wanted = [
        "src/a.py:1 ran - 1",
        "src/a.py:2 missed - 1",
        "src/a.py:1 function - 0",
        "src/a.py:2 branch 0,to 3 0",
        "src/a.py:2 branch 0,to 4 1",
    ];
    assert_eq!(seen(&evidence), wanted);
    // A file that did not change is no part of the answer.
    let other = ask(&fixture, &["cover.info"], &["src/b.py"]);
    assert_eq!(seen(&other), [""; 0]);
    assert!(other.done.contains_key(ROW));
}

#[test]
fn functions_of_both_forms_are_known_and_two_with_one_name_are_not() {
    let fixture = Fixture::new("coverage_functions");
    fixture.write("a.ts", "");
    let ask = |text: &str| {
        let text = format!("SF:a.ts\n{text}end_of_record\n");
        fixture.write("cover.info", &text);
        seen(&ask(&fixture, &["cover.info"], &["a.ts"]))
    };
    let new = ask("FNL:0,4,9\nFNA:0,2,one\nFNL:1,7\nFNA:1,0,two, three\n");
    assert_eq!(new, ["a.ts:4 function - 1", "a.ts:7 function - 0"]);
    let twice = ask("FN:4,(empty)\nFN:7,(empty)\nFNDA:1,(empty)\nFNDA:0,(empty)\n");
    assert_eq!(twice, [""; 0]);
}

#[test]
fn a_go_profile_names_files_by_their_module() {
    let fixture = Fixture::new("coverage_go");
    fixture.write(
        "svc/go.mod",
        "module example.com/shop/v2 // the shop\n\ngo 1.25\n",
    );
    let profile = "mode: count\n\
                   example.com/shop/v2/pay/pay.go:4.20,5.13 1 2\n\
                   example.com/shop/v2/pay/pay.go:5.13,7.3 1 0\n\
                   example.com/shop/v2/pay/pay.go:9.1,9.2 0 0\n\
                   example.com/other/a.go:1.1,2.2 1 1\n";
    fixture.write("svc/out/cover.out", profile);
    let evidence = ask(&fixture, &["svc/out/cover.out"], &["svc/pay/pay.go"]);
    let wanted = ["svc/pay/pay.go:4 ran - 2", "svc/pay/pay.go:6 missed - 2"];
    assert_eq!(seen(&evidence), wanted);
}

#[test]
fn paths_are_found_from_the_folder_of_the_tool() {
    let fixture = Fixture::new("coverage_paths");
    fixture.write("web/src/a.ts", "");
    let full = fixture.root().join("web/src/a.ts");
    for written in [
        "src/a.ts",
        "./src/../src/a.ts",
        "web/src/a.ts",
        full.to_str().unwrap(),
    ] {
        let text = format!("SF:{written}\nDA:1,1\nend_of_record\n");
        fixture.write("web/coverage/lcov.info", &text);
        let evidence = ask(&fixture, &["web/coverage/lcov.info"], &["web/src/a.ts"]);
        assert_eq!(seen(&evidence), ["web/src/a.ts:1 ran - 1"], "{written}");
    }
    for written in ["../../outside.ts", "/elsewhere/web/src/a.ts", "src/gone.ts"] {
        let text = format!("SF:{written}\nDA:1,1\nend_of_record\n");
        fixture.write("web/coverage/lcov.info", &text);
        let evidence = ask(&fixture, &["web/coverage/lcov.info"], &["web/src/a.ts"]);
        assert_eq!(seen(&evidence), [""; 0], "{written}");
    }
}

#[test]
fn a_path_that_fits_two_folders_names_no_file() {
    let fixture = Fixture::new("coverage_two_folders");
    fixture.write("src/a.ts", "");
    fixture.write("web/src/a.ts", "");
    fixture.write("web/lcov.info", "SF:src/a.ts\nDA:1,1\nend_of_record\n");
    let evidence = ask(&fixture, &["web/lcov.info"], &["src/a.ts", "web/src/a.ts"]);
    assert_eq!(seen(&evidence), [""; 0]);
}

/// A cut after each byte gives a fault or all that stands before the cut and is closed.
#[test]
fn a_cut_report_is_no_report() {
    let whole = format!("{LCOV}SF:src/b.py\nDA:1,1\nend_of_record\n");
    let place = super::ReportRoot::new(std::path::Path::new("a"), std::path::Path::new("."));
    let ends = [LCOV.len() - 1, LCOV.len(), whole.len() - 1, whole.len()];
    for cut in 0..=whole.len() {
        let read = super::lcov::read(&whole[..cut], &place);
        assert_eq!(read.is_ok(), ends.contains(&cut), "{cut}");
    }
    let profile = "mode: set\nexample.com/a/a.go:4.20,5.13 1 2\n";
    for cut in 0..profile.len() {
        assert!(
            super::go_profile::read(&profile[..cut], &place).is_err(),
            "{cut}"
        );
    }
}

#[test]
fn damage_has_a_reason() {
    for (name, text, reason) in [
        ("empty", "", Reason::ReportCut),
        ("words", "hello\n", Reason::UnknownForm),
        ("json", "{\"a\": 1}\n", Reason::UnknownForm),
        ("no_file", "DA:1,1\nend_of_record\n", Reason::UnknownForm),
        (
            "two_files",
            "SF:a\nSF:b\nend_of_record\n",
            Reason::ReportCut,
        ),
        (
            "below_zero",
            "SF:a\nDA:1,-1\nend_of_record\n",
            Reason::ReportCut,
        ),
        (
            "huge_line",
            "SF:a\nDA:4000000000,1\nend_of_record\n",
            Reason::ReportCut,
        ),
        (
            "other_key",
            "SF:a\nXX:1\nend_of_record\n",
            Reason::UnknownForm,
        ),
        (
            "go_words",
            "mode: set\nexample.com/a/a.go 1\n",
            Reason::ReportCut,
        ),
        (
            "go_back",
            "mode: set\nexample.com/a/a.go:5.1,4.1 1 1\n",
            Reason::ReportCut,
        ),
        (
            "go_long",
            "mode: set\nexample.com/a/a.go:1.1,9000000.1 1 1\n",
            Reason::ReportCut,
        ),
        ("go_none", "mode: set\n", Reason::ReportCut),
    ] {
        assert_eq!(fault(name, text), Some(reason), "{name}");
    }
    assert_eq!(fault("windows", &LCOV.replace('\n', "\r\n")), None);
}

#[test]
fn a_missing_report_is_unknown_and_so_is_none_at_all() {
    let fixture = Fixture::new("coverage_missing");
    for items in [&["none.info"][..], &[]] {
        let evidence = ask(&fixture, items, &["src/a.py"]);
        let left: Vec<Reason> = evidence
            .left_out
            .iter()
            .map(super::LeftOut::reason)
            .collect();
        assert_eq!(left, [Reason::ToolAbsent]);
        assert!(evidence.done.is_empty());
    }
}

#[test]
fn a_probe_with_a_cut_report_has_no_answer() {
    let fixture = Fixture::new("coverage_probe");
    fixture.write("whole/src/a.py", "");
    fixture.write("whole/unit.info", LCOV);
    fixture.write("cut/unit.info", &LCOV[..40]);
    let probe = |folder: &str| RequestProbe {
        row: ROW.to_owned(),
        id: folder.to_owned(),
        folder: folder.to_owned(),
    };
    let request = Request {
        format: 1,
        id: String::new(),
        adapter: "coverage".to_owned(),
        tree: String::new(),
        bases: Vec::new(),
        changed: Vec::new(),
        rows: Vec::new(),
        items: BTreeMap::new(),
        probes: vec![probe("whole"), probe("cut")],
        seed: 1,
        deadline_s: 60,
        folder: fixture.root().display().to_string(),
        label: String::new(),
    };
    let evidence = super::answer(&request);
    let known: Vec<(&String, usize)> = evidence
        .probe_facts
        .iter()
        .map(|(id, facts)| (id, facts.len()))
        .collect();
    assert_eq!(known, [(&"whole".to_owned(), 5)]);
}
