use super::decisions;
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn record(id: &str, expr: &str, result: &str) -> Value {
    let (code, severity, msg) = if result == "accepted" {
        (
            "accepted",
            "help",
            "accepted: license is explicitly allowed",
        )
    } else {
        (
            "rejected",
            "error",
            "rejected: license is not explicitly allowed",
        )
    };
    json!({"type":"diagnostic","fields":{
        "code":code,"severity":severity,
        "graphs":[{"Krate":{"name":id,"version":"1.0.0"}}],
        "labels":[{"message":"","span":expr},{"message":msg,"span":expr}]
    }})
}

fn sample() -> (Vec<Value>, BTreeMap<String, String>) {
    let allowed = record("parent", "MIT", "accepted");
    let rejected = record("case-0000", "GPL-3.0-only", "rejected");
    let summary = json!({"type":"summary","fields":{"licenses":{"errors":1,"helps":1,"notes":0,"warnings":0}}});
    (
        vec![allowed, rejected, summary],
        [
            ("parent".to_owned(), "MIT".to_owned()),
            ("case-0000".to_owned(), "GPL-3.0-only".to_owned()),
        ]
        .into(),
    )
}

#[test]
fn the_complete_tool_partition_includes_both_answers() {
    let (events, expected) = sample();
    assert_eq!(
        decisions(&events, 4, &expected).unwrap(),
        [("parent".to_owned(), true), ("case-0000".to_owned(), false)].into()
    );
}

#[test]
fn a_rejected_branch_can_belong_to_an_accepted_expression() {
    let (mut events, mut expected) = sample();
    let expr = "MIT OR GPL-3.0-only";
    expected.insert("parent".to_owned(), expr.to_owned());
    events[0]["fields"]["labels"][0]["span"] = json!(expr);
    let rejected = events[1]["fields"]["labels"][1].clone();
    events[0]["fields"]["labels"]
        .as_array_mut()
        .unwrap()
        .push(rejected);
    assert!(decisions(&events, 4, &expected).unwrap()["parent"]);
}

#[test]
fn neither_an_exit_code_nor_a_partial_list_can_stand_for_a_complete_partition() {
    let (events, expected) = sample();
    for code in [0, 1, 2, -1] {
        decisions(&events, code, &expected).unwrap_err();
    }
    for i in 0..events.len() {
        let mut cut = events.clone();
        cut.drain(i..=i);
        decisions(&cut, 4, &expected).unwrap_err();
        let mut copied = events.clone();
        copied.splice(i..i, [events[i].clone()]);
        decisions(&copied, 4, &expected).unwrap_err();
    }
    for (i, key, value) in [
        (1, "/fields/graphs/0/Krate/name", json!("different")),
        (1, "/fields/graphs/0/Krate/version", json!("2.0.0")),
        (1, "/fields/labels/0/span", json!("MIT")),
        (1, "/fields/labels/1/message", json!("")),
        (1, "/fields/labels/1/span", json!("ISC")),
        (1, "/fields/severity", json!("warning")),
        (1, "/fields/code", json!("parse-error")),
        (2, "/fields/licenses/helps", json!(0)),
        (2, "/fields/licenses/errors", json!(0)),
        (2, "/fields/licenses/warnings", json!(1)),
        (2, "/fields/licenses/notes", json!(1)),
    ] {
        let mut bad = events.clone();
        *bad[i].pointer_mut(key).unwrap() = value;
        assert!(decisions(&bad, 4, &expected).is_err(), "{key}");
    }
}

#[test]
fn a_parse_warning_beside_a_decision_stays_open() {
    let (mut events, expected) = sample();
    let mut warning = events[0].clone();
    warning["fields"]["code"] = json!("parse-error");
    warning["fields"]["severity"] = json!("warning");
    events.splice(1..1, [warning]);
    events[3]["fields"]["licenses"]["warnings"] = json!(1);
    decisions(&events, 4, &expected).unwrap_err();
}

#[test]
fn unused_permissions_are_not_missing_results() {
    let (mut events, mut expected) = sample();
    expected.remove("case-0000");
    events[1] = json!({"type":"diagnostic","fields":{"code":"license-not-encountered","graphs":[],"severity":"warning","labels":[{"message":"unmatched license allowance","span":"Apache-2.0"}]}});
    events[2]["fields"]["licenses"]["warnings"] = json!(1);
    events[2]["fields"]["licenses"]["errors"] = json!(0);
    assert!(decisions(&events, 0, &expected).unwrap()["parent"]);
    events[1]["fields"]["code"] = json!("parse-error");
    decisions(&events, 0, &expected).unwrap_err();
}

#[test]
fn a_tool_verdict_cannot_normalize_an_unsupported_record() {
    for expr in [
        "LicenseRef-Test",
        "MIT / Apache-2.0",
        "MIT WITH UNKNOWN",
        "MIT)",
        "(MIT",
        "MIT\n",
        "MIT OR",
        "GPL-3.0+",
        "MIT (MIT)",
        "MIT AND MIT",
        "DocumentRef-a:LicenseRef-b",
    ] {
        let (mut events, mut expected) = sample();
        events[0] = record("parent", expr, "accepted");
        expected.insert("parent".to_owned(), expr.to_owned());
        assert!(decisions(&events, 4, &expected).is_err(), "{expr}");
    }
}

#[test]
fn an_operand_label_cannot_discard_extra_parentheses_or_the_depth_limit() {
    for (open, close, valid) in [
        (1, 0, false),
        (0, 1, false),
        (32, 32, true),
        (33, 33, false),
    ] {
        let expr = format!("{}MIT{}", "(".repeat(open), ")".repeat(close));
        let (mut events, mut expected) = sample();
        events[0]["fields"]["labels"][0]["span"] = json!(&expr);
        expected.insert("parent".to_owned(), expr);
        assert_eq!(
            decisions(&events, 4, &expected).is_ok(),
            valid,
            "{open} {close}"
        );
    }
}

#[test]
fn the_summary_must_be_last_even_if_the_counts_match() {
    let (mut events, expected) = sample();
    events.swap(0, 2);
    decisions(&events, 4, &expected).unwrap_err();
}

// The synthetic identity covers the trusted expression, the source and the policy.
fn report() -> Value {
    let policy = crate::sha256::hex(b"MIT");
    let id = crate::sha256::hex(
        format!("2026-12-29\nrevision\n{policy}\ncargo/ink@1.2.3\nhttps://index.crates.io/\nGPL-3.0-only").as_bytes(),
    );
    let mut events = sample().0;
    events[1]["fields"]["graphs"][0]["Krate"]["name"] = json!(format!("pkg-{id}"));
    json!({"format":1,"day":"2026-12-29","revision":"revision","producer":"cargo-deny 0.22.3","complete":true,
        "allow":["MIT"],"packages":[{"registry":"cargo","source":"https://index.crates.io/","name":"ink","version":"1.2.3","expression":"GPL-3.0-only"}],"code":4,"events":events})
}

#[test]
fn the_exact_source_expression_day_and_policy_must_travel_together() {
    let read = |v: &Value| super::parse(v.to_string().as_bytes(), "2026-12-29", "revision");
    let parsed = read(&report()).unwrap();
    assert_eq!(parsed.items["cargo/ink@1.2.3"].value, 1.0);
    for (key, value) in [
        ("/format", json!(2)),
        ("/day", json!("2026-12-28")),
        ("/day", json!("2026-12-30")),
        ("/revision", json!("older")),
        ("/producer", json!("other")),
        ("/complete", json!(false)),
        ("/allow/0", json!("GPL-3.0-only")),
        ("/packages/0/source", json!("https://other.invalid/")),
        ("/packages/0/registry", json!("npm")),
        ("/packages/0/name", json!("other")),
        ("/packages/0/version", json!("1.2.4")),
        ("/packages/0/expression", json!("MIT")),
        ("/code", json!(0)),
    ] {
        let mut bad = report();
        *bad.pointer_mut(key).unwrap() = value;
        assert!(read(&bad).is_err(), "{key}");
    }
}

#[test]
fn repeated_json_keys_never_supply_an_implicit_choice() {
    let data = report().to_string();
    for (key, text) in [
        ("\"format\":", "\"format\":2,\"format\":"),
        ("\"severity\":", "\"severity\":\"warning\",\"severity\":"),
    ] {
        let bad = data.replacen(key, text, 1);
        super::parse(bad.as_bytes(), "2026-12-29", "revision").unwrap_err();
    }
}

#[test]
fn the_pinned_linux_tool_produces_the_same_complete_diagnostics() {
    let mut data = report();
    data["producer"] = json!("cargo-deny 0.21.0");
    let parsed = super::parse(data.to_string().as_bytes(), "2026-12-29", "revision").unwrap();
    assert_eq!(parsed.items["cargo/ink@1.2.3"].value, 1.0);
}

#[test]
fn a_mixed_expression_must_agree_with_the_tool_reasons() {
    for (operator, claimed) in [("OR", "rejected"), ("AND", "accepted")] {
        let expr = format!("MIT {operator} GPL-3.0-only");
        let (mut events, mut expected) = sample();
        let mut mixed = record("parent", &expr, claimed);
        mixed["fields"]["labels"][1] = events[0]["fields"]["labels"][1].clone();
        mixed["fields"]["labels"]
            .as_array_mut()
            .unwrap()
            .push(events[1]["fields"]["labels"][1].clone());
        events[0] = mixed;
        if claimed == "rejected" {
            events[2]["fields"]["licenses"]["errors"] = json!(2);
            events[2]["fields"]["licenses"]["helps"] = json!(0);
        }
        expected.insert("parent".to_owned(), expr);
        decisions(&events, 4, &expected).unwrap_err();
    }
}
