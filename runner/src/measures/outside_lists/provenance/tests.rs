use crate::adapters::{ADAPTERS, Request, Room};
use crate::engine::answer::Outcome;
use crate::fixture::Fixture;
use crate::measures::{Catalog, Crossing, Judged};
use crate::parsers::facts::{Beside, Case};
use serde_json::{Value, json};

const ROW: &str = "slsa-level";
fn report() -> Value {
    json!({"format":1,"date":"2026-01-01","producer":"gh-provenance/1","head":"head","bases":["base"],"complete":true,
    "artifacts":[
        {"revision":"head","label":"app","state":"rejected"},
        {"revision":"base","label":"app","state":"verified","level":2},
        {"revision":"head","label":"docs","state":"verified","level":1},
        {"revision":"base","label":"docs","state":"verified","level":3}
    ]})
}
fn sample(label: &str, doc: &Value) -> Judged {
    let f = Fixture::new(label);
    let room = Room::open(&f.root().join("adapter")).unwrap();
    let case = Case {
        files: [("example/provenance.json".into(), doc.to_string())].into(),
        base: Some(
            [(
                "harness/declared.toml".into(),
                "release_artifacts=['app','docs']".into(),
            )]
            .into(),
        ),
        ..Case::default()
    };
    case.write(room.folder()).unwrap();
    let req = Request {
        adapter: "outside_lists".into(),
        id: "example".into(),
        folder: room.folder().to_string_lossy().into_owned(),
        rows: vec![ROW.into()],
        items: [(ROW.into(), vec!["release".into()])].into(),
        ..Request::default()
    };
    let adapter = ADAPTERS
        .iter()
        .find(|a| a.name() == "outside_lists")
        .unwrap();
    let evidence = adapter.run(&req, &room).unwrap().checked(&req, &[]);
    let catalog = Catalog::load().unwrap();
    case.judge(
        catalog.find(ROW).unwrap(),
        &super::super::UNIT,
        Beside {
            evidence: Some(&evidence),
            ..Beside::NOTHING
        },
    )
    .unwrap()
}
#[test]
fn provenance_marks_unverified_share_and_a_level_drop_separately() {
    let result = sample("provenance_share", &report());
    let Outcome::Found { rows, .. } = result.outcome else {
        panic!("{result:?}")
    };
    let value = |name: &str| {
        rows.iter()
            .find(|(f, _)| f.place.name.as_deref() == Some(name))
            .unwrap()
            .0
            .sides
            .head
            .amount
            .as_number()
    };
    assert_eq!(value("verified share"), Some(0.5));
    assert_eq!(value("docs"), Some(1.));
    assert_eq!(result.crossings, [Crossing::Beyond, Crossing::Beyond]);
}

#[test]
fn provenance_never_credits_an_incomplete_set() {
    for (path, bad) in [
        ("/complete", json!(false)),
        ("/head", json!("different")),
        ("/producer", json!("other")),
        ("/artifacts/1/level", json!(4)),
        ("/artifacts/3/label", json!("app")),
        ("/artifacts/3/label", json!("unrelated")),
        ("/artifacts/3/revision", json!("other")),
        ("/artifacts/1", json!(["app", "base", "verified", 1])),
        ("/artifacts/0/state", json!("legacy")),
        ("/artifacts", json!([])),
    ] {
        let mut doc = report();
        *doc.pointer_mut(path).unwrap() = bad;
        let result = sample("provenance_invalid", &doc);
        assert!(
            matches!(result.outcome, Outcome::Unknown { .. }),
            "{path} {result:?}"
        );
    }
}
#[test]
fn provenance_requires_every_artifact_even_after_an_earlier_rejection() {
    let mut doc = report();
    doc["artifacts"][1] = json!({"label":"app","revision":"base","state":"rejected"});
    doc["artifacts"][3] = json!({"label":"docs","revision":"base","state":"legacy"});
    let result = sample("provenance_legacy", &doc);
    let Outcome::Found { rows, .. } = result.outcome else {
        panic!("{result:?}")
    };
    assert_eq!(rows.len(), 2);
    for ((finding, _), crossing) in rows.iter().zip(result.crossings) {
        if finding.place.name.as_deref() == Some("docs") {
            assert_eq!(crossing, Crossing::NoMark);
        } else {
            assert!(finding.text.contains("predates attestations docs"));
            assert!(finding.text.contains("unverified app"));
            assert_eq!(crossing, Crossing::Beyond);
        }
    }
}
#[test]
fn provenance_needs_consistent_declarations_at_all_bases() {
    use crate::config::declared::Declared;
    let base = Declared {
        release_artifacts: vec!["desktop".into(), "bundle".into()],
        ..Declared::default()
    };
    let mut other = base.clone();
    other.release_artifacts.reverse();
    let mut bases = vec![base.clone(), other, base.clone(), base];
    assert_eq!(super::labels(&bases).unwrap().len(), 2);
    bases[2].release_artifacts.pop();
    assert_eq!(
        super::labels(&bases),
        Err(crate::engine::answer::Reason::UnclearLink)
    );
}
#[test]
fn provenance_cannot_silently_drop_an_extra_parent() {
    let mut doc = report();
    doc["bases"] = json!(["base", "second"]);
    for label in ["app", "docs"] {
        doc["artifacts"]
            .as_array_mut()
            .unwrap()
            .push(json!({"label":label,"revision":"second","state":"verified","level":0}));
    }
    let result = sample("provenance_extra", &doc);
    assert!(
        matches!(result.outcome, Outcome::Unknown { .. }),
        "{result:?}"
    );
}
