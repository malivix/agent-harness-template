//! Match only literal responses in tests. No payload belongs in a finding.
use super::{Newness, Outcome, PATH, document, json, judged};
const ROW: &str = "stale-fakes";
const PY: &str = "tests/test_pet.py";
const TS: &str = "pet.test.ts";
const GO: &str = "pet_test.go";
const SAMPLE: &str =
    "responses.add(responses.GET, 'https://unit.invalid/pets/1', json={'name':'Milo'}, status=200)";
fn api(field: &str) -> String {
    let schema = json!({"type":"object","required":[field],"properties":{field:{"type":"string"}}});
    let ok = json!({"description":"ok","content":{"application/json":{"schema":schema}}});
    let error = json!({"description":"missing","content":{"application/json":{"schema":{"type":"object","required":["error"]}}}});
    document(&json!({"/pets/{id}":{"get":{"responses":{"200":ok,"404":error}}}}))
}
fn run(path: &str, text: &str, spec: &str) -> Outcome {
    judged(ROW, &[(path, text), (PATH, spec)], Some(&[(PATH, spec)])).outcome
}
fn stale(got: &Outcome) {
    let Outcome::Found { rows, open, .. } = got else {
        panic!("{got:?}")
    };
    assert_eq!(open.as_slice(), []);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].1, Newness::New);
    assert!(!rows[0].0.text.contains("Milo"));
    assert!(rows[0].0.place.lines.is_some());
}
#[test]
fn unchanged_test_is_stale_after_a_field_rename() {
    let test = (PY, SAMPLE);
    let result = judged(
        ROW,
        &[test, (PATH, &api("full_name"))],
        Some(&[test, (PATH, &api("name"))]),
    );
    stale(&result.outcome);
}
#[test]
fn known_libraries_report_at_the_call() {
    for (path, text) in [
        (PY, SAMPLE),
        (PY, "requests_mock.get('/pets/1',json={'name':'Milo'})"),
        (
            PY,
            "respx.get('/pets/1').mock(return_value=httpx.Response(200,json={'name':'Milo'}))",
        ),
        (
            TS,
            "nock('https://unit.invalid').get('/pets/1').reply(200,{name:'Milo'});",
        ),
        (
            TS,
            "http.get('/pets/:id', () => HttpResponse.json({name:'Milo'}))",
        ),
        (
            GO,
            r#"gock.New("https://unit.invalid").Get("/pets/1").Reply(200).JSON(map[string]any{"name":"Milo"})"#,
        ),
        (
            GO,
            r#"httpmock.RegisterResponder("GET","/pets/1",httpmock.NewJsonResponderOrPanic(200,map[string]interface{}{"name":"Milo"}))"#,
        ),
    ] {
        let wrapped = format!("package pets\nfunc TestPet() {{ {text} }}");
        let text = if path == GO { wrapped.as_str() } else { text };
        stale(&run(path, text, &api("full_name")));
        let got = run(path, text, &api("name"));
        assert!(matches!(got, Outcome::Clear { .. }), "{got:?}");
    }
}
#[test]
fn status_selects_the_body_and_dynamic_examples_are_unknown() {
    let error = SAMPLE.replace("name", "error").replace("200", "404");
    let allowed = run(PY, &error, &api("name"));
    assert!(matches!(allowed, Outcome::Clear { .. }), "{allowed:?}");
    stale(&run(PY, &SAMPLE.replace("200", "403"), &api("name")));
    stale(&run(PY, &SAMPLE.replace("'Milo'", "42"), &api("name")));
    let dynamic = SAMPLE.replace("{'name':'Milo'}", "payload()");
    for got in [
        run(PY, &dynamic, &api("name")),
        judged(ROW, &[(PY, SAMPLE)], Some(&[])).outcome,
    ] {
        assert!(
            matches!(got, Outcome::Unknown { .. } | Outcome::NoneNew { .. }),
            "{got:?}"
        );
    }
}
#[test]
fn dynamic_keys_keywords_and_discarded_responses_are_not_literals() {
    for (path, text) in [
        (
            PY,
            "field='full_name'\nresponses.add(responses.GET,'/pets/1',json={field:'Milo'})",
        ),
        (
            TS,
            "nock('https://unit.invalid').get('/pets/1').reply(200,{name:None})",
        ),
        (
            TS,
            "http.get('/pets/:id', () => { HttpResponse.json({name:1}); return buildResponse() })",
        ),
        (
            TS,
            "http.get('/pets/:id', () => HttpResponse.json({name:1},{status:200,...options}))",
        ),
    ] {
        let got = run(path, text, &api("full_name"));
        assert!(
            matches!(got, Outcome::Unknown { .. } | Outcome::NoneNew { .. }),
            "{got:?}"
        );
    }
}
#[test]
fn missing_history_cannot_establish_a_new_failure() {
    let test = (PY, SAMPLE);
    let result = judged(
        ROW,
        &[test, (PATH, &api("full_name"))],
        Some(&[test, (PATH, "{broken")]),
    );
    let Outcome::Found { rows, .. } = result.outcome else {
        panic!("{:?}", result.outcome)
    };
    assert!(matches!(rows[0].1, Newness::NotKnown(_)), "{rows:?}");
}
#[test]
fn separate_responses_have_distinct_review_names() {
    let both = format!("{SAMPLE}\n{}", SAMPLE.replace("pets/1", "pets/2"));
    let got = run(PY, &both, &api("full_name"));
    let Outcome::Found { rows, .. } = got else {
        panic!("{got:?}")
    };
    assert_eq!(rows.len(), 2);
    assert_ne!(rows[0].0.place.name, rows[1].0.place.name);
}
#[test]
fn empty_properties_do_not_erase_the_explicit_object_type() {
    let response = SAMPLE.replace("{'name':'Milo'}", "'sample'");
    let check = |schema| {
        run(
            PY,
            &response,
            &document(
                &json!({"/pets/{id}":{"get":{"responses":{"200":{"description":"ok","content":{"application/json":{"schema":schema}}}}}}}),
            ),
        )
    };
    stale(&check(json!({"type":"object","properties":{}})));
    let optional = check(json!({"properties":{"name":{"type":"string"}}}));
    assert!(matches!(optional, Outcome::Clear { .. }), "{optional:?}");
}
fn body_check(path: &str, text: &str, schema: &serde_json::Value) -> Outcome {
    let response = json!({"description":"ok","content":{"application/json":{"schema":schema}}});
    run(
        path,
        text,
        &document(&json!({"/pets/{id}":{"get":{"responses":{"200":response}}}})),
    )
}
#[test]
fn no_properties_means_no_keys_in_a_closed_object() {
    stale(&body_check(
        PY,
        SAMPLE,
        &json!({"type":"object","additionalProperties":false}),
    ));
}
#[test]
fn an_expanded_python_status_is_not_a_default() {
    let got = run(
        PY,
        "opts={'status':404}\nresponses.add(responses.GET,'/pets/1',json={'error':'missing'},**opts)",
        &api("name"),
    );
    assert!(
        matches!(got, Outcome::Unknown { .. } | Outcome::NoneNew { .. }),
        "{got:?}"
    );
}
#[test]
fn moving_an_earlier_reply_does_not_move_a_review() {
    let both = format!("{SAMPLE}\n{}", SAMPLE.replace("pets/1", "pets/2"));
    let name = |s: &str| {
        let got = run(PY, s, &api("full_name"));
        let Outcome::Found { rows, .. } = got else {
            panic!("{got:?}")
        };
        rows.last().unwrap().0.place.name.clone()
    };
    assert_eq!(name(&both), name(&SAMPLE.replace("pets/1", "pets/2")));
}
#[test]
fn a_python_mocker_is_local_to_its_with_block() {
    let scoped = "import requests_mock\nwith requests_mock.Mocker() as client:\n    client.get('/pets/1', json={'name':'Milo'})\nclient.get('/pets/1', json={'other':'ok'})";
    stale(&run(PY, scoped, &api("full_name")));
    let ok = run(PY, scoped, &api("name"));
    assert!(matches!(ok, Outcome::Clear { .. }), "{ok:?}");
}
#[test]
fn compare_number_and_array_bounds() {
    let response = SAMPLE.replace("'Milo'", "8");
    let schema = |value| json!({"type":"object","properties":{"name":value}});
    stale(&body_check(
        PY,
        &response,
        &schema(json!({"type":"integer","minimum":9})),
    ));
    for (file, body) in [
        (
            GO,
            r#"package pets
func TestPet() { gock.New("https://unit.invalid").Get("/pets/1").Reply(200).JSON(map[string]interface{}{"name":[]interface{}{1,2}}) }"#,
        ),
        (PY, "requests_mock.get('/pets/1',json={'name':[1,2]})"),
        (
            TS,
            "nock('https://unit.invalid').get('/pets/1').reply(200,{name:[1,2]})",
        ),
    ] {
        let array =
            |n| schema(json!({"type":"array","minItems":n,"items":{"type":"integer","maximum":2}}));
        stale(&body_check(file, body, &array(3)));
        let ok = body_check(file, body, &array(2));
        assert!(matches!(ok, Outcome::Clear { .. }), "{ok:?}");
    }
}
#[test]
fn an_empty_typescript_array_is_a_literal() {
    let text =
        "nock('https://unit.invalid').get('/pets/1').reply(200,{\"titles\":[], \"page\":1});";
    let ok = body_check(
        TS,
        text,
        &json!({"type":"object","properties":{"titles":{"type":"array","items":{"type":"string"}},"page":{"type":"integer"}},"required":["titles","page"],"additionalProperties":false}),
    );
    assert!(matches!(ok, Outcome::Clear { .. }), "{ok:?}");
}
