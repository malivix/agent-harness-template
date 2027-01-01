//! Existing clients must still be able to write inputs and read outputs.
use super::{Newness, Outcome, PATH, Value, document, json, judged};
const ROW: &str = "breaking-contract";
fn answer(path: &str, old: &str, new: &str) -> Outcome {
    judged(ROW, &[(path, new)], Some(&[(path, old)])).outcome
}
fn broken(path: &str, old: &str, new: &str) {
    let got = answer(path, old, new);
    assert!(
        matches!(&got,Outcome::Found{rows,open,..} if open.is_empty()&&!rows.is_empty()&&rows.iter().all(|(f,age)|*age==Newness::New&&f.place.lines.is_some())),
        "{old} -> {new}: {got:?}"
    );
}
fn safe(path: &str, old: &str, new: &str) {
    let got = answer(path, old, new);
    assert!(
        matches!(got, Outcome::Clear { .. }),
        "{old} -> {new}: {got:?}"
    );
}
fn open(path: &str, old: &str, new: &str) {
    let got = answer(path, old, new);
    assert!(matches!(got, Outcome::Unknown { .. }), "{got:?}");
}
fn schema(inputs: &Value, outputs: &Value) -> String {
    document(
        &json!({"/items":{"post":{"requestBody":{"content":{"application/json":{"schema":inputs}}},"responses":{"200":{"description":"ok","content":{"application/json":{"schema":outputs}}}}}}}),
    )
}

#[test]
fn an_input_may_loosen_and_an_output_may_tighten() {
    let plain = json!({"type":"object","properties":{"name":{"type":"string"}}});
    let need = json!({"type":"object","properties":{"name":{"type":"string"}},"required":["name"]});
    let added =
        json!({"type":"object","properties":{"more":{"type":"boolean"},"name":{"type":"string"}}});
    let base = schema(&plain, &plain);
    broken(PATH, &base, &schema(&need, &plain));
    broken(PATH, &schema(&need, &need), &base);
    broken(PATH, &schema(&plain, &added), &base);
    safe(PATH, &base, &schema(&added, &need));
    safe(PATH, &schema(&need, &plain), &base);
}

#[test]
fn limits_and_enum_members_have_a_direction() {
    for (narrow, wide) in [
        (
            json!({"type":"string","maxLength":5}),
            json!({"type":"string","maxLength":10}),
        ),
        (
            json!({"type":"integer","minimum":0}),
            json!({"type":"integer"}),
        ),
        (
            json!({"type":"string","enum":["small"]}),
            json!({"type":"string","enum":["large","small"]}),
        ),
        (json!({"type":"integer"}), json!({"type":"number"})),
    ] {
        let plain = schema(&wide, &narrow);
        broken(PATH, &plain, &schema(&narrow, &narrow));
        broken(PATH, &plain, &schema(&wide, &wide));
        safe(PATH, &schema(&narrow, &wide), &plain);
    }
}

#[test]
fn recursive_objects_end_and_external_references_are_not_fetched() {
    let tree = r##"{"openapi":"3.1.0","paths":{"/items":{"get":{"responses":{"200":{"description":"ok","content":{"application/json":{"schema":{"$ref":"#/components/schemas/Tree"}}}}}}}},"components":{"schemas":{"Tree":{"type":"object","properties":{"child":{"$ref":"#/components/schemas/Tree"},"tag":{"type":"string"}}}}}}"##;
    broken(PATH, tree, &tree.replace(r#","tag":{"type":"string"}"#, ""));
    let empty = json!({"type":"string"});
    open(
        PATH,
        &schema(&empty, &empty),
        &schema(&empty, &json!({"$ref":"other.yml#/Label"})),
    );
    open(
        PATH,
        &schema(&empty, &empty),
        &schema(&empty, &json!({"oneOf":[empty]})),
    );
}

#[test]
fn graphql_arguments_defaults_and_return_nullability_are_distinct() {
    let path = "schema.graphql";
    let old = "type Query { find: Item! } type Item { id: ID! title: String }";
    broken(path, old, &old.replace(" title: String", ""));
    broken(path, old, &old.replace("id: ID!", "id: ID"));
    broken(path, old, &old.replace("find:", "find(n: Int!):"));
    safe(path, old, &old.replace("find:", "find(n: Int! = 1):"));
    safe(path, old, &old.replace("title: String", "title: String!"));
    let input = "input Filter { label: String } type Query { find(f: Filter): String }";
    broken(
        path,
        input,
        &input.replace("label: String", "label: String!"),
    );
    safe(
        path,
        input,
        &input.replace("label: String", "label: String size: Int"),
    );
}

#[test]
fn numbered_fields_and_rpc_clients() {
    let path = "item.proto";
    let old = "syntax = \"proto3\"; message Item { reserved 3; string name = 1; int32 age = 2; } service Store { rpc Get(Item) returns (Item); }";
    for new in [
        old.replace("age = 2", "age = 4"),
        old.replace("string name", "bytes name"),
        old.replace(" int32 age = 2;", ""),
        old.replace("Get(Item)", "Fetch(Item)"),
        old.replace("reserved 3;", "bool flag = 3;"),
    ] {
        broken(path, old, &new);
    }
    safe(
        path,
        old,
        &old.replace(
            "string name = 1; int32 age = 2;",
            "int32 age = 2; string name = 1; bool flag = 4;",
        ),
    );
}

#[test]
fn an_input_type_can_be_declared_in_its_own_file() {
    let path = "search.graphql";
    let old = "input QueryInput { name: String }";
    broken(path, old, "input QueryInput { name: String count: Int! }");
    safe(
        path,
        old,
        "input QueryInput { name: String count: Int! = 1 }",
    );
    safe(path, "input QueryInput { name: String! }", old);
    open(path, old, "type QueryInput { name: String }");
}

#[test]
fn an_extra_request_media_type_is_a_choice_and_not_a_second_body() {
    let old = json!({"content":{"application/json":{"schema":{"type":"string"}}},"required":true});
    let mut new = old.clone();
    new["content"]["text/plain"] = json!({"schema":{"type":"string"}});
    let doc = |body: &Value| {
        document(
            &json!({"/items":{"post":{"requestBody":body,"responses":{"204":{"description":"ok"}}}}}),
        )
    };
    safe(PATH, &doc(&old), &doc(&new));
    broken(PATH, &doc(&new), &doc(&old));
}

#[test]
fn a_local_alias_does_not_remove_response_properties() {
    let direct = json!({"$ref":"#/components/schemas/Item"});
    let alias = json!({"$ref":"#/components/schemas/Alias"});
    let doc = |target: &Value| {
        let mut d: Value =
            serde_json::from_str(&schema(&json!({"type":"string"}), target)).unwrap();
        d["components"] = json!({"schemas":{"Item":{"type":"object","properties":{"label":{"type":"string"}}},"Alias":direct}});
        serde_json::to_string_pretty(&d).unwrap()
    };
    safe(PATH, &doc(&direct), &doc(&alias));
    safe(PATH, &doc(&alias), &doc(&direct));
}

#[test]
fn repeated_primitive_changes_have_separate_places() {
    let doc = |kind: &str| {
        schema(
            &json!({"type":"string"}),
            &json!({"type":"object","properties":{"name":{"type":kind},"description":{"type":kind}}}),
        )
    };
    let got = answer(PATH, &doc("string"), &doc("integer"));
    let Outcome::Found { rows, .. } = got else {
        panic!("{got:?}")
    };
    assert_eq!(rows.len(), 2);
    assert_ne!(rows[0].0.place.lines, rows[1].0.place.lines);
}

#[test]
fn older_clients_and_servers_can_reject_extra_properties() {
    let closed = json!({"type":"object","properties":{"name":{"type":"string"}},"additionalProperties":false});
    let mut more = closed.clone();
    more["properties"]["extra"] = json!({"type":"string"});
    broken(PATH, &schema(&more, &closed), &schema(&closed, &closed));
    broken(PATH, &schema(&more, &closed), &schema(&more, &more));
    safe(PATH, &schema(&closed, &closed), &schema(&more, &closed));
}

#[test]
fn integer_limits_do_not_round_to_the_same_value() {
    let doc = |limit: i64| {
        schema(
            &json!({"type":"integer","minimum":limit}),
            &json!({"type":"string"}),
        )
    };
    broken(
        PATH,
        &doc(9_007_199_254_740_992),
        &doc(9_007_199_254_740_993),
    );
}

#[test]
fn changes_to_the_graphql_query_root_are_not_clear() {
    let old = "schema { query: A } type A { n: Int } type B { m: Int }";
    open("graph.gql", old, &old.replace("query: A", "query: B"));
}

#[test]
fn two_removed_fields_do_not_share_a_saved_review() {
    use crate::ledger::verdicts::FindingKey;
    use crate::measures::MeasureId;
    let old = "message Item { int32 id=1; string first=2; string last=3; }";
    let got = answer("item.proto", old, "message Item { int32 id=1; }");
    let Outcome::Found { rows, .. } = got else {
        panic!("{got:?}")
    };
    assert_eq!(rows.len(), 2);
    assert_ne!(
        FindingKey::new(MeasureId(ROW), &rows[0].0),
        FindingKey::new(MeasureId(ROW), &rows[1].0)
    );
}

#[test]
fn the_same_field_at_two_statuses_has_two_reviews() {
    use crate::ledger::verdicts::FindingKey;
    use crate::measures::MeasureId;
    let doc = |kind: &str| {
        let response = json!({"description":"ok","content":{"application/json":{"schema":{"type":"object","properties":{"label":{"type":kind}}}}}});
        json!({"openapi":"3.0.3","paths":{"/items":{"get":{"responses":{"200":response,"201":response}}}}}).to_string()
    };
    let got = answer(PATH, &doc("string"), &doc("integer"));
    let Outcome::Found { rows, .. } = got else {
        panic!("{got:?}")
    };
    assert_eq!(rows.len(), 2);
    assert_ne!(
        FindingKey::new(MeasureId(ROW), &rows[0].0),
        FindingKey::new(MeasureId(ROW), &rows[1].0)
    );
}

#[test]
fn a_move_outside_the_readable_formats_keeps_a_gap() {
    let keep = ("keep.proto", "message Keep { int32 id=1; }");
    let item = "message Item { int32 id=1; }";
    let moved = |path: &str| {
        judged(
            ROW,
            &[keep, (path, item)],
            Some(&[keep, ("item.proto", item)]),
        )
        .outcome
    };
    let got = moved("item.txt");
    assert!(
        matches!(got, Outcome::Unknown { .. } | Outcome::NoneNew { .. }),
        "{got:?}"
    );
    let other = moved("new/item.proto");
    assert!(matches!(other, Outcome::Clear { .. }), "{other:?}");
}

#[test]
fn a_minimum_size_of_zero_keeps_all_strings() {
    let plain = json!({"type":"string"});
    let zero = json!({"type":"string","minLength":0});
    safe(PATH, &schema(&plain, &zero), &schema(&zero, &plain));
}

#[test]
fn an_optional_label_changes_presence_without_changing_the_field_type() {
    let plain = r#"syntax = "proto3"; message Ticket { int32 priority = 1; }"#;
    let explicit = plain.replace("int32", "optional int32");
    for (old, new) in [(plain, explicit.as_str()), (explicit.as_str(), plain)] {
        let result = answer("task.proto", old, new);
        let Outcome::Found { rows, .. } = result else {
            panic!("{result:?}");
        };
        assert_eq!(rows.len(), 1);
        assert!(rows[0].0.text.contains("presence"), "{rows:?}");
        assert!(!rows[0].0.text.contains("type"));
    }
    let repeated = plain.replace("int32", "repeated int32");
    let result = answer("task.proto", &explicit, &repeated);
    assert!(
        matches!(result, Outcome::Found { rows, .. } if rows[0].0.text.contains("cardinality"))
    );
}

#[test]
fn moving_an_unchanged_field_to_a_choice_names_the_group_change() {
    let old = r#"syntax = "proto3"; message Ticket { int32 priority = 1; }"#;
    let new = old.replace("int32 priority = 1;", "oneof level { int32 priority = 1; }");
    let result = answer("task.proto", old, &new);
    assert!(matches!(result, Outcome::Found { rows, .. } if rows[0].0.text.contains("oneof")));
}
