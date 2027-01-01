use super::{ReplyObservation, read};
use serde_json::{Value, json};

fn sample() -> Value {
    let response =
        json!({"responses":{"200":{"content":{"application/json":{"schema":{"type":"integer"}}}}}});
    let mut document = json!({"openapi":"3.0.3","paths":{"/sample":{"get":response}}});
    let before = document.to_string();
    document["paths"]["/items/{id}"] = json!({"put":response});
    document["paths"]["/other"] = json!({"put":response});
    let first = json!({"method":"GET","path":"/sample","case":"read","generated":false,
       "status":200,"valid":true,"body":[4],"headers":[]});
    let second = json!({"method":"PUT","path":"/items/4","case":"save",
       "status":200,"valid":true,"body":[4],"headers":[]});
    let snapshot = |revision: &str, doc: String, requests: Vec<Value>| {
        json!({
        "revision":revision,"document":doc,"spec":"api/openapi.json","seed":1,
        "prefix":"","complete":true,"ready":true,"count":requests.len(),"requests":requests})
    };
    json!({"format":1,"complete":true,"producer":"example","version":"1",
        "head":snapshot("head",document.to_string(),vec![first.clone(),second]),
        "bases":[snapshot("base",before,vec![first])]})
}

fn missing(input: &Value) -> ReplyObservation {
    let facts = read(
        "operation-coverage",
        &input.to_string(),
        "run",
        "head",
        &["base".into()],
    )
    .unwrap();
    serde_json::from_str(facts[0].text.as_ref().unwrap()).unwrap()
}

#[test]
fn an_uncertain_call_only_affects_possible_targets() {
    let mut data = sample();
    let result = missing(&data);
    assert!(result.incomplete);
    assert_eq!(result.issues.len(), 1);
    assert_eq!(result.issues[0].name, "PUT /other");
    let mut doc: Value = serde_json::from_str(data["head"]["document"].as_str().unwrap()).unwrap();
    doc["paths"]["/items/{key}"] = doc["paths"]["/items/{id}"].clone();
    data["head"]["document"] = json!(doc.to_string());
    data["head"]["requests"][1]["generated"] = json!(false);
    let tied = missing(&data);
    assert!(tied.incomplete);
    assert_eq!(tied.issues.len(), 1);
    assert_eq!(tied.issues[0].name, "PUT /other");
}

#[test]
fn reserved_schema_names_and_unsupported_media_do_not_decide_a_body() {
    let mut data = sample();
    let mut doc: Value = serde_json::from_str(data["head"]["document"].as_str().unwrap()).unwrap();
    doc["components"] = json!({"schemas":{"integer":{"type":"string"}}});
    data["head"]["document"] = json!(doc.to_string());
    let check = |report: &Value| {
        read(
            "answers-off-contract",
            &report.to_string(),
            "run",
            "head",
            &["base".into()],
        )
    };
    assert_eq!(check(&data).unwrap_err(), super::Reason::UnknownForm);
    doc.as_object_mut().unwrap().remove("components");
    doc["paths"]["/sample"]["get"]["responses"]["200"]["content"] =
        json!({"application/problem+json":{"schema":{"type":"integer"}}});
    data["head"]["document"] = json!(doc.to_string());
    let facts = check(&data).unwrap();
    let result: ReplyObservation = serde_json::from_str(facts[0].text.as_ref().unwrap()).unwrap();
    assert!(result.incomplete);
    assert!(result.issues.is_empty());
}
