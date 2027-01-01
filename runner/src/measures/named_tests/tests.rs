//! A completed traversal is evidence only for the precise test requested.
use crate::adapters::{Evidence, EvidenceFact, Request};
use crate::measures::{Catalog, Crossing, Judged};
use crate::parsers::facts::{Beside, Case};
use serde_json::{Value, json};

const FULL: &str = "full-small-domain";
const BOUND: &str = "bounded-exhaustive";

fn judge(row: &str, policy: &str, observed: Value) -> Judged {
    let declaration = format!(
        "[[named_test]]\nname='shape'\ntest='compare'\nproducer='suite'\nversion='1.0'\ncheck={{row='{row}',{policy}}}\n"
    );
    let case = Case {
        base: Some([("harness/declared.toml".into(), declaration)].into()),
        ..Case::default()
    };
    let request = Request {
        adapter: "named_tests".into(),
        id: "probe".into(),
        bases: vec!["base".into()],
        ..Request::default()
    };
    let mut report = Evidence::begin(&request, "named-tests", "1");
    report.done.insert(row.into(), vec!["shape".into()]);
    let mut record = json!({"name":"shape","test":"compare","producer":"suite","version":"1.0"});
    record["observed"] = observed;
    report.facts.push(EvidenceFact {
        row: row.into(),
        item: "shape".into(),
        name: Some("shape".into()),
        value: 1.,
        unit: Some("named".into()),
        text: Some(record.to_string()),
        base: None,
        line: None,
        path: None,
        tries: None,
    });
    let catalog = Catalog::load().unwrap();
    case.judge(
        catalog.find(row).unwrap(),
        &super::UNIT,
        Beside {
            evidence: Some(&report),
            ..Beside::NOTHING
        },
    )
    .unwrap()
}
fn full(s: &str) -> Judged {
    judge(
        FULL,
        "pure=true, arguments=['bool','bool','u8']",
        json!({"row":FULL,"arguments":["bool","bool","u8"],"vs_bases":[s]}),
    )
}

#[test]
fn the_last_tuple_is_also_compared() {
    let result = full(&("=".repeat(1023) + "!"));
    assert_eq!(result.crossings, [Crossing::Beyond], "{result:?}");
}

#[test]
fn smaller_completed_bound_is_a_regression() {
    let result = judge(
        BOUND,
        "candidates=[1,2,3]",
        json!({"row":BOUND,"current":["+","+-"],"previous":[["+","+-","+~+"]]}),
    );
    assert_eq!(result.crossings, [Crossing::Beyond], "{result:?}");
}

#[test]
fn the_profile_keeps_the_bound_even_on_success() {
    let result = judge(
        BOUND,
        "candidates=[1,2,3]",
        json!({"row":BOUND,"current":["+","+-","+~+"],"previous":[["+","+-"]]}),
    );
    let catalog = Catalog::load().unwrap();
    let dir = crate::fixture::Fixture::new("successful-enumeration");
    let rows = [result];
    let results = crate::profile::Results {
        judged: &rows,
        catalog: &catalog,
        unread: &[],
        aside: &[],
        fault: None,
    };
    let done = crate::profile::finish(Some(results), dir.root(), Some(&[]));
    assert_eq!(done.faults, [""; 0]);
    let saved: Value =
        serde_json::from_slice(&std::fs::read(dir.root().join("profile.json")).unwrap()).unwrap();
    assert_eq!(
        saved["rows"][0]["test_runs"]["shape"],
        json!({"size":2,"tested":4,"invalid":1,"symmetric":1,"failures":0})
    );
}

#[test]
fn a_cut_run_cannot_claim_every_tuple() {
    use crate::engine::answer::Outcome;
    for s in [
        String::new(),
        "=".repeat(1023),
        "=".repeat(1025),
        "=".repeat(1023) + "?",
    ] {
        let result = full(&s);
        assert!(
            matches!(result.outcome, Outcome::Unknown { .. }),
            "{result:?}"
        );
    }
}

#[test]
fn a_missing_size_an_invalid_last_size_or_no_valid_cases_is_unknown() {
    use crate::engine::answer::Outcome;
    for sizes in [
        json!([]),
        json!(["-", "~~"]),
        json!(["+", "+"]),
        json!(["+", "+?"]),
    ] {
        let result = judge(
            BOUND,
            "candidates=[1,2]",
            json!({"row":BOUND,"current":sizes,"previous":[["+"]]}),
        );
        assert!(
            matches!(result.outcome, Outcome::Unknown { .. }),
            "{result:?}"
        );
    }
}

#[test]
fn the_function_must_agree_with_every_reference_version() {
    use crate::adapters::Observed;
    use crate::config::declared::NamedTest;
    let test:NamedTest=toml::from_str("name='check'\ntest='compare'\nproducer='suite'\nversion='1'\ncheck={row='full-small-domain',pure=true,arguments=['bool']}").unwrap();
    let seen = Observed::FullSmallDomain {
        arguments: vec!["bool".into()],
        vs_bases: vec!["==".into(), "=!".into()],
    };
    assert!(
        super::exhaustive::compare(&test, &seen, 2)
            .unwrap()
            .1
            .is_some()
    );
}

#[test]
fn the_longer_of_two_completed_sweeps_still_counts() {
    use crate::adapters::Observed;
    use crate::config::declared::NamedTest;
    let test:NamedTest=toml::from_str("name='check'\ntest='compare'\nproducer='suite'\nversion='1'\ncheck={row='bounded-exhaustive',candidates=[1,1,1]}").unwrap();
    let seen = Observed::BoundedExhaustive {
        current: vec!["+".into(), "+".into()],
        previous: vec![vec!["+".into()], vec!["+".into(), "+".into(), "+".into()]],
    };
    assert!(
        super::exhaustive::compare(&test, &seen, 2)
            .unwrap()
            .1
            .is_some()
    );
}

#[test]
fn the_limit_is_inclusive_and_unbounded_types_are_distinct_from_unknown_types() {
    use crate::engine::answer::{Outcome, Reason};
    let size = 1 << 20;
    let result = judge(
        FULL,
        "pure=true, arguments=['u16','enum:16']",
        json!({"row":FULL,"arguments":["u16","enum:16"],"vs_bases":["=".repeat(size-1)+"!"]}),
    );
    assert_eq!(result.crossings, [Crossing::Beyond]);
    for (kind, reason) in [
        ("text", Reason::Undefined),
        ("enum:0", Reason::NothingShown),
        ("enum:1048577", Reason::TooLarge),
        ("unknown", Reason::UnknownForm),
    ] {
        let policy = format!("pure=true, arguments=['{kind}']");
        let answer = judge(
            FULL,
            &policy,
            json!({"row":FULL,"arguments":[kind],"vs_bases":["="]}),
        );
        assert!(
            matches!(answer.outcome,Outcome::Unknown{ref why,..} if why.contains(&reason)),
            "{answer:?}"
        );
    }
}

#[test]
fn disagreement_or_duplicate_requirements_cannot_authorize_a_test() {
    use crate::config::declared::Declared;
    let input = "[[named_test]]\nname='shape'\ntest='compare'\nproducer='suite'\nversion='1'\ncheck={row='full-small-domain',pure=true,arguments=['bool']}";
    let row = super::MeasureId(FULL);
    let base: Declared = toml::from_str(input).unwrap();
    let mut other = base.clone();
    other.named_tests[0].version = "2".into();
    assert_eq!(
        super::named_items(&[base.clone(), base.clone()], row),
        ["shape"]
    );
    assert_eq!(super::named_items(&[base.clone(), other], row), [""; 0]);
    assert_eq!(
        super::named_items(&[base.clone(), Declared::default()], row),
        [""; 0]
    );
    let mut duplicate = base.clone();
    duplicate.named_tests.extend(base.named_tests);
    assert_eq!(super::named_items(&[duplicate], row), [""; 0]);
}
