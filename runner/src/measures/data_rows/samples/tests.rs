use super::DISTANCE;
use crate::adapters::{Evidence, Request};
use crate::engine::answer::Outcome;
use crate::measures::{Catalog, Crossing};
use crate::parsers::facts::{Beside, Case, CaseRun};
use serde_json::json;

const ITEM: &str = "items / weight / winter / kg / KS";

fn readings(times: usize, value: f64) -> CaseRun {
    let mut run: CaseRun = serde_json::from_str("{}").unwrap();
    run.times = times;
    run.values = vec![
        (
            DISTANCE.0.into(),
            ITEM.into(),
            json!({"bound":"exact","number":value}),
        ),
        (
            DISTANCE.0.into(),
            "items / weight / winter / kg / W1".into(),
            json!({"bound":"exact","number":13}),
        ),
    ];
    run
}

fn note(runs: Vec<CaseRun>) -> String {
    let case = Case {
        runs,
        ..Case::default()
    };
    let req = Request {
        adapter: "data_rows".into(),
        ..Request::default()
    };
    let mut evidence = Evidence::begin(&req, "reports", "1");
    evidence
        .done
        .insert(DISTANCE.0.into(), vec!["report:run.samples.json".into()]);
    evidence.facts.push(
        serde_json::from_value(json!({
            "row":DISTANCE.0,"name":ITEM,"item":"report:run.samples.json",
            "unit":"share","value":0.5,"base":0.25,"text":"[100,100,[0.25],null]"
        }))
        .unwrap(),
    );
    let catalog = Catalog::load().unwrap();
    let result = case
        .judge(
            catalog.find(DISTANCE.0).unwrap(),
            &super::super::UNIT,
            Beside {
                evidence: Some(&evidence),
                ..Beside::NOTHING
            },
        )
        .unwrap();
    assert_eq!(result.crossings, [Crossing::NoMark]);
    let Outcome::Found { rows, .. } = result.outcome else {
        panic!("missing distance")
    };
    rows[0].0.text.clone()
}

#[test]
fn distance_has_its_own_last_twenty_values_and_never_alarms() {
    let short = note(vec![readings(19, 0.25)]);
    assert!(!short.contains("change "), "{short}");
    let varied = note(vec![
        readings(1, 1.0),
        readings(10, 0.125),
        readings(10, 0.375),
    ]);
    assert!(varied.contains("change +0.2500"), "{varied}");
    assert!(varied.contains("standard deviation 0.1250"), "{varied}");
    let flat = note(vec![readings(20, 0.25)]);
    assert!(flat.contains("standard deviation 0.0000"), "{flat}");
}
