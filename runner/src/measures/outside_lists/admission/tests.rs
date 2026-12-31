use crate::adapters::{Evidence, EvidenceFact, Request};
use crate::engine::answer::Outcome;
use crate::measures::{Catalog, Crossing, Judged};
use crate::parsers::facts::{Beside, Case};

const ROW: &str = "new-dependency-admission";
const KEY: &str = "golang/example.org/a@v1.0.0";
const SUM: &str = "example.org/a v1.0.0 h1:YWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWE=\n";
const MODULE: &str = "module example.org/app\nrequire example.org/a v1.0.0 // indirect\n";

fn report(key: &str, age: u32) -> Evidence {
    let req = Request {
        adapter: "outside_lists".into(),
        ..Request::default()
    };
    let mut e = Evidence::begin(&req, "registry-releases", "1");
    e.done.insert(ROW.into(), vec![key.into()]);
    let day = 31 - age;
    e.facts.push(EvidenceFact{
 row:ROW.into(),item:key.into(),name:Some(key.into()),value:f64::from(age),unit:Some("days".into()),
 text:Some(format!(r#"{{"date":"2025-01-31","package":"{key}","source":"implicit","published":"2025-01-{day:02}","state":"available"}}"#)),
 path:None,line:None,tries:None,base:None});
    e
}
fn judged(case: &Case, e: &Evidence) -> Judged {
    let catalog = Catalog::load().unwrap();
    case.judge(
        catalog.find(ROW).unwrap(),
        &super::super::UNIT,
        Beside {
            evidence: Some(e),
            ..Beside::NOTHING
        },
    )
    .unwrap()
}
fn go(sum: &str) -> Case {
    Case {
        files: [
            ("go.mod".into(), MODULE.into()),
            ("go.sum".into(), sum.into()),
        ]
        .into(),
        base: Some([("go.mod".into(), "module example.org/app\n".into())].into()),
        ..Case::default()
    }
}
fn warning(result: &Judged, expected: &str) {
    let Outcome::Found { rows, open, .. } = &result.outcome else {
        panic!("{result:?}")
    };
    assert!(open.is_empty(), "{result:?}");
    assert_eq!(rows.len(), 1);
    assert!(rows[0].0.text.contains(expected), "{result:?}");
    assert_eq!(result.crossings, [Crossing::Beyond]);
}
#[test]
fn admission_measures_the_inclusive_seventh_day_and_requires_the_archive_sum() {
    let case = go(SUM);
    warning(&judged(&case, &report(KEY, 6)), "6 days");
    let ok = judged(&case, &report(KEY, 7));
    assert!(
        matches!(ok.outcome, Outcome::Clear { examined: 1, .. }),
        "{ok:?}"
    );
    warning(
        &judged(
            &go(&SUM.replace("v1.0.0 ", "v1.0.0/go.mod ")),
            &report(KEY, 7),
        ),
        "digest",
    );
}

#[test]
fn admission_rejects_mismatched_days_missing_records_and_replacements() {
    let case = go(SUM);
    let mut evidence = report(KEY, 5);
    evidence.facts[0].value = 7.;
    assert!(matches!(
        judged(&case, &evidence).outcome,
        Outcome::Unknown { .. }
    ));
    evidence = report(KEY, 5);
    evidence.facts.clear();
    assert!(matches!(
        judged(&case, &evidence).outcome,
        Outcome::Unknown { .. }
    ));
    let mut replaced = case;
    replaced
        .files
        .get_mut("go.mod")
        .unwrap()
        .push_str("replace example.org/a => ../local\n");
    assert!(matches!(
        judged(&replaced, &report(KEY, 7)).outcome,
        Outcome::Unknown { .. }
    ));
}

#[test]
fn admission_age_exception_does_not_cover_a_missing_archive() {
    let mut e = report(KEY, 3);
    let text = e.facts[0].text.as_mut().unwrap();
    *text = text.replace(r#""state""#, r#""waived":true,"state""#);
    let accepted = judged(&go(SUM), &e);
    assert_eq!(accepted.crossings, [Crossing::NoMark], "{accepted:?}");
    warning(&judged(&go("example.org/a v1.0.0 h1:bad\n"), &e), "digest");
}

#[test]
fn admission_changed_source_and_unrelated_local_crates() {
    let key = "cargo/paint@1.2.3";
    let mut e = report(key, 12);
    let text = e.facts[0].text.as_mut().unwrap();
    *text = text.replace("implicit", "registry");
    let lock = |source: &str| {
        [("Cargo.lock".into(),format!("version = 4\n[[package]]\nname = \"local\"\nversion = \"0.1.0\"\n[[package]]\nname = \"paint\"\nversion = \"1.2.3\"\nsource = \"{source}\"\nchecksum = \"{}\"\n","c".repeat(64)))].into()
    };
    let case = Case {
        files: lock("git+https://example.invalid/paint"),
        base: Some(lock(
            "registry+https://github.com/rust-lang/crates.io-index",
        )),
        ..Case::default()
    };
    let outcome = judged(&case, &e);
    warning(&outcome, "source");
    assert!(!format!("{:?}", outcome.outcome).contains("example.invalid"));
}

#[test]
fn admission_absent_publication_evidence_does_not_hide_a_missing_digest() {
    let mut e = report(KEY, 4);
    e.facts.clear();
    e.done.insert(ROW.into(), Vec::new());
    e.left_out.push(crate::adapters::LeftOut::new(
        ROW,
        KEY,
        crate::engine::answer::Reason::ItemLeftOut,
    ));
    let result = judged(&go(""), &e);
    let Outcome::Found { rows, open, .. } = result.outcome else {
        panic!("{result:?}")
    };
    assert_eq!(rows.len(), 1);
    assert!(rows[0].0.text.contains("digest"));
    assert_eq!(open.len(), 1);
}
#[test]
fn admission_uses_the_weakest_archive_record_once_across_installations() {
    let mut e = report("npm/a@1.0.0", 3);
    let text = e.facts[0].text.as_mut().unwrap();
    *text = text.replace(r#""state""#, r#""waived":true,"state""#);
    let lock = r#"{"lockfileVersion":3,"packages":{"node_modules/a":{"version":"1.0.0","integrity":"sha256-YWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWE="},"node_modules/b/node_modules/a":{"version":"1.0.0"}}}"#;
    for data in [lock.to_string(), lock.replace("},", "},\n")] {
        let case = Case {
            files: [("package-lock.json".into(), data)].into(),
            base: Some(std::collections::BTreeMap::new()),
            ..Case::default()
        };
        warning(&judged(&case, &e), "digest");
    }
}

#[test]
fn admission_with_no_adapter_does_not_read_broken_locks() {
    let catalog = Catalog::load().unwrap();
    let case = Case {
        files: [("Cargo.lock".into(), "broken = ".into())].into(),
        base: Some(std::collections::BTreeMap::new()),
        ..Case::default()
    };
    let result = case
        .judge(
            catalog.find(ROW).unwrap(),
            &super::super::UNIT,
            Beside::NOTHING,
        )
        .unwrap();
    let Outcome::Unknown { why, .. } = result.outcome else {
        panic!("{result:?}")
    };
    assert_eq!(why, [crate::engine::answer::Reason::ToolAbsent]);
}

#[test]
fn admission_unreadable_prior_source_cannot_establish_an_old_version() {
    let path = "package-lock.json";
    let current = r#"{"lockfileVersion":3,"packages":{"node_modules/a":{"version":"1.0.0"}}}"#;
    let prior = current.replace(r#""version":"#, r#""resolved":5,"version":"#);
    let case = Case {
        files: [(path.into(), current.into())].into(),
        base: Some([(path.into(), prior)].into()),
        ..Case::default()
    };
    let answer = judged(&case, &report("npm/a@1.0.0", 7));
    assert!(
        matches!(answer.outcome, Outcome::Unknown { .. }),
        "{answer:?}"
    );
}

#[test]
fn admission_secondary_base_moves_are_not_new() {
    use crate::engine::{Work, facts::FactSet};
    use crate::formats::{FormatFile, Formats};
    use std::{path::Path, sync::Arc};
    let read = |name: &str| {
        let path = Arc::from(Path::new(name));
        let mut data = Formats::default();
        data.read(
            &FormatFile {
                path: &path,
                text: MODULE,
            },
            &Work::new(u64::MAX, None, FactSet::ALL),
        );
        assert_eq!(data.gaps, []);
        data
    };
    let head = read("app/go.mod");
    let bases = [Formats::default(), read("old/go.mod")];
    assert!(matches!(
        super::selected(&head, &bases),
        Err(crate::engine::answer::Reason::UnclearLink)
    ));
}

#[test]
fn admission_malformed_empty_headers_do_not_establish_a_base() {
    let key = "pypi/brush@1.2.3";
    let mut e = report(key, 12);
    let text = e.facts[0].text.as_mut().unwrap();
    *text = text.replace("implicit", "registry");
    let file = "uv.lock";
    let lock = format!(
        "version=1\n[[package]]\nname='brush'\nversion='1.2.3'\nsource={{registry='https://pypi.org/simple'}}\nsdist={{hash='sha256:{}'}}\n",
        "a".repeat(64)
    );
    for header in ["[revision]", "requires-python=[]", "revision=-1"] {
        let case = Case {
            files: [(file.into(), lock.clone())].into(),
            base: Some([(file.into(), format!("version=1\n{header}\n"))].into()),
            ..Case::default()
        };
        let result = judged(&case, &e);
        assert!(
            matches!(result.outcome, Outcome::Unknown { .. }),
            "{result:?}"
        );
    }
}

#[test]
fn admission_a_missing_source_does_not_hide_a_known_publication() {
    let mut e = report("npm/a@1.0.0", 3);
    let text = e.facts[0].text.as_mut().unwrap();
    *text = text.replace("implicit", "registry");
    let lock = r#"{"lockfileVersion":3,"packages":{"node_modules/a":{"version":"1.0.0","integrity":"sha256-YWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWE="},
 "node_modules/b/node_modules/a":{"version":"1.0.0","resolved":"https://registry.npmjs.org/a/-/a-1.0.0.tgz","integrity":"sha256-YWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWE="}}}"#;
    let case = Case {
        files: [("package-lock.json".into(), lock.into())].into(),
        base: Some(std::collections::BTreeMap::new()),
        ..Case::default()
    };
    let result = judged(&case, &e);
    let Outcome::Found { rows, open, .. } = result.outcome else {
        panic!("{result:?}")
    };
    assert_eq!(rows.len(), 1);
    assert!(rows[0].0.text.contains("3 days"));
    assert_eq!(rows[0].0.place.lines.unwrap().first, 2);
    assert_eq!(open.len(), 1);
    let updated = e.facts[0].text.as_mut().unwrap();
    *updated = updated.replace(r#""state""#, r#""waived":true,"state""#);
    let accepted = judged(&case, &e);
    assert_eq!(accepted.crossings, [Crossing::NoMark], "{accepted:?}");
    let Outcome::Found {
        open: remaining, ..
    } = accepted.outcome
    else {
        panic!("{accepted:?}")
    };
    assert_eq!(remaining.len(), 1);
}
