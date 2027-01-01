//! All three runs must finish the same tests with the same observations.
use super::trace::Record;
use crate::engine::answer::Reason;
use crate::fixture::Fixture;
use crate::sha256::hex;
use serde_json::{Value, json};

const SOURCE: &str = "def classify(x):\n    if x > 0:\n        return 2\n    return 3\n";
const SUITE: &str = "def test_positive():\n    assert classify(2) == 2\n";
const REV: &str = "ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12";

fn sample() -> Value {
    let test = json!({"id":"test_positive","passed":true,"observed":hex(b"2"),"calls":1});
    let target = json!({"revision":REV,"source":hex(SOURCE.as_bytes()),"suite":hex(SUITE.as_bytes()),"build":hex(b"python3.13"),"target":"local"});
    let run = json!({"input":target,"exit":0,"finished":true,"tests":[test]});
    json!({"format":1,"path":"src/data.py","suite":"tests/test_data.py","function":"classify","line":1,"original":run,"copy":run,"recorded":run,"count":3,"calls":[{"test":"test_positive","id":0,"steps":[[0,0],[1,1],[2,3]],"closed":true}],"complete":true})
}

fn read(data: &Value) -> Result<Record, Reason> {
    let dir = Fixture::new(std::thread::current().name().unwrap());
    dir.write("src/data.py", SOURCE);
    dir.write("tests/test_data.py", SUITE);
    Record::read(&data.to_string(), dir.root(), REV)
}

#[test]
fn one_completed_call_covers_one_path() {
    let result = read(&sample()).unwrap();
    assert_eq!(result.path, "src/data.py");
    assert_eq!(result.function, "classify");
    assert_eq!(result.line, 1);
    assert_eq!(result.total, 2);
    assert_eq!(result.visited, [0]);
}

#[test]
fn incomplete_or_inconsistent_results_do_not_count() {
    for (field, wrong) in [
        ("/format", json!(2)),
        ("/complete", json!(false)),
        ("/count", json!(2)),
        ("/copy/exit", json!(1)),
        ("/recorded/tests/0/passed", json!(false)),
        ("/original/tests/0/id", json!("test_other")),
        ("/copy/input/build", json!(hex(b"other"))),
        ("/recorded/input/target", json!("other")),
        ("/original/input/revision", json!("e".repeat(40))),
        ("/copy/tests/0/observed", json!(hex(b"3"))),
        ("/original/finished", json!(false)),
        ("/recorded/tests/0/calls", json!(2)),
        ("/recorded/tests", json!([])),
        ("/calls/0/test", json!("test_other")),
        ("/calls/0/closed", json!(false)),
        ("/calls/0/id", json!(1)),
        ("/calls/0/steps/0/0", json!(1)),
        ("/calls/0/steps/2/1", json!(4)),
        ("/calls/0/steps/2/0", json!(1)),
        ("/calls", json!([])),
        ("/function", json!("missing")),
        ("/line", json!(2)),
        ("/path", json!("../other.py")),
        ("/suite", json!("missing.py")),
    ] {
        let mut data = sample();
        *data.pointer_mut(field).unwrap() = wrong;
        assert!(read(&data).is_err(), "accepted {field}");
    }
}

#[test]
fn agreement_cannot_replace_the_actual_revision_or_files() {
    for key in ["revision", "source", "suite"] {
        let mut data = sample();
        for side in ["original", "copy", "recorded"] {
            data[side]["input"][key] = json!("0".repeat(if key == "revision" { 40 } else { 64 }));
        }
        assert_eq!(read(&data).unwrap_err(), Reason::OtherTree, "{key}");
    }
}

#[test]
fn different_invocations_can_finish_out_of_order_but_never_twice() {
    let mut data = sample();
    for side in ["original", "copy", "recorded"] {
        data[side]["tests"][0]["calls"] = json!(2);
    }
    let mut second = data["calls"][0].clone();
    second["id"] = json!(1);
    second["steps"] = json!([[0, 0], [1, 2], [2, 4]]);
    data["calls"] = json!([second, data["calls"][0]]);
    data["count"] = json!(6);
    assert_eq!(read(&data).unwrap().visited, [0, 1]);
    data["calls"][0]["id"] = json!(0);
    assert_eq!(read(&data).unwrap_err(), Reason::UnknownForm);
}

fn adapter(data: &Value) -> crate::adapters::Evidence {
    use crate::adapters::{ADAPTERS, ChangedLines, Request, Room};
    let project = Fixture::new(std::thread::current().name().unwrap());
    project.write("src/data.py", SOURCE);
    project.write("tests/test_data.py", SUITE);
    project.write("run.counted.json", &data.to_string());
    let row = "path-coverage";
    let req = Request {
        format: 1,
        id: "test".into(),
        tree: REV.into(),
        folder: project.root().display().to_string(),
        adapter: "counted_copy".into(),
        changed: vec![ChangedLines {
            path: "src/data.py".into(),
            old_path: None,
            lines: vec![(1, 4)],
        }],
        items: std::collections::BTreeMap::from([(
            row.to_owned(),
            vec![format!(
                "report:{}",
                project.root().join("run.counted.json").display()
            )],
        )]),
        rows: vec![row.into()],
        ..Request::default()
    };
    let room = Room::open(project.root()).unwrap();
    let adapter = ADAPTERS.iter().find(|a| a.name() == req.adapter).unwrap();
    adapter.run(&req, &room).unwrap().checked(&req, &[])
}

#[test]
fn report_shows_the_missing_segment_and_coverage() {
    let result = adapter(&sample());
    assert!(result.left_out.is_empty(), "{result:?}");
    let [hit] = result.facts.as_slice() else {
        panic!("{result:?}")
    };
    assert_eq!(hit.name.as_deref(), Some("classify"));
    assert_eq!(hit.path.as_deref(), Some("src/data.py"));
    assert_eq!(hit.line, Some(1));
    let note = hit.text.as_deref().unwrap();
    assert!(
        note.contains("1 of 2") && note.contains("50%") && note.contains("missing 1"),
        "{note}"
    );
}

fn both_sides() -> Value {
    let mut data = sample();
    for side in ["original", "copy", "recorded"] {
        data[side]["tests"][0]["calls"] = json!(2);
    }
    let mut second = data["calls"][0].clone();
    second["id"] = json!(1);
    second["steps"] = json!([[0, 0], [1, 2], [2, 4]]);
    data["calls"].as_array_mut().unwrap().push(second);
    data["count"] = json!(6);
    data
}

#[test]
fn a_complete_record_of_both_sides_leaves_no_missing_path() {
    let mut data = both_sides();
    let result = adapter(&data);
    assert!(
        result.left_out.is_empty()
            && matches!(result.facts.as_slice(), [f] if f.value == 0.0 && f.text.as_deref().unwrap().contains("100%")),
        "{result:?}"
    );
    data["count"] = json!(7);
    let broken = adapter(&data);
    assert!(
        broken.done.values().all(Vec::is_empty)
            && broken.facts.is_empty()
            && !broken.left_out.is_empty(),
        "{broken:?}"
    );
}

fn with_another_file(before: &str, now: &str) -> crate::engine::answer::Outcome {
    use crate::measures::{Catalog, UNITS};
    use crate::parsers::facts::{Beside, Case};
    let catalog = Catalog::load().unwrap();
    let row = catalog.find("path-coverage").unwrap();
    let unit = UNITS
        .iter()
        .find(|e| e.unit.name() == row.unit)
        .unwrap()
        .unit;
    let case = Case {
        base: Some(std::collections::BTreeMap::from([(
            "src/other.py".into(),
            before.into(),
        )])),
        files: std::collections::BTreeMap::from([
            ("src/data.py".into(), SOURCE.into()),
            ("src/other.py".into(), now.into()),
            ("tests/test_data.py".into(), SUITE.into()),
        ]),
        ..Case::default()
    };
    let evidence = adapter(&both_sides());
    let beside = Beside {
        evidence: Some(&evidence),
        ..Beside::NOTHING
    };
    case.judge(row, unit, beside).unwrap().outcome
}

#[test]
fn deleting_a_return_can_change_an_unrecorded_function() {
    use crate::engine::answer::Outcome;
    let after = "def other(x):\n    return 3\n";
    assert!(matches!(
        with_another_file(after, after),
        Outcome::Clear { .. }
    ));
    let before = "def other(x):\n    if x < 0: return 0\n    return 3\n";
    assert!(matches!(
        with_another_file(before, after),
        Outcome::Unknown { .. }
    ));
}

#[test]
fn an_unread_file_may_hold_another_function() {
    let large = "x".repeat(crate::engine::Limits::FILE_BYTES + 1);
    let result = with_another_file("", &large);
    assert!(
        matches!(result, crate::engine::answer::Outcome::Unknown { .. }),
        "{result:?}"
    );
}

#[test]
fn the_fraction_keeps_half_a_percent_and_lists_ranges() {
    let record = Record {
        path: "a.py".into(),
        function: "f".into(),
        line: 1,
        total: 8,
        visited: vec![0, 3, 7],
    };
    assert_eq!(
        record.summary(),
        "3 of 8 paths taken (37.5%), missing 1–2, 4–6"
    );
}
