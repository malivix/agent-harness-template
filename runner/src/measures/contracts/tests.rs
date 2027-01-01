//! Public contracts are read as data without contacting a service.
use crate::engine::answer::{Amount, Newness, Outcome};
use crate::measures::{Crossing, shape::tests::judged};
use serde_json::{Value, json};

const STYLE: &str = "rest-design-rules";
const LEVEL: &str = "richardson-level";
const PATH: &str = "openapi.json";

fn document(paths: &Value) -> String {
    serde_json::to_string_pretty(
        &json!({"openapi":"3.0.3","info":{"title":"Store","version":"1"},"paths":paths}),
    )
    .unwrap()
}

fn resource() -> Value {
    json!({"responses":{"200":{"description":"ok"},"404":{"description":"missing"}}})
}

fn style(old: &Value, new: &Value) -> Outcome {
    judged(
        STYLE,
        &[(PATH, &document(new))],
        Some(&[(PATH, &document(old))]),
    )
    .outcome
}

#[test]
fn report_each_new_convention_at_the_operation() {
    let mut body = resource();
    body["requestBody"] = json!({"content":{"application/json":{"schema":{"type":"string"}}}});
    for (path, op, word) in [
        ("/createUser", resource(), "verb"),
        ("/users", body, "body"),
        (
            "/users",
            json!({"responses":{"200":{"description":"ok"}}}),
            "4xx",
        ),
    ] {
        let answer = style(&json!({}), &json!({path:{"get":op}}));
        let Outcome::Found { rows, open, .. } = answer else {
            panic!("{answer:?}")
        };
        assert_eq!(open, []);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].1, Newness::New);
        assert!(rows[0].0.place.lines.is_some());
        assert!(rows[0].0.text.contains(word), "{rows:?}");
    }
}

#[test]
fn an_existing_operation_and_a_resource_noun_are_clear() {
    let old = json!({"/createUser":{"get":resource()}});
    let mut now = old.clone();
    now["/orders/{id}/checkout"] = json!({"post":resource()});
    now["/orders/{id}"]["get"] =
        json!({"responses":{"200":{"description":"ok"},"4XX":{"description":"bad"}}});
    let result = style(&old, &now);
    assert!(matches!(result, Outcome::Clear { .. }), "{result:?}");
}

#[test]
fn unknown_inputs_do_not_establish_a_clean_report() {
    for row in [STYLE, LEVEL] {
        let result = judged(row, &[(PATH, "{broken")], Some(&[])).outcome;
        assert!(matches!(result, Outcome::Unknown { .. }), "{result:?}");
    }
}

#[test]
fn a_link_needs_both_earlier_steps() {
    let mut linked = resource();
    linked["responses"]["200"]["links"] = json!({"more":{"operationId":"next"}});
    for (paths, expected) in [
        (json!({"/api":{"post":linked}}), 0),
        (
            json!({"/items":{"get":resource()},"/orders":{"get":resource()}}),
            1,
        ),
        (
            json!({"/items":{"get":resource()},"/orders":{"post":resource()}}),
            2,
        ),
        (
            json!({"/items":{"get":linked},"/orders":{"post":resource()}}),
            3,
        ),
    ] {
        let result = judged(LEVEL, &[(PATH, &document(&paths))], None);
        let Outcome::Found { rows, open, .. } = result.outcome else {
            panic!("{:?}", result.outcome)
        };
        assert_eq!(open, []);
        assert_eq!(rows[0].0.sides.head.amount, Amount::Count(expected));
        assert_eq!(result.crossings, [Crossing::NoMark]);
    }
}

#[test]
fn an_unread_base_cannot_prove_an_operation_new() {
    let now = document(&json!({"/createUser":{"get":resource()}}));
    let outcome = judged(STYLE, &[(PATH, &now)], Some(&[(PATH, "{broken")])).outcome;
    assert!(
        !matches!(&outcome,Outcome::Found{rows,..} if rows.iter().any(|x|x.1==Newness::New)),
        "{outcome:?}"
    );
}

#[test]
fn a_moved_document_does_not_make_an_existing_operation_new() {
    let now = document(&json!({"/createUser":{"get":resource()}}));
    let outcome = judged(STYLE, &[("api/openapi.json", &now)], Some(&[(PATH, &now)])).outcome;
    assert!(
        !matches!(&outcome,Outcome::Found{rows,..} if rows.iter().any(|x|x.1==Newness::New)),
        "{outcome:?}"
    );
}

#[test]
fn equivalent_path_parameters_preserve_operation_identity() {
    let old = json!({"/fetchItem/{code}":{"get":resource()}});
    let now = json!({"/fetchItem/{id}":{"get":resource()}});
    assert!(matches!(style(&old, &now), Outcome::Clear { .. }));
}

#[test]
fn an_empty_or_ambiguous_link_cannot_raise_the_level() {
    for target in [
        json!({}),
        json!(null),
        json!({"operationId":" "}),
        json!({"operationId":"next","operationRef":"#/another"}),
    ] {
        let mut linked = resource();
        linked["responses"]["200"]["links"] = json!({"next":target});
        let now = document(&json!({"/items":{"get":linked},"/orders":{"post":resource()}}));
        let result = judged(LEVEL, &[(PATH, &now)], None);
        assert!(
            matches!(result.outcome, Outcome::Unknown { .. }),
            "{:?}",
            result.outcome
        );
    }
}

#[test]
fn incomplete_documents_leave_conventions_open() {
    for operation in [
        json!(null),
        json!({"responses":{"404":null}}),
        json!({"requestBody":{},"responses":{"404":{"description":"missing"}}}),
    ] {
        let now = json!({"/items":{"get":operation},"/orders":{"post":resource()}});
        let answer = style(&json!({}), &now);
        assert!(matches!(answer, Outcome::Unknown { .. }), "{answer:?}");
        let result = judged(LEVEL, &[(PATH, &document(&now))], None);
        assert!(
            matches!(result.outcome, Outcome::Unknown { .. }),
            "{:?}",
            result.outcome
        );
    }
    let missing = style(&Value::Null, &json!({"/createOrder":{"post":resource()}}));
    assert!(
        !matches!(&missing,Outcome::Found{rows,..} if rows.iter().any(|r|r.1==Newness::New)),
        "{missing:?}"
    );
}

#[test]
fn earlier_levels_only_compare_a_complete_matching_series() {
    use crate::measures::Catalog;
    use crate::parsers::facts::{Beside, Case};
    let catalog = Catalog::load().unwrap();
    let row = catalog.find(LEVEL).unwrap();
    let doc = document(&json!({"/items":{"get":resource()},"/orders":{"post":resource()}}));
    for (count, show) in [(19, false), (20, true)] {
        let record = json!({"times":count,"values":[[LEVEL,PATH,{"bound":"exact","number":1.0}],[LEVEL,"other.json",{"bound":"exact","number":2.0}]]});
        let case: Case =
            serde_json::from_value(json!({"files":{PATH:doc},"runs":[record]})).unwrap();
        let reply = case.judge(row, &super::UNIT, Beside::NOTHING).unwrap();
        assert_eq!(reply.crossings, [Crossing::NoMark]);
        let Outcome::Found { rows, .. } = reply.outcome else {
            panic!()
        };
        assert_eq!(
            rows[0].0.text.contains("20 earlier levels"),
            show,
            "{rows:?}"
        );
    }
}

#[test]
fn the_earlier_document_can_have_a_generic_filename() {
    let now = document(&json!({"/createOrder":{"post":resource()}}));
    let outcome = judged(
        STYLE,
        &[("service.yaml", &now)],
        Some(&[("service.yaml", "{broken")]),
    )
    .outcome;
    assert!(
        !matches!(&outcome,Outcome::Found{rows,..} if rows.iter().any(|r|r.1==Newness::New)),
        "{outcome:?}"
    );
}

#[test]
fn ambiguous_scalars_and_no_responses_do_not_raise_the_level() {
    for target in [
        json!({"operationId":7}),
        json!({"operationRef":"~"}),
        json!({"operationId":"True"}),
    ] {
        let mut linked = resource();
        linked["responses"]["200"]["links"] = json!({"next":target});
        let now = document(&json!({"/items":{"get":linked},"/orders":{"post":resource()}}));
        let result = judged(LEVEL, &[(PATH, &now)], None);
        assert!(
            matches!(result.outcome, Outcome::Unknown { .. }),
            "{:?}",
            result.outcome
        );
    }
    let now = document(&json!({"/items":{"get":{"responses":{}}},"/orders":{"post":resource()}}));
    let result = judged(LEVEL, &[(PATH, &now)], None);
    assert!(
        matches!(result.outcome, Outcome::Unknown { .. }),
        "{:?}",
        result.outcome
    );
}

#[cfg(test)]
mod changes;
mod fakes;
mod manifest;
mod messages;
