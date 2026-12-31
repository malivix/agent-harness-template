use crate::adapters::{ADAPTERS, Request, Room};
use crate::engine::answer::{Amount, Outcome};
use crate::fixture::Fixture;
use crate::measures::{Catalog, Crossing, Judged};
use crate::parsers::facts::{Beside, Case};
use serde_json::{Value, json};
const ROW: &str = "scorecard";
const PROJECT: &str = "github.com/synthetic-context/example";

fn publication(day: u32, score: i32) -> Value {
    json!({"date":format!("2025-01-{day:02}T00:00:00Z"),
 "repo":{"name":PROJECT,"commit":"a".repeat(40)},
 "scorecard":{"version":"v5.0.0","commit":"b".repeat(40)},
 "score":9.2,"checks":[{"name":"Maintenance","score":score,"reason":"example only"},{"name":"Documentation","score":-1}]})
}
fn export(n: u32) -> Value {
    let mut reports = vec![publication(31, 0)];
    reports.extend((1..=n).map(|d| publication(d, 10)));
    json!({"format":1,"date":"2025-01-31","project":PROJECT,"revision":"a".repeat(40),"complete":true,"reports":reports})
}
fn read(label: &str, doc: &Value) -> Judged {
    sample(label, doc).0
}
fn sample(label: &str, doc: &Value) -> (Judged, crate::checks::CheckOutput) {
    let f = Fixture::new(label);
    let room = Room::open(&f.root().join("adapter")).unwrap();
    let case = Case {
        files: [("release/scorecard.json".into(), doc.to_string())].into(),
        ..Case::default()
    };
    case.write(room.folder()).unwrap();
    let req = Request {
        adapter: "outside_lists".into(),
        id: "example".into(),
        folder: room.folder().to_string_lossy().into_owned(),
        rows: vec![ROW.into()],
        items: [(ROW.into(), vec!["project".into()])].into(),
        ..Request::default()
    };
    let adapter = ADAPTERS
        .iter()
        .find(|a| a.name() == "outside_lists")
        .unwrap();
    let evidence = adapter.run(&req, &room).unwrap().checked(&req, &[]);
    let catalog = Catalog::load().unwrap();
    let counts = crate::parsers::facts::result(
        &evidence,
        (&catalog, Err(crate::engine::answer::Reason::NotReported)),
        "cards",
    );
    let result = case
        .judge(
            catalog.find(ROW).unwrap(),
            &super::super::UNIT,
            Beside {
                evidence: Some(&evidence),
                ..Beside::NOTHING
            },
        )
        .unwrap();
    (result, counts)
}
#[test]
fn card_values_keep_zero_skip_gaps_and_twenty_observations_without_a_mark() {
    let result = read("card_values", &export(20));
    let Outcome::Found { rows, open, .. } = result.outcome else {
        panic!("{result:?}")
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(result.crossings, [Crossing::NoMark]);
    assert_eq!(rows[0].0.sides.head.amount, Amount::Number(0.));
    assert_eq!(rows[0].0.place.name.as_deref(), Some("Maintenance"));
    assert!(rows[0].0.text.contains("-10.00"), "{rows:?}");
    assert!(
        open.iter()
            .any(|g| g.path.to_str() == Some("Documentation")),
        "{open:?}"
    );
}

#[test]
fn card_history_needs_twenty_consecutive_comparable_results() {
    for mode in [
        "short",
        "missing",
        "skipped",
        "changed_version",
        "changed_program",
        "constant",
        "step",
    ] {
        let mut doc = export(if mode == "short" { 19 } else { 21 });
        let reports = doc["reports"].as_array_mut().unwrap();
        match mode {
            "missing" => {
                reports[15]["checks"].as_array_mut().unwrap().swap_remove(0);
            }
            "skipped" => reports[15]["checks"][0]["score"] = json!(-1),
            "changed_version" => reports[15]["scorecard"]["version"] = json!("v5.1.0"),
            "changed_program" => reports[15]["scorecard"]["commit"] = json!("d".repeat(40)),
            "constant" => reports[0]["checks"][0]["score"] = json!(10),
            "step" => reports[21]["checks"][0]["score"] = json!(5),
            _ => {}
        }
        reports.reverse();
        let result = read("card_history", &doc);
        let Outcome::Found { rows, .. } = result.outcome else {
            panic!("{result:?}")
        };
        let text = &rows[0].0.text;
        assert!(text.contains("2025-01-31T00:00:00Z"), "{text}");
        assert_eq!(
            text.contains("mean of 20"),
            matches!(mode, "constant" | "step"),
            "{mode} {text}"
        );
        if mode == "step" {
            assert!(
                text.contains("change -5, mean of 20 earlier values 9.75"),
                "{text}"
            );
        }
        assert_eq!(result.crossings, [Crossing::NoMark]);
    }
}
#[test]
fn card_partial_ambiguous_or_malformed_publications_stay_unknown() {
    for (path, bad) in [
        ("/revision", json!("f".repeat(40))),
        (
            "/reports/1/repo/name",
            json!("github.com/synthetic-context/other"),
        ),
        ("/reports/1/date", json!("2025-01-31T00:00:00+00:00")),
        ("/reports/1/date", json!("2025-01-01T25:00:00Z")),
        ("/reports/1/date", json!("2025-02-01T00:00:00Z")),
        ("/reports/0/checks/0/score", json!(-2)),
        ("/reports/0/checks/0/score", json!(11)),
        ("/reports/0/checks/1/name", json!("maintenance")),
        ("/reports/0/checks/0", json!(["Maintenance", 5])),
        ("/reports/0/checks/0/name", json!("../sample")),
        ("/reports/0/scorecard/commit", json!("")),
        ("/complete", json!(false)),
        ("/reports", json!([])),
    ] {
        let mut doc = export(1);
        *doc.pointer_mut(path).unwrap() = bad;
        let result = read("card_malformed", &doc);
        assert!(
            matches!(result.outcome, Outcome::Unknown { .. }),
            "{path} {result:?}"
        );
    }
}

#[test]
fn card_counts_each_check_and_distinguishes_omission_from_no_value() {
    use crate::engine::answer::Reason;
    for (mode, examined) in [
        ("complete", 2),
        ("skipped", 1),
        ("missing", 1),
        ("neither", 0),
    ] {
        let mut doc = export(1);
        let list = doc["reports"][0]["checks"].as_array_mut().unwrap();
        match mode {
            "complete" => list[1]["score"] = json!(7),
            "missing" => {
                list.pop();
            }
            "neither" => list[0]["score"] = json!(-1),
            _ => {}
        }
        let (_, output) = sample("card_counts", &doc);
        assert_eq!(
            (output.examined, output.expected),
            (examined, Some(2)),
            "{mode}"
        );
        for gap in output.unread {
            assert_eq!(
                gap.reason,
                if mode == "missing" {
                    Reason::ItemLeftOut
                } else {
                    Reason::Undefined
                },
                "{mode}"
            );
        }
    }
}
