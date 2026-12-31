use crate::engine::answer::Outcome;
use crate::measures::{Crossing, Judged};
use serde_json::{Value, json};
const ID: &str = "infrastructure-drift";
const RULE: &str =
    "[[drift]]\nstep='sample'\nignore=['registry.example.org/core/data/demo_row/counter']";
const KIND: &str = "registry.example.org/core/data/demo_row";
#[derive(Clone, Copy)]
enum Listing {
    Complete,
    Absent,
}
use Listing::{Absent, Complete};
fn data(items: &[String], listed: Listing) -> Value {
    json!({"kind":"drift","context_sha256":"a".repeat(64),"observed":1,"until":4_102_444_800_u64,"listed":matches!(listed,Complete),"changes":items})
}
fn trial(head: Value, base: Value) -> Judged {
    super::inputs_tests::trial(
        (ID, "sample", "drift"),
        RULE,
        "[[drift]]\nstep='sample'\nignore=['registry.example.org/core/data/demo_row/value']",
        head,
        base,
    )
}
fn key(action: &str, c: char) -> String {
    format!("{action}:{KIND}:{}", c.to_string().repeat(64))
}
fn changed(fields: &[&str]) -> String {
    let mut keys: Vec<_> = fields
        .iter()
        .map(|name| crate::sha256::hex(name.as_bytes()))
        .collect();
    keys.sort();
    format!("{}:{}", key("changed", 'c'), keys.join(","))
}
#[test]
fn the_earlier_exception_is_per_field_not_per_record() {
    let quiet = trial(
        data(&[changed(&["counter"])], Complete),
        data(&[], Complete),
    );
    assert!(
        matches!(quiet.outcome, Outcome::Clear { examined: 1, .. }),
        "{quiet:?}"
    );
    let hit = trial(
        data(&[changed(&["counter", "value"])], Complete),
        data(&[changed(&["counter"])], Complete),
    );
    assert_eq!(hit.crossings, [Crossing::Beyond]);
    let old = trial(
        data(&[changed(&["counter", "value"])], Complete),
        data(&[changed(&["value"])], Complete),
    );
    assert_eq!(old.crossings, [Crossing::Within]);
}
#[test]
fn distinct_categories_and_evidence_of_a_ticket() {
    let result = trial(
        data(
            &[
                key("removed", 'a'),
                key("ticketed-unmanaged", 'b'),
                key("unmanaged", 'c'),
            ],
            Complete,
        ),
        data(&[key("removed", 'a')], Complete),
    );
    let Outcome::Found { rows, open, .. } = &result.outcome else {
        panic!("{result:?}")
    };
    assert_eq!(rows.len(), 2);
    assert_eq!(open.as_slice(), []);
    assert!(result.crossings.contains(&Crossing::Within));
    assert!(result.crossings.contains(&Crossing::Beyond));
}
#[test]
fn an_unavailable_listing_preserves_managed_evidence() {
    let result = trial(data(&[key("removed", 'a')], Absent), data(&[], Complete));
    let Outcome::Found { rows, open, .. } = &result.outcome else {
        panic!("{result:?}")
    };
    assert_eq!((rows.len(), open.len()), (1, 1));
    assert_eq!(result.crossings, [Crossing::Beyond]);
    let no_base = trial(data(&[key("unmanaged", 'b')], Complete), data(&[], Absent));
    assert!(!no_base.crossings.contains(&Crossing::Beyond));
    assert!(!matches!(no_base.outcome, Outcome::Clear { .. }));
}
#[test]
fn conflicting_reports_cannot_be_clean() {
    for head in [
        data(&[key("unmanaged", 'c')], Absent),
        data(&[key("removed", 'c'), key("unmanaged", 'c')], Complete),
        data(&[key("changed", 'a')], Complete),
        data(&[changed(&["value", "value"])], Complete),
    ] {
        let result = trial(head, data(&[], Complete));
        assert!(
            result.crossings.is_empty() && !matches!(result.outcome, Outcome::Clear { .. }),
            "{result:?}"
        );
    }
}

#[test]
fn an_unrelated_exception_cannot_remove_a_drift_check() {
    use crate::config::declared::{Declared, Drift};
    let earlier = |ignore: Vec<String>| Declared {
        drift: vec![Drift {
            step: "sample".to_owned(),
            ignore,
        }],
        ..Declared::default()
    };
    let bases = [earlier(vec![]), earlier(vec![format!("{KIND}/counter")])];
    assert_eq!(super::input_items(&bases, super::drift::ROW), ["sample"]);
}
