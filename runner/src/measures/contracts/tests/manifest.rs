//! Compare a public contract with a build's declared public operations.
use super::{Crossing, Newness, Outcome, PATH, Value, document, json, judged, resource};

const DRIFT: &str = "code-spec-drift";
const SIGNALS: &str = "entries-with-signals";
const RECORD: &str = "public.operations.json";

fn interface() -> String {
    document(&json!({"/v1/items/{id}":{"get":resource()}}))
}
fn build() -> Value {
    json!({"language":"rust","contract":PATH,"prefix":"/v1","operations":[
        {"method":"GET","path":"/items/:item","signals":{"metrics":true,"logs":true,"traces":true}}
    ]})
}
fn compare(row: &str, before: &Value, after: &Value) -> Outcome {
    let doc = interface();
    let result = judged(
        row,
        &[(PATH, &doc), (RECORD, &after.to_string())],
        Some(&[(PATH, &doc), (RECORD, &before.to_string())]),
    );
    if matches!(&result.outcome,Outcome::Found{rows,..} if rows.iter().all(|(_,age)|*age==Newness::New))
    {
        assert!(
            result.crossings.iter().all(|c| *c == Crossing::Beyond),
            "{result:?}"
        );
    }
    result.outcome
}
fn clear(got: &Outcome) {
    assert!(matches!(got, Outcome::Clear { .. }), "{got:?}");
}
fn gap(got: &Outcome) {
    assert!(
        matches!(got, Outcome::Unknown { .. } | Outcome::NoneNew { .. }),
        "{got:?}"
    );
}
fn fault(got: &Outcome) {
    let Outcome::Found { rows, open, .. } = got else {
        panic!("{got:?}")
    };
    assert_eq!(open.as_slice(), []);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].1, Newness::New);
    assert!(!rows[0].0.text.contains("/items"));
}
#[test]
fn both_directions_of_a_public_description_change() {
    let before = build();
    clear(&compare(DRIFT, &before, &before));
    let mut after = before.clone();
    after["operations"]
        .as_array_mut()
        .unwrap()
        .push(json!({"method":"POST","path":"/items"}));
    fault(&compare(DRIFT, &before, &after));
    let old = compare(DRIFT, &after, &after);
    assert!(matches!(old,Outcome::Found{rows,..} if rows[0].1==Newness::Old));
    let doc = interface();
    let extra =
        document(&json!({"/v1/items/{id}":{"get":resource()},"/v1/items":{"post":resource()}}));
    let list = before.to_string();
    let common = (RECORD, list.as_str());
    fault(
        &judged(
            DRIFT,
            &[(PATH, &extra), common],
            Some(&[(PATH, &doc), common]),
        )
        .outcome,
    );
}
#[test]
fn common_instrumentation_with_partial_and_complete_records() {
    let before = build();
    for key in ["logs", "metrics", "traces"] {
        let mut after = before.clone();
        after["operations"][0]["signals"][key] = false.into();
        fault(&compare(SIGNALS, &before, &after));
        after["common"] = json!({key:true});
        clear(&compare(SIGNALS, &before, &after));
        after["operations"][0]
            .as_object_mut()
            .unwrap()
            .remove("signals");
        gap(&compare(SIGNALS, &before, &after));
        after["common"] = json!({"metrics":true,"logs":true,"traces":true});
        clear(&compare(SIGNALS, &before, &after));
    }
}
#[test]
fn invalid_or_ambiguous_evidence_is_never_an_empty_success() {
    let before = build();
    let mut duplicate = before.clone();
    duplicate["operations"]
        .as_array_mut()
        .unwrap()
        .push(before["operations"][0].clone());
    let mut bad = before.clone();
    bad["contract"] = "../openapi.json".into();
    for row in [SIGNALS, DRIFT] {
        gap(&compare(row, &before, &duplicate));
        gap(&compare(row, &before, &bad));
        gap(&judged(row, &[(PATH, &interface())], Some(&[])).outcome);
    }
}
#[test]
fn replacing_a_pair_or_dropping_its_record_leaves_a_gap() {
    let mut previous = build();
    previous["operations"][0]["signals"]["logs"] = false.into();
    let mut changed = previous.clone();
    changed["language"] = "go".into();
    for row in [SIGNALS, DRIFT] {
        let got = compare(row, &previous, &changed);
        assert!(
            matches!(got, Outcome::Unknown { .. } | Outcome::NoneNew { .. })
                || matches!(&got,Outcome::Found{open,..} if !open.is_empty()),
            "{got:?}"
        );
        let mut second = previous.clone();
        second["contract"] = "openapi.second.json".into();
        let other = second.to_string();
        let doc = interface();
        let primary = build().to_string();
        let current = [
            (PATH, doc.as_str()),
            ("openapi.second.json", &doc),
            (RECORD, &primary),
        ];
        let mut old = current.to_vec();
        old.push(("second.operations.json", other.as_str()));
        gap(&judged(row, &current, Some(&old)).outcome);
    }
}
#[test]
fn a_partial_parameter_is_not_a_whole_segment() {
    for suffix in [":id.json", ":id*", ":bad name", "{id}.json", "{id}x"] {
        let mut list = build();
        list["operations"][0]["path"] = format!("/items/{suffix}").into();
        for row in [DRIFT, SIGNALS] {
            gap(&compare(row, &build(), &list));
        }
    }
}
#[test]
fn two_files_cannot_contradict_each_other_about_one_application() {
    let doc = interface();
    let common = build().to_string();
    let mut conflicting = build();
    conflicting["operations"][0]["signals"]["traces"] = false.into();
    let second = conflicting.to_string();
    let files = [
        (PATH, doc.as_str()),
        (RECORD, &common),
        ("other.operations.json", &second),
    ];
    gap(&judged(SIGNALS, &files, Some(&files)).outcome);
}
#[test]
fn an_unmatched_record_does_not_hide_a_separate_confirmed_omission() {
    let mut after = build();
    after["operations"][0]["signals"]["logs"] = false.into();
    after["operations"]
        .as_array_mut()
        .unwrap()
        .push(json!({"method":"POST","path":"/items"}));
    let got = compare(SIGNALS, &build(), &after);
    let Outcome::Found { rows, open, .. } = got else {
        panic!("{got:?}")
    };
    assert_eq!(open.len(), 1);
    assert_eq!(rows.len(), 1);
    assert!(rows[0].0.text.contains("log"));
    assert_eq!(rows[0].1, Newness::New);
}
#[test]
fn recorded_fields_must_have_names() {
    for fields in [json!([true, true, true]), json!([true, false, true])] {
        let mut bad = build();
        bad["operations"][0]["signals"] = fields.clone();
        gap(&compare(SIGNALS, &build(), &bad));
        let mut top = build();
        top["common"] = fields;
        gap(&compare(SIGNALS, &build(), &top));
    }
    let mut list = build();
    list["operations"][0] = json!(["GET", "/items/{id}", {}]);
    gap(&compare(DRIFT, &build(), &list));
    let outer = json!(["openapi.json", "rust", "/v1", {}, build()["operations"]]);
    gap(&compare(DRIFT, &build(), &outer));
}
#[test]
fn colon_shorthand_is_only_accepted_in_the_build_list() {
    let doc = document(&json!({"/v1/items/:id":{"get":resource()}}));
    let text = build().to_string();
    let files = [(PATH, doc.as_str()), (RECORD, &text)];
    for row in [SIGNALS, DRIFT] {
        gap(&judged(row, &files, Some(&files)).outcome);
    }
}
#[test]
fn separate_old_uncertainty_does_not_hide_a_known_loss() {
    let mut before = build();
    before["operations"][0]["signals"]
        .as_object_mut()
        .unwrap()
        .remove("metrics");
    let mut after = build();
    after["operations"][0]["signals"]["logs"] = false.into();
    fault(&compare(SIGNALS, &before, &after));
}
