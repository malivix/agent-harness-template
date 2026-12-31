//! These receipts are invented. No score is calculated or used to identify software.
use crate::adapters::{ADAPTERS, Request, Room};
use crate::engine::answer::{Outcome, Reason};
use crate::fixture::Fixture;
use crate::measures::{Catalog, Crossing, Judged};
use crate::parsers::facts::{Beside, Case};
use serde_json::{Value, json};

const V3: &str = "CVSS:3.1/AV:L/AC:H/PR:L/UI:R/S:U/C:L/I:L/A:N";
fn score(id: u32, value: f64) -> Value {
    json!({"record":id,"version":"3.1","kind":"base","vector":V3,"score":value})
}
fn observation(id: u32, p: f64) -> Value {
    json!({"record":id,"probability":p,"percentile":0.95,"model":"v4.0"})
}
fn report(row: &str, head: &[Value], base: &[Value]) -> Value {
    json!({"format":1,"producer":"maintenance/1","row":row,"date":"2026-01-01","complete":true,
    "sides":[{"revision":"head","records":head},{"revision":"base","records":base}]})
}
fn sample(label: &str, row: &str, doc: &Value) -> Judged {
    let f = Fixture::new(label);
    let room = Room::open(&f.root().join("adapter")).unwrap();
    let case = Case {
        files: [(format!("example/{row}.json"), doc.to_string())].into(),
        base: Some(std::collections::BTreeMap::default()),
        ..Case::default()
    };
    case.write(room.folder()).unwrap();
    let request = Request {
        adapter: "outside_lists".into(),
        id: "example".into(),
        folder: room.folder().to_string_lossy().into_owned(),
        rows: vec![row.into()],
        items: [(row.into(), vec!["publication".into()])].into(),
        ..Request::default()
    };
    let adapter = ADAPTERS
        .iter()
        .find(|a| a.name() == request.adapter)
        .unwrap();
    let evidence = adapter.run(&request, &room).unwrap().checked(&request, &[]);
    let catalog = Catalog::load().unwrap();
    case.judge(
        catalog.find(row).unwrap(),
        &super::UNIT,
        Beside {
            evidence: Some(&evidence),
            ..Beside::NOTHING
        },
    )
    .unwrap()
}

#[test]
fn report_the_supplied_vector_and_mark_only_a_rise_in_the_highest_score() {
    let doc = report("cvss", &[score(1, 9.8), score(2, 8.0)], &[score(3, 7.9)]);
    let result = sample("high_score", "cvss", &doc);
    let Outcome::Found { rows, .. } = &result.outcome else {
        panic!("{result:?}")
    };
    assert_eq!(rows.len(), 2);
    for ((hit, _), mark) in rows.iter().zip(result.crossings) {
        assert!(
            hit.text.contains(V3) && hit.text.contains("base") && hit.text.contains("2026-01-01")
        );
        let expected = if hit.place.name.as_deref() == Some("1 3.1 base") {
            Crossing::Beyond
        } else {
            Crossing::NoMark
        };
        assert_eq!(mark, expected);
    }
    assert!(
        rows.iter()
            .any(|(hit, _)| hit.place.name.as_deref() == Some("1 3.1 base")
                && hit.sides.head.amount.as_number().unwrap().to_bits() == 9.8f64.to_bits())
    );
}
#[test]
fn separate_score_types_and_versions() {
    let original = score(2, 5.0);
    for (field, word) in [("kind", "temporal"), ("version", "3.0")] {
        let mut old = original.clone();
        old[field] = json!(word);
        if field == "version" {
            old["vector"] = json!(V3.replace("3.1", "3.0"));
        }
        let result = sample(
            "independent_scales",
            "cvss",
            &report("cvss", &[score(2, 6.0)], &[old]),
        );
        assert_eq!(result.crossings, vec![Crossing::NoMark]);
    }
}
#[test]
fn a_new_probability_uses_the_inclusive_boundary_and_never_the_percentile() {
    for (value, expected) in [
        (0.099, Crossing::Within),
        (1e-7, Crossing::Within),
        (0.1, Crossing::Beyond),
        (0.9, Crossing::Beyond),
        (0.0, Crossing::Within),
    ] {
        let doc = report("epss", &[observation(1, value)], &[]);
        let result = sample("probability_boundary", "epss", &doc);
        let Outcome::Found { rows, .. } = &result.outcome else {
            panic!("{result:?}")
        };
        assert_eq!(rows.len(), 1);
        assert_eq!(result.crossings, vec![expected]);
        assert_eq!(
            rows[0].0.sides.head.amount.as_number().unwrap().to_bits(),
            value.to_bits()
        );
        assert!(rows[0].0.text.contains("2026-01-01") && rows[0].0.text.contains("v4.0"));
    }
    let old = report("epss", &[observation(4, 0.9)], &[observation(4, 0.04)]);
    assert_eq!(
        sample("previous_probability", "epss", &old).crossings,
        vec![Crossing::NoMark]
    );
}
fn bad(label: &str, row: &str, doc: &Value) {
    let result = sample(label, row, doc);
    let Outcome::Unknown { why, .. } = result.outcome else {
        panic!("{result:?}")
    };
    assert!(!why.contains(&Reason::NotBuilt), "{why:?}");
}
#[test]
fn a_published_score_needs_complete_identified_comparable_records() {
    let entry = score(1, 0.0);
    let doc = report("cvss", std::slice::from_ref(&entry), &[score(2, 1.0)]);
    for (field, invalid) in [
        ("producer", json!("other")),
        ("date", json!("2026-02-29")),
        ("format", json!(0)),
        ("complete", json!(false)),
        ("row", json!("epss")),
        ("more", json!(true)),
    ] {
        let mut altered = doc.clone();
        altered[field] = invalid;
        bad("incomplete_publication", "cvss", &altered);
    }
    for (field, invalid) in [
        ("record", json!(0)),
        ("version", json!("4.0")),
        ("kind", json!("other")),
        ("score", json!(-1)),
        ("score", json!(10.1)),
        ("score", json!(8.01)),
        ("vector", json!("CVSS:3.1/AV:L")),
        ("vector", json!(format!("{V3}/AV:L"))),
    ] {
        let mut altered = doc.clone();
        altered["sides"][0]["records"][0][field] = invalid;
        bad("incomplete_publication", "cvss", &altered);
    }
    let repeated = report("cvss", &[entry.clone(), entry], &[]);
    bad("incomplete_publication", "cvss", &repeated);
    for n in [-0.1, 1.1] {
        bad(
            "incomplete_publication",
            "epss",
            &report("epss", &[observation(1, n)], &[]),
        );
    }
}

#[test]
fn validate_raw_score_precision_before_converting_to_a_display_number() {
    for raw in ["10.0000000000000001", "9.8000000000000001", "-1e-999"] {
        let mut data = report("cvss", &[score(1, 1.0)], &[score(1, 0.0)]);
        data["sides"][0]["records"][0]["score"] = serde_json::from_str(raw).unwrap();
        assert!(data.to_string().contains(raw));
        bad("precision_publication", "cvss", &data);
    }
    for raw in ["1.00000000000000001", "0.099999999999999999999", "1e-999"] {
        let mut data = report("epss", &[observation(1, 0.2)], &[]);
        data["sides"][0]["records"][0]["probability"] = serde_json::from_str(raw).unwrap();
        assert!(data.to_string().contains(raw));
        bad("precision_publication", "epss", &data);
    }
}
#[test]
fn distinct_scores_stay_on_their_published_scales() {
    let mut second = score(2, 7.2);
    second["version"] = json!("4.0");
    second["vector"] = json!("CVSS:4.0/AV:L/AC:H/AT:P/PR:L/UI:P/VC:L/VI:N/VA:L/SC:N/SI:N/SA:N");
    let mut first = second.clone();
    first["score"] = json!(7.1);
    let result = sample(
        "isolated_scales",
        "cvss",
        &report("cvss", &[second, score(1, 8.0)], &[first, score(3, 8.0)]),
    );
    assert_eq!(
        result
            .crossings
            .iter()
            .filter(|&&m| m == Crossing::Beyond)
            .count(),
        1
    );
    let Outcome::Found { rows, .. } = result.outcome else {
        panic!("{result:?}")
    };
    assert_eq!(rows.len(), 2);
}

#[test]
fn keep_all_records_at_the_highest_value() {
    let doc = report("cvss", &[score(1, 7.2), score(2, 7.2)], &[score(1, 7.1)]);
    assert_eq!(
        sample("tied_publications", "cvss", &doc).crossings,
        vec![Crossing::Beyond; 2]
    );
}
