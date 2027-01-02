use crate::engine::answer::Outcome;
use crate::measures::{Catalog, UNITS};
use crate::parsers::facts::{Beside, Case};

fn compare(old: &str, now: &str, trial: &str) -> Outcome {
    let report = serde_json::json!({"repo":"demo","decisions":{
        "tree":"aa","complete":true,"trials":serde_json::from_str::<serde_json::Value>(trial).unwrap()
    }});
    let case = Case {
        files: [("app.py".to_owned(), now.to_owned())]
            .into_iter()
            .collect(),
        base: Some(
            [("app.py".to_owned(), old.to_owned())]
                .into_iter()
                .collect(),
        ),
        task: Some("return prices".to_owned()),
        states: vec![("HEAD".to_owned(), "aa".to_owned())],
        work: Some(serde_json::from_value(report).unwrap()),
        ..Case::default()
    };
    judge(&case)
}

fn judge(case: &Case) -> Outcome {
    let catalog = Catalog::load().unwrap();
    let row = catalog.find("unasked-decisions").unwrap();
    let unit = UNITS
        .iter()
        .find(|e| e.unit.name() == row.unit)
        .unwrap()
        .unit;
    case.judge(row, unit, Beside::NOTHING).unwrap().outcome
}

#[test]
fn ask_only_about_a_new_choice_that_passed_both_ways() {
    let old = "def limit(n):\n    return n < 99\n";
    let now = "def limit(n):\n    return n < 100\n";
    let trial = r#"[["app.py",2,16,"limit","100","99","suite","pass","pass"]]"#;
    let got = compare(old, now, trial);
    let Outcome::Found { rows, .. } = got else {
        panic!("{got:?}")
    };
    assert_eq!(rows.len(), 1);
    let (hit, _) = &rows[0];
    assert!(hit.text.contains("limit") && !hit.text.contains("100"));
    assert_eq!(hit.question.as_ref().unwrap().status, "Open");
    let seen = trial.replace(r#""pass","pass""#, r#""pass","assertion""#);
    assert!(matches!(compare(old, now, &seen), Outcome::Clear { .. }));
    let fail = seen.replace("assertion", "build");
    assert!(matches!(compare(old, now, &fail), Outcome::Unknown { .. }));
    let edit = now.replace("return", "return 0 or");
    let moved = trial.replace(",16,", ",21,");
    assert!(!matches!(
        compare(now, &edit, &moved),
        Outcome::Found { .. }
    ));
}

#[test]
fn two_limits_on_one_line_need_different_answers() {
    let trial = r#"[["app.py",2,16,"limit","100","99","a","pass","pass"],
                     ["app.py",2,28,"limit","100","99","a","pass","pass"]]"#;
    let now = "def limit(x,y):\n    return x < 100 and y < 100\n";
    let got = compare("", now, trial);
    let Outcome::Found { rows, .. } = got else {
        panic!("{got:?}")
    };
    assert_eq!(rows.len(), 2);
    assert_ne!(
        rows[0].0.question.as_ref().unwrap().key,
        rows[1].0.question.as_ref().unwrap().key
    );
}

#[test]
fn two_spans_for_one_edit_are_ambiguous() {
    let trial = r#"[["app.py",2,16,"limit","100","99","a","pass","pass"],
                     ["app.py",2,12,"branch","n < 100","n < 99","b","pass","assertion"]]"#;
    let now = "def limit(n):\n    return n < 100\n";
    assert!(matches!(compare("", now, trial), Outcome::Unknown { .. }));
}

#[test]
fn contradictory_labels_cannot_hide_a_test_failure() {
    let trial = r#"[["app.py",2,16,"limit","100","99","a","pass","pass"],
                     ["app.py",2,16,"default","100","99","b","pass","assertion"]]"#;
    let now = "def limit(n):\n    return n < 100\n";
    assert!(matches!(compare("", now, trial), Outcome::Unknown { .. }));
}

#[test]
fn neither_a_fragment_of_a_number_nor_a_comment_is_a_decision() {
    let trial = r#"[["app.py",2,16,"limit","100","99","suite","pass","pass"]]"#;
    for now in [
        "def limit(n):\n    return n < 1000\n",
        "def limit(n):\n    return n # 100\n",
    ] {
        assert!(matches!(compare("", now, trial), Outcome::Unknown { .. }));
    }
}

#[test]
fn the_current_report_must_identify_a_surviving_condition_and_its_test() {
    use crate::mutants::{MutantReport, ReportScope};
    let mut report = MutantReport::new("aa".to_owned(), ReportScope::Change);
    report.tests_asked = 1;
    report.tests_all = 1;
    report.mutants.push(
        serde_json::from_value(serde_json::json!({
            "id":1,"path":"app.py","line":2,"kind":"turned_condition","function":"choose",
            "was":"ready","now":"not ready","state":"survived","reached_by":["test_choose"]
        }))
        .unwrap(),
    );
    let case = |data: &MutantReport| Case {
        files: [(
            "app.py".to_owned(),
            "def choose(ready):\n    if ready:\n        return 2\n    return 3\n".to_owned(),
        )]
        .into_iter()
        .collect(),
        base: Some(std::collections::BTreeMap::new()),
        task: Some("adjust output".to_owned()),
        states: vec![("HEAD".to_owned(), "aa".to_owned())],
        mutation_report: Some(data.clone()),
        clean_tree: Some("aa".to_owned()),
        ..Case::default()
    };
    let ask = |data: &MutantReport| judge(&case(data));
    let got = ask(&report);
    assert!(matches!(got, Outcome::Found { .. }), "{got:?}");
    let mut dirty = case(&report);
    dirty.clean_tree = None;
    assert!(matches!(judge(&dirty), Outcome::Unknown { .. }));
    let mut conflicting = case(&report);
    conflicting.work = Some(serde_json::from_value(serde_json::json!({"repo":"demo","decisions":{
        "tree":"aa","complete":true,"trials":[["app.py",2,8,"branch","ready","not ready","test_choose","pass","assertion"]]
    }})).unwrap());
    assert!(matches!(judge(&conflicting), Outcome::Unknown { .. }));
    conflicting.work = Some(serde_json::from_value(serde_json::json!({"repo":"demo","decisions":{
        "tree":"aa","complete":true,"trials":[["app.py",2,5,"branch","if ready","if not ready","test_choose","pass","assertion"]]
    }})).unwrap());
    assert!(matches!(judge(&conflicting), Outcome::Unknown { .. }));
    let mut missing = report.clone();
    missing.mutants[0].reached_by.clear();
    assert!(matches!(ask(&missing), Outcome::Unknown { .. }));
    let mut stale = report.clone();
    stale.tree = "bb".to_owned();
    assert!(matches!(ask(&stale), Outcome::Unknown { .. }));
    let mut missed = report.clone();
    missed.mutants[0].noticed_by.push("test_choose".to_owned());
    assert!(matches!(ask(&missed), Outcome::Unknown { .. }));
    report.mutants[0].was = "different".to_owned();
    assert!(matches!(ask(&report), Outcome::Unknown { .. }));
}

#[test]
fn a_condition_can_start_after_the_line_of_its_if() {
    use crate::mutants::{MutantReport, ReportScope};
    let mut report = MutantReport::new("aa".to_owned(), ReportScope::Change);
    report.tests_asked = 1;
    report.tests_all = 1;
    report.mutants.push(
        serde_json::from_value(serde_json::json!({
            "id":1,"path":"app.rs","line":2,"kind":"turned_condition","function":"choose",
            "was":"ready","now":"!ready","state":"survived","reached_by":["test_choose"]
        }))
        .unwrap(),
    );
    let mut case = Case {
        files: [(
            "app.rs".to_owned(),
            "fn choose(ready: bool) -> i32 {\n    if\n        ready { 2 } else { 3 }\n}\n"
                .to_owned(),
        )]
        .into_iter()
        .collect(),
        base: Some(std::collections::BTreeMap::new()),
        task: Some("adjust output".to_owned()),
        states: vec![("HEAD".to_owned(), "aa".to_owned())],
        clean_tree: Some("aa".to_owned()),
        mutation_report: Some(report),
        ..Case::default()
    };
    assert!(matches!(judge(&case), Outcome::Found { .. }));
    case.work=Some(serde_json::from_value(serde_json::json!({"repo":"demo","decisions":{
        "tree":"aa","complete":true,"trials":[["app.rs",3,9,"branch","ready","!ready","test_choose","pass","assertion"]]
    }})).unwrap());
    assert!(matches!(judge(&case), Outcome::Unknown { .. }));
}
