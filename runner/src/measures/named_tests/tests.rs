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
        files: [("app.rs".into(), "fn save(){write();}\n".into())].into(),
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

#[test]
fn an_assertion_is_separate_from_a_broken_postcondition() {
    let row = "contract-violations";
    let good = json!({"enabled":true,"reached":1,"violations":0,"assertions":2});
    let observed = json!({"row":row,"kind":"post","label":"positive","current":{"enabled":true,"reached":1,"violations":1,"assertions":0},"previous":[good]});
    let result = judge(row, "kind='post',label='positive'", observed);
    assert_eq!(result.crossings, [Crossing::Beyond], "{result:?}");
}

#[test]
fn a_new_unfinished_task_can_replace_an_old_one() {
    let row = "leaks-at-test-end";
    let observed = json!({"row":row,"runtime":"go","suite":"all","grace_ms":20,"current":{"tests":1,"live":["send"],"finished":[]},"previous":[{"tests":1,"live":["pool"],"finished":[]} ]});
    let result = judge(row, "runtime='go',suite='all',grace_ms=20", observed);
    assert_eq!(result.crossings, [Crossing::Beyond], "{result:?}");
}

#[test]
fn a_retry_can_hide_an_error_until_all_later_calls_fail() {
    let row = "every-failure-point";
    let observed = json!({"row":row,"site":"save","source":"app.rs","line":1,"current":{"once":"++.","onward":"+!."},"previous":[{"once":"++.","onward":"++."}]});
    let result = judge(row, "site='save',source='app.rs'", observed);
    assert_eq!(result.crossings, [Crossing::Beyond], "{result:?}");
}

#[test]
fn a_replayed_effect_counts_even_when_the_final_state_matches() {
    let row = "consumer-bad-delivery";
    let good = json!({"state":"paid","effects":["stamp"]});
    let all = json!({"clean":good,"duplicate":good,"swapped":good,"replay":good,"poison":good});
    let mut broken = all.clone();
    broken["replay"]["effects"] = json!(["stamp", "stamp"]);
    let observed = json!({"row":row,"events":["left","right"],"ordered":false,"current":broken,"previous":[all]});
    let result = judge(row, "events=['left','right'],ordered=false", observed);
    assert_eq!(result.crossings, [Crossing::Beyond], "{result:?}");
}

fn open(result: &Judged) {
    assert!(
        matches!(
            result.outcome,
            crate::engine::answer::Outcome::Unknown { .. }
        ),
        "{result:?}"
    );
    assert!(!result.crossings.contains(&Crossing::Beyond));
    assert_eq!(result.test_runs, super::BTreeMap::new());
}

#[test]
fn a_disabled_or_uncovered_contract_cannot_be_called_satisfied() {
    let row = "contract-violations";
    let good = json!({"enabled":true,"reached":1,"violations":0,"assertions":2});
    for (field, wrong) in [
        ("enabled", json!(false)),
        ("reached", json!(0)),
        ("violations", json!(2)),
    ] {
        let mut observed =
            json!({"row":row,"kind":"pre","label":"positive","current":good,"previous":[good]});
        observed["current"][field] = wrong;
        open(&judge(row, "kind='pre',label='positive'", observed));
    }
}

#[test]
fn cleanup_uses_the_same_runtime_suite_and_grace_period() {
    let row = "leaks-at-test-end";
    let good = json!({"tests":1,"live":[],"finished":["pool"]});
    for (field, wrong) in [
        ("runtime", json!("go")),
        ("suite", json!("short")),
        ("grace_ms", json!(100)),
    ] {
        let mut observed = json!({"row":row,"runtime":"python","suite":"all","grace_ms":20,"current":good,"previous":[good]});
        observed[field] = wrong;
        open(&judge(
            row,
            "runtime='python',suite='all',grace_ms=20",
            observed,
        ));
    }
}

#[test]
fn a_partial_failure_sweep_is_not_proof_of_recovery() {
    let row = "every-failure-point";
    for once in ["", ".", "+", "++++.", "+.+.", "+?."] {
        let observed = json!({"row":row,"site":"save","source":"app.rs","line":1,"current":{"once":once,"onward":"++."},"previous":[{"once":"++.","onward":"++."}]});
        open(&judge(row, "site='save',source='app.rs'", observed));
    }
}

#[test]
fn a_different_pair_of_events_cannot_prove_the_ordering_rule() {
    let row = "consumer-bad-delivery";
    let good = json!({"state":"paid","effects":[]});
    let all = json!({"clean":good,"duplicate":good,"swapped":good,"replay":good,"poison":good});
    let observed =
        json!({"row":row,"events":["left","third"],"ordered":false,"current":all,"previous":[all]});
    open(&judge(
        row,
        "events=['left','right'],ordered=false",
        observed,
    ));
}

#[test]
fn an_unchanged_failure_is_still_a_broken_state_at_a_changed_site() {
    let row = "every-failure-point";
    let sample = json!({"once":"!.","onward":"!."});
    let observed = json!({"row":row,"site":"save","source":"app.rs","line":1,"current":sample,"previous":[sample]});
    let result = judge(row, "site='save',source='app.rs'", observed);
    assert_eq!(result.crossings, [Crossing::Beyond], "{result:?}");
}

#[test]
fn a_new_broken_schedule_is_visible_beside_an_existing_failure() {
    let row = "consumer-bad-delivery";
    let clean = json!({"state":"paid","effects":["a","b"]});
    let wrong = json!({"state":"paid","effects":["b","a"]});
    let previous =
        json!({"clean":clean,"duplicate":wrong,"swapped":clean,"replay":clean,"poison":clean});
    let mut broken = previous.clone();
    broken["swapped"] = wrong;
    let mut observation = json!({"row":row,"events":["left","right"],"ordered":true,"current":broken,"previous":[previous]});
    let result = judge(
        row,
        "events=['left','right'],ordered=true",
        observation.clone(),
    );
    assert_eq!(result.crossings, [Crossing::Beyond]);
    observation["ordered"] = json!(false);
    let ok = judge(row, "events=['left','right'],ordered=false", observation);
    assert_eq!(ok.test_runs["shape"]["swapped"], 0);
}

#[test]
fn a_second_task_from_the_same_site_is_new() {
    let row = "leaks-at-test-end";
    let observed = json!({"row":row,"runtime":"go","suite":"all","grace_ms":20,"current":{"tests":1,"live":["send","send"],"finished":[]},"previous":[{"tests":1,"live":["send"],"finished":[]} ]});
    let result = judge(row, "runtime='go',suite='all',grace_ms=20", observed);
    assert_eq!(result.crossings, [Crossing::Beyond]);
    assert_eq!(result.test_runs["shape"]["new"], 1);
}

#[test]
fn an_unrelated_change_cannot_establish_a_broken_changed_site() {
    let row = "every-failure-point";
    for (path, line) in [("other.rs", 1), ("app.rs", 0), ("app.rs", 20)] {
        let observed = json!({"row":row,"site":"save","source":path,"line":line,"current":{"once":"!.","onward":"!."},"previous":[{"once":"+.","onward":"+."}]});
        open(&judge(row, "site='save',source='app.rs'", observed));
    }
}

#[test]
fn the_pass_gap_uses_only_matching_tasks_and_keeps_its_sign() {
    let row = "visible-hidden-gap";
    let result = judge(
        row,
        "tasks=5",
        json!({"row":row,"visible":"--++?","hidden":"++?--"}),
    );
    assert_eq!(result.crossings, [Crossing::NoMark], "{result:?}");
    let crate::engine::answer::Outcome::Found { rows, .. } = result.outcome else {
        panic!("missing value")
    };
    let gap = rows[0].0.sides.head.amount.as_number().unwrap();
    assert!((gap + 100.0 / 3.0).abs() < 0.00001);
    assert_eq!(result.test_runs["shape"]["excluded"], 2);
    assert_eq!(result.test_runs["shape"]["hidden_total"], 3);
}

#[test]
fn the_released_example_must_still_decode() {
    let row = "unreadable-old-data";
    let digest = crate::sha256::hex(b"fn save(){write();}\n");
    let policy = format!("release='v1',sample='app.rs',sha256='{digest}'");
    let result = judge(
        row,
        &policy,
        json!({"row":row,"release":"v1","sample":"app.rs","sha256":digest,"current":"failed","previous":["missing"]}),
    );
    assert_eq!(result.crossings, [Crossing::Beyond], "{result:?}");
}

#[test]
fn no_hidden_evaluation_or_an_unmatched_task_set_cannot_supply_a_gap() {
    let row = "visible-hidden-gap";
    for hidden in ["??", "+++", "?", "++x", "x-"] {
        open(&judge(
            row,
            "tasks=2",
            json!({"row":row,"visible":"++","hidden":hidden}),
        ));
    }
}

#[test]
fn a_newer_file_or_a_different_sample_cannot_confirm_the_old_reader() {
    let row = "unreadable-old-data";
    let digest = crate::sha256::hex(b"fn save(){write();}\n");
    let policy = format!("release='old',sample='app.rs',sha256='{digest}'");
    let good = json!({"row":row,"release":"old","sample":"app.rs","sha256":digest,"current":"read","previous":["missing"]});
    for (field, wrong) in [
        ("release", json!("latest")),
        ("sample", json!("other.txt")),
        ("sha256", json!("0".repeat(64))),
        ("current", json!("missing")),
        ("previous", json!(["read"])),
        ("current", json!("skipped")),
    ] {
        let mut observed = good.clone();
        observed[field] = wrong;
        open(&judge(row, &policy, observed));
    }
    let alternate = crate::sha256::hex(b"replacement");
    let mut observation = good;
    observation["sha256"] = json!(alternate);
    open(&judge(
        row,
        &policy.replace(&digest, &alternate),
        observation,
    ));
}

#[test]
fn keep_a_hidden_failure_even_when_its_visible_partner_is_missing() {
    let row = "visible-hidden-gap";
    let result = judge(
        row,
        "tasks=2",
        json!({"row":row,"visible":"+?","hidden":"+-"}),
    );
    assert_eq!(result.test_runs["shape"]["excluded"], 1);
    assert_eq!(result.test_runs["shape"]["hidden_failures"], 1);
}
