use super::{CACHE, MeasureId, RESPONSES};
use crate::adapters::{Evidence, Request};
use crate::engine::answer::Outcome;
use crate::measures::{Catalog, Crossing};
use crate::parsers::facts::{Beside, Case, CaseRun};
use serde_json::json;

fn reading(times: usize, name: &str, prior: f64, row: MeasureId, current: &str) -> String {
    let mut run: CaseRun = serde_json::from_str("{}").unwrap();
    run.times = times;
    run.values = vec![(
        row.0.into(),
        name.into(),
        json!({"bound":"exact","number":prior}),
    )];
    let case = Case {
        runs: vec![run],
        ..Case::default()
    };
    let request = Request {
        adapter: "operations".into(),
        ..Request::default()
    };
    let mut evidence = Evidence::begin(&request, "reports", "1");
    let file = if row == CACHE {
        "report:run.cache.json"
    } else {
        "report:run.responses.json"
    };
    evidence.done.insert(row.0.into(), vec![file.into()]);
    evidence.facts.push(
        serde_json::from_value(json!({
            "row":row.0,"name":current,"item":file,
            "value":0.5,"base":0.75,"text":"[{},true,null,\"Apdex.\",[0.75]]"
        }))
        .unwrap(),
    );
    let catalog = Catalog::load().unwrap();
    let result = case
        .judge(
            catalog.find(row.0).unwrap(),
            &super::super::UNIT,
            Beside {
                evidence: Some(&evidence),
                ..Beside::NOTHING
            },
        )
        .unwrap();
    assert_eq!(result.crossings, [Crossing::NoMark]);
    let Outcome::Found { rows, .. } = result.outcome else {
        panic!("no score")
    };
    rows[0].0.text.clone()
}

#[test]
fn cache_history_never_mixes_warming_and_normal_traffic() {
    let name = "tasks / warm / 1000 ms";
    assert!(reading(20, name, 0.75, CACHE, name).contains("change -0.2500"));
    for (count, other) in [
        (19, name),
        (20, "tasks / cold / 1000 ms"),
        (20, "tasks / warm / 500 ms"),
    ] {
        assert!(!reading(count, other, 0.75, CACHE, name).contains("change "));
    }
}

#[test]
fn response_history_keeps_the_goal_and_window_in_the_series() {
    let name = "tasks / T 10 ms / 1000 ms";
    let score = |n, k, p| reading(n, k, p, RESPONSES, name);
    let at = score(20, name, 0.75);
    assert!(at.contains("change -0.2500"), "{at}");
    assert!(at.contains("standard deviation 0.0000"));
    for note in [
        score(19, name, 0.2),
        score(20, name, 1.01),
        score(20, "tasks / T 12 ms / 1000 ms", 0.75),
        score(20, "tasks / T 10 ms / 500 ms", 0.75),
    ] {
        assert!(!note.contains("change "), "{note}");
    }
}
