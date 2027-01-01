//! The declared level is checked against earlier writer and reader schemas.
use super::{Outcome, judged};
use crate::engine::answer::Reason;
const ROW: &str = "message-schema-compatibility";
const SET: &str = "harness/declared.toml";
const PROTO: &str = "item.proto";
const JSON: &str = "item.schema.json";
const OLD: &str = "syntax = \"proto3\"; message Item { int32 id=1; }";
const MORE: &str = "syntax = \"proto3\"; message Item { int32 id=1; string tag=2; }";
const MOVED: &str = "syntax = \"proto3\"; message Item { int32 id=3; }";
fn settings(path: &str, level: &str) -> String {
    format!("[[message]]\nname='item'\npath='{path}'\nlevel='{level}'\n")
}
fn compare(path: &str, level: &str, old: &str, new: &str) -> Outcome {
    let config = settings(path, level);
    let common = (SET, config.as_str());
    judged(ROW, &[common, (path, new)], Some(&[common, (path, old)])).outcome
}
fn incompatible(got: &Outcome) {
    assert!(
        matches!(got,Outcome::Found{rows,open,..} if !rows.is_empty() && open.is_empty()),
        "{got:?}"
    );
}
fn clear(got: &Outcome) {
    assert!(matches!(got, Outcome::Clear { .. }), "{got:?}");
}
fn unknown(got: &Outcome) {
    assert!(
        matches!(got, Outcome::Unknown { .. } | Outcome::NoneNew { .. }),
        "{got:?}"
    );
}
#[test]
fn messages_compare_numbered_fields_even_when_the_name_stays() {
    for level in [
        "backward",
        "forward",
        "full",
        "backward-transitive",
        "forward-transitive",
        "full-transitive",
    ] {
        incompatible(&compare(PROTO, level, OLD, MOVED));
        incompatible(&compare(PROTO, level, OLD, &OLD.replace("int32", "string")));
        clear(&compare(PROTO, level, OLD, MORE));
        clear(&compare(PROTO, level, MORE, OLD));
    }
}
#[test]
fn a_new_required_property_is_a_directional_break() {
    let plain = r#"{"type":"object","properties":{"tag":{"type":"string"}}}"#;
    let needed = r#"{"type":"object","properties":{"tag":{"type":"string"}},"required":["tag"]}"#;
    incompatible(&compare(JSON, "backward", plain, needed));
    incompatible(&compare(JSON, "forward", needed, plain));
    incompatible(&compare(JSON, "full", needed, plain));
    clear(&compare(JSON, "forward", plain, needed));
    clear(&compare(JSON, "backward", needed, plain));
    clear(&compare(JSON, "full", plain, plain));
}
#[test]
fn a_closed_object_and_simple_numeric_limits_have_a_direction() {
    let small = r#"{"type":"object","properties":{"n":{"type":"integer","maximum":9}},"additionalProperties":false}"#;
    let large = small.replace('9', "10");
    incompatible(&compare(JSON, "backward", &large, small));
    clear(&compare(JSON, "forward", &large, small));
    let extra = small.replace(r#""n":"#, r#""a":{"type":"integer"},"n":"#);
    incompatible(&compare(JSON, "forward", small, &extra));
    clear(&compare(JSON, "backward", small, &extra));
    unknown(&compare(
        JSON,
        "backward",
        small,
        r#"{"oneOf":[{"type":"string"}]}"#,
    ));
}
#[test]
fn a_retained_copy_is_read_at_the_base_and_missing_history_is_unknown() {
    let run = |level: &str, source: Option<&str>| {
        let text = settings(PROTO, level) + "retained=['v1.proto']\n";
        let common = (SET, text.as_str());
        let mut files = vec![common, (PROTO, OLD)];
        if let Some(schema) = source {
            files.push(("v1.proto", schema));
        }
        judged(
            ROW,
            &[common, (PROTO, MORE), ("v1.proto", OLD)],
            Some(&files),
        )
        .outcome
    };
    clear(&run("backward", Some(MOVED)));
    incompatible(&run("backward-transitive", Some(MOVED)));
    unknown(&run("full-transitive", None));
}
#[test]
fn absent_reports_and_absent_settings_do_not_establish_compatibility() {
    let record = r#"{"type":"record","name":"Item","fields":[]}"#;
    let got = compare(
        "item.avsc",
        "backward",
        record,
        &record.replace("[]", r#"[{"name":"tag","type":"string"}]"#),
    );
    assert!(
        matches!(&got,Outcome::Unknown{open,..} if open.iter().any(|g|g.reason==Reason::ToolAbsent)),
        "{got:?}"
    );
    unknown(&judged(ROW, &[(PROTO, MOVED)], Some(&[(PROTO, OLD)])).outcome);
}
#[test]
fn removing_a_rule_cannot_hide_a_break() {
    let text = settings(PROTO, "full");
    let got = judged(ROW, &[(PROTO, MOVED)], Some(&[(SET, &text), (PROTO, OLD)])).outcome;
    incompatible(&got);
}

#[test]
fn json_object_keywords_do_not_imply_object_type() {
    let writer = r#"{"properties":{"tag":{"type":"string"}}}"#;
    let reader = r#"{"type":"object","properties":{"tag":{"type":"string"}}}"#;
    incompatible(&compare(JSON, "backward", writer, reader));
}

#[test]
fn an_annotation_does_not_constrain_a_new_property() {
    clear(&compare(
        JSON,
        "backward",
        r#"{"type":"object"}"#,
        r#"{"type":"object","properties":{"tag":{"description":"label"}}}"#,
    ));
}

#[test]
fn enum_members_may_already_meet_a_bound() {
    let got = compare(
        JSON,
        "backward",
        r#"{"type":"integer","enum":[1]}"#,
        r#"{"type":"integer","minimum":0}"#,
    );
    assert!(!matches!(got, Outcome::Found { .. }), "{got:?}");
}

#[test]
fn rounded_json_limits_are_not_a_proof_of_agreement() {
    unknown(&compare(
        JSON,
        "backward",
        r#"{"type":"number","minimum":1.00000000000000001}"#,
        r#"{"type":"number","minimum":1.00000000000000002}"#,
    ));
}

#[test]
fn an_existing_conflict_in_retained_history_is_old() {
    use crate::engine::answer::Newness;
    let text = settings(PROTO, "backward-transitive") + "retained=['v1.proto']\n";
    let common = [(SET, text.as_str()), ("v1.proto", MOVED), (PROTO, OLD)];
    let got = judged(ROW, &common, Some(&common)).outcome;
    assert!(
        matches!(&got,Outcome::Found{rows,..} if !rows.is_empty()&&rows.iter().all(|(_,age)|*age==Newness::Old)),
        "{got:?}"
    );
}

#[test]
fn ambiguous_or_imported_message_fields_do_not_establish_a_pass() {
    unknown(&compare(
        PROTO,
        "backward",
        OLD,
        &OLD.replace("id=1;", "id=1; int32 id=2;"),
    ));
    let external = "syntax = \"proto3\"; import \"other.proto\"; message Item { Other value = 1; }";
    unknown(&compare(PROTO, "backward", external, external));
}

#[test]
fn an_empty_items_rule_accepts_every_array_element() {
    for items in ["{}", r#"{"description":"label"}"#] {
        let now = format!(r#"{{"type":"array","items":{items}}}"#);
        clear(&compare(JSON, "backward", r#"{"type":"array"}"#, &now));
    }
}
#[test]
fn unrestricted_readers_can_accept_null() {
    clear(&compare(JSON, "backward", r#"{"type":"null"}"#, "{}"));
}
#[test]
fn equivalent_enum_numbers_are_not_a_break() {
    let got = compare(JSON, "backward", r#"{"enum":[1]}"#, r#"{"enum":[1.0]}"#);
    assert!(!matches!(got, Outcome::Found { .. }), "{got:?}");
}

#[test]
fn the_same_widening_applies_to_repeated_numbers() {
    let old = OLD.replace("int32", "repeated int32");
    let new = old.replace("int32", "int64");
    clear(&compare(PROTO, "backward", &old, &new));
    incompatible(&compare(PROTO, "forward", &old, &new));
}

#[test]
fn local_messages_and_synthetic_map_entries_are_resolved_by_scope() {
    let msg = r#"syntax = "proto3"; package store;
        message Box {
          message Line { int32 code = 1; }
          Line row = 1;
          Box child = 2;
        }"#;
    let extra = msg.replace("code = 1;", "code = 1; bool ready = 3;");
    clear(&compare(PROTO, "full", msg, &extra));
    incompatible(&compare(
        PROTO,
        "backward",
        msg,
        &msg.replace("int32", "string"),
    ));
    let flat = r#"syntax = "proto3"; package store; message Box { Box child = 2; }"#;
    clear(&compare(PROTO, "full", msg, flat));
    let map = flat.replace("Box child", "map<string,int32> by_key = 3; Box child");
    clear(&compare(PROTO, "full", flat, &map));
    incompatible(&compare(
        PROTO,
        "backward",
        &map,
        &map.replace("int32", "string"),
    ));
}

#[test]
fn an_open_enum_can_gain_values_without_breaking_a_wire_reader() {
    let msg = r#"syntax = "proto3"; message Box { enum Size { ZERO=0; } Size size=1; }"#;
    clear(&compare(
        PROTO,
        "full",
        msg,
        &msg.replace("ZERO=0;", "ZERO=0; BIG=2;"),
    ));
    incompatible(&compare(
        PROTO,
        "full",
        msg,
        &msg.replace("Size size", "string size"),
    ));
}

#[test]
fn old_enum_readers_and_new_top_level_choices_are_distinct() {
    let closed =
        r#"syntax="proto2"; message Box { enum Size { ZERO=0; BIG=2; } required Size size=1; }"#;
    unknown(&compare(
        PROTO,
        "backward",
        closed,
        &closed.replace(" BIG=2;", ""),
    ));
    let new = r#"syntax="proto3"; enum Size { ZERO=0; } message Item { int32 id=1; Size size=2; }"#;
    clear(&compare(PROTO, "full", OLD, new));
}

#[test]
fn explicit_boolean_and_null_choices_can_cover_the_whole_type() {
    let both = r#"{"type":"boolean","enum":[false,true]}"#;
    let plain = r#"{"type":"boolean"}"#;
    let one = r#"{"type":"boolean","enum":[true]}"#;
    clear(&compare(JSON, "full", plain, both));
    clear(&compare(
        JSON,
        "backward",
        plain,
        r#"{"enum":[true,null,false]}"#,
    ));
    incompatible(&compare(JSON, "backward", plain, one));
    incompatible(&compare(JSON, "forward", one, plain));
    clear(&compare(JSON, "backward", one, both));
    clear(&compare(
        JSON,
        "backward",
        r#"{"type":"boolean","enum":[true,1]}"#,
        one,
    ));
    incompatible(&compare(
        JSON,
        "backward",
        plain,
        r#"{"enum":[true,"false"]}"#,
    ));
    clear(&compare(
        JSON,
        "full",
        r#"{"type":"null"}"#,
        r#"{"type":"null","enum":[null]}"#,
    ));
    incompatible(&compare(
        JSON,
        "backward",
        r#"{"type":"null"}"#,
        r#"{"enum":["null"]}"#,
    ));
}
