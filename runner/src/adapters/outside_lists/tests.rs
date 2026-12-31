use super::{answer, fetch};
use crate::adapters::{Evidence, Request, RequestProbe, Room};
use crate::engine::answer::Reason;
use crate::fixture::Fixture;
use crate::store::{self, Key, StoreFolder, codec::outside};
use std::collections::BTreeMap;

const LAG: &str = "technical-lag";
const MEMORY: &str = "version-from-memory";
const DAY: &str = "2026-12-30";
const OLD: &str = "npm/sample@1";
const YOUNG: &str = "npm/sample@3";

fn list(f: &Fixture, date: &str, values: [&str; 5]) {
    let store = StoreFolder::below(&f.root().join(".git"));
    let rows = BTreeMap::from([(
        Key::of_name(OLD),
        outside::encode(&values.map(str::to_owned)).unwrap(),
    )]);
    store::publish_snapshot(&store, fetch::SOURCE, date, &rows).unwrap();
}

fn ask(f: &Fixture) -> Evidence {
    let room = Room::open(&f.root().join(".artifacts/adapters")).unwrap();
    let mut request = Request {
        format: 1,
        id: "request".into(),
        adapter: "outside_lists".into(),
        tree: "tree".into(),
        rows: vec![LAG.into(), MEMORY.into()],
        bases: vec!["base".into()],
        folder: room.folder().to_string_lossy().into_owned(),
        ..Request::default()
    };
    for row in [LAG, MEMORY] {
        request
            .items
            .insert(row.into(), vec![OLD.into(), YOUNG.into()]);
    }
    let folder = room.folder().join("probe/id/release");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("day"), DAY).unwrap();
    std::fs::write(folder.join("items"), "npm/sample@1\nnpm/sample@3").unwrap();
    std::fs::write(folder.join("releases.json"),r#"{"format":1,"complete":true,"date":"2026-12-30","packages":[{"registry":"npm","name":"sample","releases":[
      {"version":"1","date":"2026-06-24","withdrawn":false,"stable":true},
      {"version":"2","date":"2026-12-22","withdrawn":false,"stable":true},
      {"version":"3","date":"2026-12-23","withdrawn":false,"stable":true}
    ]}]}"#).unwrap();
    request.probes.push(RequestProbe {
        row: MEMORY.into(),
        id: "id".into(),
        folder: "probe/id".into(),
    });
    answer(&request, DAY).checked(&request, &[])
}

#[test]
fn each_exact_version_is_looked_up_only_in_the_current_list() {
    let f = Fixture::new("dated_read");
    f.write(".git/HEAD", "ref: refs/heads/main\n");
    let values = ["2026-06-24", "2026-12-23", "2026-12-22", "true", "false"];
    list(&f, "2026-12-29", values);
    let stale = ask(&f);
    assert_eq!(stale.facts, []);
    assert_eq!(
        stale.left_out_of(LAG).next().unwrap().reason(),
        Reason::ListTooOld
    );
    list(&f, DAY, values);
    let data = ask(&f);
    for (row, wanted) in [(LAG, 182.0), (MEMORY, 181.0)] {
        assert_eq!(data.done[row], [OLD]);
        assert_eq!(data.left_out_of(row).next().unwrap().item, YOUNG);
        let fact = data.facts_of(row).next().unwrap();
        assert_eq!(fact.item, OLD);
        assert_eq!(fact.value.to_bits(), f64::to_bits(wanted));
        assert_eq!(fact.unit.as_deref(), Some("days"));
        assert!(fact.text.as_ref().unwrap().contains(DAY));
    }
    let probes = &data.probe_facts["id"];
    assert_eq!(probes.len(), 2);
    assert_eq!(probes[1].value.to_bits(), (-1.0f64).to_bits());
}

#[test]
fn a_new_release_without_an_eligible_target_never_counts_as_zero_days() {
    let f = Fixture::new("dated_young");
    f.write(".git/HEAD", "ref: refs/heads/main\n");
    list(&f, DAY, ["2026-12-29", "2026-12-29", "", "true", "false"]);
    let data = ask(&f);
    assert_eq!(data.facts_of(LAG).count(), 1);
    assert_eq!(data.facts_of(MEMORY).count(), 0);
    assert_eq!(
        data.left_out_of(MEMORY).next().unwrap().reason(),
        Reason::NoEligibleRelease
    );
}

#[test]
fn an_impossible_release_history_is_a_gap_for_either_rule() {
    for values in [
        ["2026-06-24", "2026-12-22", "2026-12-21", "true", "false"],
        ["2026-06-24", "2026-12-23", "2026-12-22", "false", "?"],
        ["2026-06-24", "2026-12-31", "2026-12-22", "true", "false"],
        ["2026-06-24", "2026-12-23", "2026-12-23", "true", "false"],
    ] {
        let f = Fixture::new("dated_bad_record");
        f.write(".git/HEAD", "ref: refs/heads/main\n");
        list(&f, DAY, values);
        let data = ask(&f);
        assert!(data.facts.is_empty(), "{values:?} should be refused");
        for row in [LAG, MEMORY] {
            assert_eq!(
                data.left_out_of(row).next().unwrap().reason(),
                Reason::UnknownForm
            );
        }
    }
}

#[test]
fn copying_the_other_probe_with_a_new_id_fails() {
    use crate::adapters::{failed_rows, place_probes};
    use crate::measures::MeasureId;
    let f = Fixture::new("dated_probes");
    let room = Room::open(&f.root().join(".artifacts/adapters")).unwrap();
    let placed = place_probes(&[MeasureId(LAG)], &room).unwrap();
    let request = Request {
        adapter: "outside_lists".into(),
        folder: room.folder().to_string_lossy().into_owned(),
        probes: placed.iter().map(|p| p.probe.clone()).collect(),
        ..Request::default()
    };
    let mut result = answer(&request, DAY);
    assert_eq!(failed_rows(&placed, &result).unwrap(), Vec::<String>::new());
    let mut copied = result.probe_facts[&request.probes[0].id].clone();
    let second = &request.probes[1].id;
    for fact in &mut copied {
        fact.item.clone_from(second);
    }
    result.probe_facts.insert(second.clone(), copied);
    assert_eq!(failed_rows(&placed, &result).unwrap(), [LAG]);
}

#[test]
fn a_missing_target_explains_the_release_rule() {
    let f = Fixture::new("dated_no_target");
    f.write(".git/HEAD", "ref: refs/heads/main\n");
    list(&f, DAY, ["2026-12-29", "2026-12-29", "", "true", "false"]);
    let data = ask(&f);
    assert_eq!(
        data.left_out_of(MEMORY).next().unwrap().reason().text(),
        "no stable release qualifies under the date rule"
    );
}

const SPELL: &str = "look-alike-package";
#[test]
fn spelling_uses_a_current_dictionary_from_the_matching_registry() {
    let f = Fixture::new("package_words");
    f.write(".git/HEAD", "ref: refs/heads/main\n");
    let room = Room::open(&f.root().join(".artifacts/adapters")).unwrap();
    let request = Request {
        format: 1,
        id: "words".into(),
        adapter: "outside_lists".into(),
        tree: "tree".into(),
        rows: vec![SPELL.into()],
        items: [(SPELL.into(), vec![OLD.into()])].into(),
        folder: room.folder().to_string_lossy().into_owned(),
        ..Request::default()
    };
    let run = |names: &[&str], day: &str| {
        let doc = serde_json::json!({"format":1,"complete":true,"date":day,"source":"example","long_from":16,"names":names});
        f.write(".git/harness/popular.json", &doc.to_string());
        answer(&request, DAY).checked(&request, &[])
    };
    let hit = run(&["npm/sampl"], DAY);
    assert_eq!(hit.facts.len(), 1);
    assert!(hit.facts[0].text.as_ref().unwrap().contains("npm/sampl"));
    let quiet = run(&["npm/sampl", "npm/sample"], DAY);
    assert_eq!(quiet.facts.len(), 1);
    assert!(!quiet.facts[0].text.as_ref().unwrap().contains("npm/sampl"));
    for result in [
        run(&["npm/sampl"], "2026-12-29"),
        run(&["pypi/sampl"], DAY),
        run(&["npm/sampl", "npm/SAMPL"], DAY),
        run(&[], DAY),
    ] {
        assert_eq!(result.facts, []);
        assert_eq!(result.left_out_of(SPELL).count(), 1);
    }
}
#[test]
fn the_dictionary_boundary_and_separator_rule_are_independent() {
    let mut words = super::spelling::Budget::default();
    let mut near =
        |a: &str, b: &str, n: usize| super::spelling::close(a, b, n, &mut words).unwrap();
    assert!(near("aabb", "abab", 10));
    assert!(near("ca", "abc", 2));
    assert!(!near("ca", "abc", 3));
    assert!(!near("ab", "ab", 1));
    assert!(near("a-b.c_d", "a.b_c-d", 40));
    assert!(!near("a-b.c_d", "a.b_c-e", 40));
    assert!(!near("abcdef", "ghijk", 1));
}

#[test]
fn spelling_requires_an_actual_package_in_a_covered_registry() {
    let f = Fixture::new("bad_words");
    for key in [
        "pypi/foo+bar",
        "cargo/foo.bar",
        "pypi/___",
        "npm/-",
        "cargo/.item",
        "pypi/.other",
        "npm/@bad/___",
    ] {
        let doc = serde_json::json!({"format":1,"complete":true,"date":DAY,"source":"example","long_from":16,"names":[key]});
        f.write("release/popular.json", &doc.to_string());
        assert!(
            super::spelling::Dictionary::open(f.root(), None).is_err(),
            "{key}"
        );
    }
}

#[test]
fn admission_decisions_do_not_disclose_the_owner_or_reason() {
    use serde_json::json;
    let f = Fixture::new("admission");
    let key = "npm/sample@1";
    let run = |records: serde_json::Value| {
        let doc = json!({"format":1,"date":DAY,"complete":true,"records":records});
        f.write("release/admission.json", &doc.to_string());
        super::admission::Decisions::open(f.root(), None)
    };
    let mut entry = json!({"package":key,"published":"2026-12-29","state":"available","source":"registry","exception":{"id":"a1","owner":"sample-person","until":DAY,"reason":"sample-reason"}});
    let lookup = run(json!([entry])).unwrap();
    let fact = lookup.lookup(key, key).unwrap();
    let text = fact.text.as_deref().unwrap();
    assert!(!text.contains("sample-person") && !text.contains("sample-reason"));
    assert!(
        super::Admission::read(key, &fact)
            .unwrap()
            .check("npm", "https://registry.npmjs.org/sample")
            .unwrap()
            .1
    );
    assert_eq!(
        lookup.lookup(YOUNG, YOUNG).unwrap_err(),
        Reason::ItemLeftOut
    );
    assert!(run(json!([entry, entry])).is_err());
    entry["exception"]["until"] = json!("2026-12-29");
    let expired = run(json!([entry])).unwrap().lookup(key, key).unwrap();
    assert!(
        !super::Admission::read(key, &expired)
            .unwrap()
            .check("npm", "https://registry.npmjs.org/sample")
            .unwrap()
            .1
    );
    entry["exception"]["owner"] = json!(" ");
    assert!(run(json!([entry])).is_err());
    entry.as_object_mut().unwrap().remove("exception");
    entry["published"] = json!("2026-12-31");
    assert!(run(json!([entry])).is_err());
    entry["state"] = json!("absent");
    entry.as_object_mut().unwrap().remove("published");
    let absent = run(json!([entry])).unwrap().lookup(key, key).unwrap();
    let (note, waived) = super::Admission::read(key, &absent)
        .unwrap()
        .check("npm", "https://registry.npmjs.org/sample")
        .unwrap();
    assert!(note.unwrap().contains("absent") && !waived);
}
