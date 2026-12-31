//! Compare types and presence without displaying the source values.
use crate::engine::answer::{Newness, Outcome, Reason};
use crate::measures::shape::tests::judged;
const ROW: &str = "environment-differences";
const FILE: &str = "harness/declared.toml";
const A: &str = "config/stage.example.json";
const B: &str = "config/live.example.json";
const ONE: &str = r#"{"page":{"size":32}}"#;
const BOTH: &str = r#"{"page":{"size":64}}"#;
const EMPTY: &str = "{}";
const ALLOW: &str =
    "[[allow]]\nrow='environment-differences'\nplace='page.size'\nreason='staging option'\n";
fn pair(a: &str, b: &str) -> String {
    format!("[[environment]]\nname='stage'\nfile='{a}'\n[[environment]]\nname='live'\nfile='{b}'\n")
}
fn run(a: (&str, &str), b: (&str, &str)) -> Outcome {
    let d = pair(a.0, b.0);
    judged(ROW, &[(FILE, &d), a, b], Some(&[])).outcome
}
fn missing(out: Outcome, file: &str, line: u32, key: &str) {
    let Outcome::Found { open, rows, .. } = out else {
        panic!("{out:?}")
    };
    assert!(open.is_empty(), "{open:?}");
    let [(hit, Newness::New)] = rows.as_slice() else {
        panic!("{rows:?}")
    };
    assert_eq!(hit.place.path.as_deref(), Some(std::path::Path::new(file)));
    assert_eq!(hit.place.lines.unwrap().first, line);
    assert!(hit.text.contains(key), "{hit:?}");
    assert!(
        !hit.text.contains("sample-value") && !hit.text.contains("12345"),
        "{hit:?}"
    );
}
fn quiet(out: &Outcome) {
    assert!(matches!(out, Outcome::Clear { .. }), "{out:?}");
}
fn unknown(out: &Outcome, reason: Reason) {
    assert!(
        matches!(out,Outcome::Unknown{why,..} if why.contains(&reason)),
        "{out:?}"
    );
}
#[test]
fn the_only_site_of_a_missing_key() {
    missing(
        run((A, "{\n \"page\": {\n \"size\":12345\n}}"), (B, EMPTY)),
        A,
        3,
        "page.size",
    );
    missing(run((A, EMPTY), (B, ONE)), B, 1, "page.size");
}
#[test]
fn one_report_for_each_different_path() {
    let out = run((A, r#"{"print":{"size":12}}"#), (B, ONE));
    let Outcome::Found { rows, .. } = out else {
        panic!("{out:?}")
    };
    assert_eq!(rows.len(), 2);
}
#[test]
fn equal_types_with_different_values() {
    quiet(&run((A, ONE), (B, BOTH)));
    quiet(&run(
        (A, r#"{"page":{"size":"sample-value"}}"#),
        (B, r#"{"page":{"size":"12345"}}"#),
    ));
}
#[test]
fn a_number_changed_to_text() {
    missing(
        run((A, ONE), (B, r#"{"page":{"size":"32"}}"#)),
        A,
        1,
        "page.size",
    );
}
#[test]
fn null_and_false_are_different() {
    missing(
        run((A, r#"{"feature":null}"#), (B, r#"{"feature":false}"#)),
        A,
        1,
        "feature",
    );
}
#[test]
fn toml_sections_and_dates() {
    let a = "stage.example.toml";
    let b = "live.example.toml";
    missing(
        run(
            (a, "[page]\nsize=12345"),
            (b, "[page]\nsize='sample-value'"),
        ),
        a,
        2,
        "page.size",
    );
    quiet(&run((a, "[page]\nsize=12345"), (B, ONE)));
    missing(
        run((a, "end=2025-01-01"), (b, "end='2025-01-01'")),
        a,
        1,
        "end",
    );
}
#[test]
fn yaml_keeps_the_type_of_each_scalar() {
    let a = "stage.example.yml";
    let b = "live.example.yaml";
    missing(
        run((a, "page:\n  size: 12345"), (b, "page:\n  size: '12345'")),
        a,
        2,
        "page.size",
    );
    missing(
        run(
            (a, "page: {enabled: true}"),
            (b, "page: {enabled: \"true\"}"),
        ),
        a,
        1,
        "page.enabled",
    );
    quiet(&run((a, "page:\n  size: 12345"), (B, ONE)));
}
#[test]
fn dotenv_values_are_always_text() {
    let a = ".env.stage.example";
    let b = ".env.live.example";
    quiet(&run((a, "SIZE=12345"), (b, "SIZE=sample-value")));
    missing(
        run((a, "SIZE=12345\nDEBUG=yes"), (b, "SIZE=sample-value")),
        a,
        2,
        "DEBUG",
    );
}
#[test]
fn the_third_environment_is_included() {
    let d = pair(A, B) + "[[environment]]\nname='preview'\nfile='preview.example.json'\n";
    missing(
        judged(
            ROW,
            &[
                (FILE, &d),
                (A, ONE),
                (B, BOTH),
                ("preview.example.json", EMPTY),
            ],
            Some(&[]),
        )
        .outcome,
        A,
        1,
        "page.size",
    );
}
#[test]
fn only_the_base_can_allow_a_difference() {
    let d = pair(A, B);
    let allowed = d.clone() + ALLOW;
    let head = [(FILE, allowed.as_str()), (A, ONE), (B, EMPTY)];
    missing(
        judged(ROW, &head, Some(&[(FILE, &d), (A, ONE), (B, BOTH)])).outcome,
        A,
        1,
        "page.size",
    );
    quiet(&judged(ROW, &head, Some(&[(FILE, &allowed), (A, ONE), (B, BOTH)])).outcome);
    let past = allowed.clone() + "until='2000-01-01'";
    missing(
        judged(ROW, &head, Some(&[(FILE, &past), (A, ONE), (B, BOTH)])).outcome,
        A,
        1,
        "page.size",
    );
}
#[test]
fn a_previous_difference_stays_old() {
    let d = pair(A, B);
    let out = judged(
        ROW,
        &[(FILE, &d), (A, ONE), (B, EMPTY)],
        Some(&[(FILE, &d), (A, BOTH), (B, EMPTY)]),
    )
    .outcome;
    assert!(
        matches!(&out,Outcome::Found{rows,..} if matches!(rows.as_slice(),[(_,Newness::Old)])),
        "{out:?}"
    );
}
#[test]
fn a_repair_clears_the_report() {
    let d = pair(A, B);
    quiet(
        &judged(
            ROW,
            &[(FILE, &d), (A, ONE), (B, BOTH)],
            Some(&[(FILE, &d), (A, ONE), (B, EMPTY)]),
        )
        .outcome,
    );
}
#[test]
fn replacing_a_missing_value_with_the_wrong_type_is_a_new_difference() {
    let d = pair(A, B);
    missing(
        judged(
            ROW,
            &[(FILE, &d), (A, ONE), (B, r#"{"page":{"size":false}}"#)],
            Some(&[(FILE, &d), (A, ONE), (B, EMPTY)]),
        )
        .outcome,
        A,
        1,
        "page.size",
    );
}
#[test]
fn no_environment_pair() {
    unknown(
        &judged(ROW, &[(FILE, ""), (A, ONE)], Some(&[])).outcome,
        Reason::NothingDeclared,
    );
}
#[test]
fn no_base() {
    unknown(
        &judged(ROW, &[(FILE, &pair(A, B)), (A, ONE), (B, EMPTY)], None).outcome,
        Reason::NoMergeBase,
    );
}
#[test]
fn a_missing_input_is_not_an_empty_file() {
    unknown(
        &judged(ROW, &[(FILE, &pair(A, B)), (A, ONE)], Some(&[])).outcome,
        Reason::PartUnread,
    );
}
#[test]
fn only_explicit_examples_are_eligible() {
    for name in [
        ".env",
        ".env.local",
        "data/production.json",
        "examples/.env",
        "../stage.example.json",
    ] {
        unknown(
            &judged(ROW, &[(FILE, &pair(name, B)), (B, ONE)], Some(&[])).outcome,
            Reason::UnknownForm,
        );
    }
}
#[test]
fn malformed_inputs_and_ambiguous_names() {
    unknown(&run((A, "{bad}"), (B, BOTH)), Reason::UnknownForm);
    unknown(
        &run((A, r#"{"key":1,"key":2}"#), (B, BOTH)),
        Reason::UnknownForm,
    );
    unknown(
        &run((A, r#"{"page.size":1,"page":{"size":1}}"#), (B, BOTH)),
        Reason::UnknownForm,
    );
}
#[test]
fn array_indices_are_part_of_the_key() {
    missing(
        run(
            (A, r#"{"db":[{"port":12345}]}"#),
            (B, r#"{"db":[{"port":"sample-value"}]}"#),
        ),
        A,
        1,
        "db.0.port",
    );
}

#[test]
fn the_explanation_names_the_environment_and_types() {
    for (body, expected) in [
        (EMPTY, vec!["live", "missing"]),
        (
            r#"{"page":{"size":"sample-value"}}"#,
            vec!["stage", "number", "live", "text"],
        ),
    ] {
        let out = run((A, ONE), (B, body));
        let Outcome::Found { rows, .. } = out else {
            panic!("{out:?}")
        };
        for word in expected {
            assert!(rows[0].0.text.contains(word), "{rows:?}");
        }
    }
}
#[test]
fn a_yaml_alias_keeps_the_quoted_type() {
    let a = "stage.example.yml";
    let b = "live.example.yaml";
    missing(
        run(
            (a, "base: &n '12345'\nsize: *n"),
            (b, "base: '12345'\nsize: 12345"),
        ),
        a,
        2,
        "size",
    );
}
#[test]
fn a_yaml_array_of_objects_can_be_compared_with_json() {
    quiet(&run(
        ("stage.example.yml", "db:\n  - port: 2345"),
        (B, r#"{"db":[{"port":12345}]}"#),
    ));
}
#[test]
fn a_yaml_block_of_digits_is_still_text() {
    missing(
        run(
            ("stage.example.yml", "size: |-\n  12345"),
            (B, r#"{"size":12345}"#),
        ),
        "stage.example.yml",
        1,
        "size",
    );
}
