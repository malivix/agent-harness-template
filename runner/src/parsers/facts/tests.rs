//! An adapter that lies gets no row past the runner.

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::{Value, json};

use super::{Asked, Beside, Case, RowCases, result};
use crate::adapters::{ADAPTERS, Evidence, OldReports, Request};
use crate::checks::ProgramOutput;
use crate::engine::answer::{Outcome, Reason};
use crate::fixture::Fixture;
use crate::measures::{Catalog, UNITS};

const GATE: &str = "test-pass-gate";
const EXAMPLES: &str = "examples-that-run";
const ROWS: [&str; 2] = [GATE, EXAMPLES];

const PASSED: &str = r#"<testsuites><testsuite name="shop" tests="1" failures="0">
<testcase classname="shop" name="adds" time="0.01"/></testsuite></testsuites>"#;

/// A question about two reports for two rows, and the honest answer of the built-in adapter.
struct Asking {
    /// The reports lie in it.
    _fixture: Fixture,
    asked: Asked,
    honest: Value,
}

impl Asking {
    fn new(test: &str) -> Self {
        let fixture = Fixture::new(test);
        fixture.write("one.xml", PASSED);
        fixture.write("two.xml", PASSED);
        let item = |name: &str| format!("report:{}", fixture.root().join(name).display());
        let items = ROWS.map(|row| (row.to_owned(), vec![item("one.xml"), item("two.xml")]));
        let question = Request {
            format: 1,
            id: String::new(),
            adapter: "test_reports".to_owned(),
            tree: "a".repeat(64),
            bases: vec!["b".repeat(40)],
            changed: Vec::new(),
            rows: ROWS.map(str::to_owned).to_vec(),
            items: BTreeMap::from(items),
            probes: Vec::new(),
            seed: 1,
            deadline_s: 1,
            folder: String::new(),
            label: String::new(),
        };
        let asked = Asked::open(
            &fixture.root().join("rooms"),
            question,
            OldReports::default(),
        )
        .unwrap();
        let adapter = ADAPTERS.iter().find(|own| own.name() == "test_reports");
        let path = &asked.variables()[0].1;
        let text = Request::serve(*adapter.unwrap(), path.as_ref()).unwrap();
        Self {
            _fixture: fixture,
            asked,
            honest: serde_json::from_str(&text).unwrap(),
        }
    }

    /// Why each row is unknown after the lie, and nothing for a row that is clear.
    fn after(&self, lie: impl FnOnce(&mut Value)) -> [Vec<Reason>; 2] {
        let mut answer = self.honest.clone();
        lie(&mut answer);
        assert_ne!(answer, self.honest, "the lie changed nothing");
        reasons(&self.asked.believed(answer.to_string().as_bytes()))
    }
}

fn reasons(evidence: &Evidence) -> [Vec<Reason>; 2] {
    let catalog = Catalog::load().unwrap();
    ROWS.map(|name| {
        let row = catalog.find(name).unwrap();
        let entry = UNITS.iter().find(|entry| entry.unit.name() == row.unit);
        let beside = Beside {
            evidence: Some(evidence),
            ..Beside::NOTHING
        };
        let judged = Case::default().judge(row, entry.unwrap().unit, beside);
        match judged.unwrap().outcome {
            Outcome::Clear { .. } => Vec::new(),
            Outcome::Unknown { why, .. } => why,
            other @ (Outcome::Found { .. }
            | Outcome::Unchanged { .. }
            | Outcome::NoneNew { .. }
            | Outcome::NotHere) => {
                panic!("{other:?}")
            }
        }
    })
}

fn judged(evidence: &Evidence) -> crate::checks::CheckOutput {
    let catalog = Catalog::load().unwrap();
    result(evidence, (&catalog, Err(Reason::NothingDeclared)), "QM-01")
}

fn both(reason: Reason) -> [Vec<Reason>; 2] {
    [vec![reason], vec![reason]]
}

fn remove_first(list: &mut Value) {
    let kept = list.as_array().unwrap()[1..].to_vec();
    *list = json!(kept);
}

#[test]
fn an_honest_answer_is_clear() {
    let asking = Asking::new("an_honest_answer_is_clear");
    let evidence = asking.asked.believed(asking.honest.to_string().as_bytes());
    assert_eq!(reasons(&evidence), [vec![], vec![]]);
    let output = judged(&evidence);
    assert_eq!((output.examined, output.expected), (4, Some(4)));
    assert_eq!((output.unread, output.findings), (vec![], vec![]));
}

#[test]
fn a_finding_reaches_the_step_and_a_gap_makes_it_unknown() {
    let asking = Asking::new("a_finding_reaches_the_step_and_a_gap_makes_it_unknown");
    let mut answer = asking.honest.clone();
    let item = answer["done"][GATE][0].clone();
    let fact = |name: &str, base: u32| {
        json!({ "row": GATE, "item": item, "path": "src/a.rs", "line": 3, "value": 1.0,
                "base": base, "unit": null, "tries": null, "name": name })
    };
    answer["facts"] = json!([fact("new", 0), fact("old", 1)]);
    let evidence = asking.asked.believed(answer.to_string().as_bytes());
    let output = judged(&evidence);
    assert_eq!(output.unread, []);
    let [finding] = &output.findings[..] else {
        panic!("{:?}", output.findings);
    };
    assert_eq!(finding.message, "test-pass-gate: new: seen in the report");
    assert_eq!((finding.line, finding.qm.as_str()), (Some(3), "QM-01"));

    remove_first(&mut answer["done"][EXAMPLES]);
    let doubtful = asking.asked.believed(answer.to_string().as_bytes());
    let result = judged(&doubtful);
    assert_eq!((result.examined, result.expected), (3, Some(4)));
    assert_eq!((result.findings.len(), result.unread.len()), (1, 1));
}

#[test]
fn an_answer_that_is_cut_or_empty_is_unknown() {
    let asking = Asking::new("an_answer_that_is_cut_or_empty_is_unknown");
    let text = asking.honest.to_string();
    for end in 1..text.len() {
        let evidence = asking.asked.believed(&text.as_bytes()[..end]);
        assert_eq!(evidence.done, BTreeMap::new());
        assert_eq!(evidence.left_out[0].reason(), Reason::ReportCut, "{end}");
    }
    assert_eq!(
        asking.after(|own| own["complete"] = json!(false)),
        both(Reason::ReportCut)
    );
    for empty in ["", " \n"] {
        let evidence = asking.asked.believed(empty.as_bytes());
        assert_eq!(reasons(&evidence), both(Reason::NotReported));
    }
    let evidence = asking.asked.believed(b"\xff all good");
    assert_eq!(reasons(&evidence), both(Reason::UnknownForm));
}

#[test]
fn an_answer_to_something_else_is_unknown() {
    let asking = Asking::new("an_answer_to_something_else_is_unknown");
    let other = json!("c".repeat(64));
    let after = |key: &str| asking.after(|own| own[key] = other.clone());
    assert_eq!(after("tree"), both(Reason::OtherTree));
    for key in ["request", "request_hash", "adapter"] {
        assert_eq!(after(key), both(Reason::NotReported), "{key}");
    }
    let row = asking.after(|own| own["done"]["test-time"] = json!(["x"]));
    assert_eq!(row, both(Reason::NotReported));
    let probe = asking.after(|own| own["probe_facts"]["mine"] = json!([]));
    assert_eq!(probe, both(Reason::NotReported));
}

#[test]
fn an_item_that_is_forgotten_or_left_out_opens_its_row_only() {
    let asking = Asking::new("an_item_that_is_forgotten_or_left_out_opens_its_row_only");
    // Both rows have the same items, and the other row has done them all.
    let forgotten = asking.after(|own| remove_first(&mut own["done"][EXAMPLES]));
    assert_eq!(forgotten, [vec![], vec![Reason::NotReported]]);
    let silent = asking.after(|own| {
        own["done"].as_object_mut().unwrap().remove(GATE);
    });
    assert_eq!(silent, [vec![Reason::NotReported], vec![]]);
    let item = asking.honest["done"][GATE][0].clone();
    let left = json!([{ "row": GATE, "item": item, "why": "no time" }]);
    // It is still among the done ones: the doubt counts.
    let left_out = asking.after(|own| own["left_out"] = left.clone());
    assert_eq!(left_out, [vec![Reason::ItemLeftOut], vec![]]);
}

#[test]
fn an_item_that_nobody_asked_for_opens_its_row() {
    let asking = Asking::new("an_item_that_nobody_asked_for_opens_its_row");
    let invented = asking.after(|own| own["done"][GATE][0] = json!("report:other.xml"));
    assert_eq!(invented, [vec![Reason::NotReported], vec![]]);
    let more = asking.after(|own| own["more_items"] = json!({ GATE: ["new"] }));
    assert_eq!(more, [vec![Reason::NotReported], vec![]]);
}

#[test]
fn a_probe_that_is_always_or_never_true_fails() {
    let asking = Asking::new("a_probe_that_is_always_or_never_true_fails");
    let ids: Vec<String> = asking
        .asked
        .request()
        .probes
        .iter()
        .map(|own| own.id.clone())
        .collect();
    assert_eq!(ids.len(), 4);
    let probes = &asking.honest["probe_facts"];
    let of = |row: &str| {
        let facts = ids.iter().flat_map(|id| probes[id].as_array().unwrap());
        facts
            .filter(|fact| fact["row"] == row)
            .cloned()
            .collect::<Vec<_>>()
    };
    let always = asking.after(|own| {
        for probe in &asking.asked.request().probes {
            own["probe_facts"][&probe.id] = json!(of(&probe.row));
        }
    });
    assert_eq!(always, both(Reason::ProbeFailed));
    let never = asking.after(|own| {
        for id in &ids {
            own["probe_facts"][id] = json!([]);
        }
    });
    assert_eq!(never, both(Reason::ProbeFailed));
    let silent = asking.after(|own| own["probe_facts"] = json!({}));
    assert_eq!(silent, both(Reason::ProbeFailed));
}

#[test]
fn one_probe_speaks_for_one_row() {
    let asking = Asking::new("one_probe_speaks_for_one_row");
    let probes = &asking.asked.request().probes;
    // The facts of the first row stand in every probe, under the name of the first row.
    let only_first = asking.after(|own| {
        let facts = own["probe_facts"].clone();
        for probe in probes.iter().filter(|probe| probe.row == EXAMPLES) {
            let first = probes.iter().find(|other| {
                let is_fault = facts[&other.id] != json!([]);
                other.row == GATE && is_fault == (facts[&probe.id] != json!([]))
            });
            own["probe_facts"][&probe.id] = facts[&first.unwrap().id].clone();
        }
    });
    assert_eq!(only_first, [vec![], vec![Reason::ProbeFailed]]);
}

#[test]
fn a_program_that_fails_or_is_late_is_not_heard() {
    let asking = Asking::new("a_program_that_fails_or_is_late_is_not_heard");
    let output = |status| ProgramOutput {
        signal: None,
        status,
        stdout: asking.honest.to_string().into_bytes(),
        stderr: Vec::new(),
    };
    let after = |status, seconds| {
        let spent = Duration::from_secs(seconds);
        reasons(&asking.asked.answer(&output(status), spent))
    };
    assert_eq!(after(Some(0), 0), [vec![], vec![]]);
    assert_eq!(after(Some(0), 2), both(Reason::Deadline));
    assert_eq!(after(Some(1), 0), both(Reason::ToolFailed));
    assert_eq!(after(None, 0), both(Reason::ToolFailed));
}

/// Names that lead out of the folder of a case, or into the data of Git, where a file can start
/// programs.
fn bad_names(outside: &std::path::Path) -> Vec<String> {
    let words = [
        "",
        ".",
        "..",
        "../out",
        "a/../../out",
        "/out",
        ".git/config",
        "a/.GIT/x",
    ];
    let own = words.map(str::to_owned).into_iter();
    own.chain([outside.join("mine").display().to_string()])
        .collect()
}

#[test]
fn a_file_of_cases_cannot_name_a_place_outside() {
    let outside = Fixture::new("case_names_outside");
    for name in bad_names(outside.root()) {
        for side in ["files", "base", "both"] {
            for part in ["fault", "lookalike", "beyond", "within"] {
                let text = format!("[any.{part}.{side}]\n'good' = ''\n'{name}' = 'x'\n");
                let read = RowCases::read(&text, std::path::Path::new("cases.toml"));
                let error = read.unwrap_err().to_string();
                assert!(error.contains("no path inside"), "{side} `{name}`: {error}");
            }
        }
    }
}

#[test]
fn a_case_with_a_bad_name_writes_nothing_at_all() {
    let outside = Fixture::new("case_writes_outside");
    outside.write("mine", "mine");
    for name in bad_names(outside.root()) {
        let fixture = Fixture::new("case_writes_nothing");
        let files = ["a-good-one", &name].map(|name| (name.to_owned(), "other".to_owned()));
        let good = Case {
            files: BTreeMap::from(files),
            ..Case::default()
        };
        let folder = fixture.root().join("case");
        good.write(&folder).unwrap_err();
        assert!(!folder.exists(), "`{name}`");
        assert!(!fixture.root().join("out").exists(), "`{name}`");
    }
    let text = std::fs::read_to_string(outside.root().join("mine"));
    assert_eq!(text.unwrap(), "mine");
}

#[cfg(unix)]
#[test]
fn a_case_does_not_follow_a_link_out_of_its_folder() {
    use std::os::unix::fs::symlink;
    let outside = Fixture::new("case_link_outside");
    outside.write("mine", "mine");
    let fixture = Fixture::new("case_link");
    symlink(outside.root(), fixture.root().join("folder")).unwrap();
    symlink(outside.root().join("mine"), fixture.root().join("file")).unwrap();
    for name in ["folder/mine", "folder/new", "file"] {
        let case = Case {
            files: BTreeMap::from([(name.to_owned(), "other".to_owned())]),
            ..Case::default()
        };
        case.write(fixture.root()).unwrap_err();
    }
    let text = std::fs::read_to_string(outside.root().join("mine"));
    assert_eq!(text.unwrap(), "mine");
    assert!(!outside.root().join("new").exists());
}

#[test]
fn licence_conflicts_with_uncertain_history_remain_named_gaps() {
    use crate::engine::answer::{Bound, Claim, Finding, Gap, Newness, Origin, Place};
    use crate::measures::{Crossing, Judged, Level, MeasureId};
    let item = |name| Finding::new(Place::project().named(name), "rejected".to_owned());
    let rows = vec![
        (
            item("cargo/ink@1"),
            Newness::NotKnown(Gap::whole(Reason::UnclearLink)),
        ),
        (item("cargo/elm@1"), Newness::New),
    ];
    let judged = Judged {
        row: MeasureId("licence-conflicts"),
        level: Level::Weak,
        outcome: Outcome::Found {
            rows,
            bound: Bound::Exact,
            open: vec![],
            origin: Origin::Fresh,
        },
        test_only: vec![],
        declared_breaks: vec![],
        covered_by_default: vec![],
        startup: None,
        library_choices: vec![],
        test_runs: crate::measures::TestRuns::new(),
        crossings: vec![Crossing::NotComparable, Crossing::Beyond],
    };
    let mut output = super::CheckOutput::default();
    super::add(&mut output, judged, (Claim::Presence, "demo"));
    assert_eq!(output.findings.len(), 1);
    assert!(output.findings[0].message.contains("elm"));
    assert_eq!(output.unread.len(), 1);
    assert!(
        output.unread[0]
            .path
            .to_string_lossy()
            .contains("cargo/ink@1")
    );
    assert_eq!(output.unread[0].reason, Reason::UnclearLink);
}

#[test]
fn an_unreadable_target_is_one_gap_and_no_completed_build() {
    let name = "builds-per-target";
    let key = "lib/go.mod@linux-arm64[]";
    let catalog = Catalog::load().unwrap();
    let mut evidence = Evidence::begin(
        &Request {
            adapter: "builds".into(),
            ..Request::default()
        },
        "artifacts",
        "1",
    );
    evidence.done.insert(name.into(), vec![key.into()]);
    let gap = crate::engine::answer::Gap::file(
        &std::sync::Arc::from(std::path::Path::new(key)),
        Reason::Unreadable,
    );
    let output = super::result_with(&evidence, &catalog, "quality", |row| {
        let unit = UNITS.iter().find(|e| e.unit.name() == row.unit).unwrap();
        let mut result = Case::default().judge(
            row,
            unit.unit,
            Beside {
                evidence: Some(&evidence),
                ..Beside::NOTHING
            },
        )?;
        result.outcome = Outcome::Unknown {
            why: vec![Reason::Unreadable],
            open: vec![gap.clone()],
            origin: crate::engine::answer::Origin::Fresh,
        };
        Ok(result)
    });
    assert_eq!((output.examined, output.expected), (0, Some(1)));
    assert_eq!(output.unread, [gap]);
}

#[test]
fn a_rejected_row_cannot_keep_credit_for_its_reported_builds() {
    let name = "builds-per-target";
    let mut evidence = Evidence::begin(
        &Request {
            adapter: "builds".into(),
            ..Request::default()
        },
        "artifacts",
        "1",
    );
    evidence.done.insert(
        name.into(),
        vec![
            "lib/go.mod@linux-arm64[]".into(),
            "lib/go.mod@linux-arm64[fast]".into(),
        ],
    );
    let catalog = Catalog::load().unwrap();
    let output = super::result_with(&evidence, &catalog, "quality", |_| Err(Reason::UnknownForm));
    assert_eq!((output.examined, output.expected), (0, Some(2)));
    assert_eq!(output.unread.len(), 2);
    let absent = "lib/go.mod@linux-arm64[trace]";
    evidence.left_out.push(crate::adapters::LeftOut::new(
        name,
        absent,
        Reason::ToolAbsent,
    ));
    let mixed = super::result_with(&evidence, &catalog, "quality", |_| Err(Reason::UnknownForm));
    assert_eq!((mixed.examined, mixed.expected), (0, Some(3)));
    assert!(
        mixed
            .unread
            .iter()
            .any(|g| g.path.ends_with(absent) && g.reason == Reason::ToolAbsent)
    );
}

#[test]
fn rejecting_two_build_reports_tracks_their_missing_items_separately() {
    let mut evidence = Evidence::begin(
        &Request {
            adapter: "builds".into(),
            ..Request::default()
        },
        "artifacts",
        "1",
    );
    for name in ["reproducible-build", "shipped-size"] {
        evidence
            .done
            .insert(name.into(), vec!["linux/app.zip".into()]);
        evidence.left_out.push(crate::adapters::LeftOut::new(
            name,
            "linux/demo.zip",
            Reason::ToolAbsent,
        ));
    }
    let catalog = Catalog::load().unwrap();
    let output = super::result_with(&evidence, &catalog, "quality", |_| Err(Reason::UnknownForm));
    assert_eq!((output.examined, output.expected), (0, Some(4)));
    assert_eq!(
        output
            .unread
            .iter()
            .filter(|g| g.reason == Reason::ToolAbsent)
            .count(),
        2
    );
}

#[test]
fn spelling_cannot_credit_a_rejected_dictionary() {
    let mut report = Evidence::begin(
        &Request {
            adapter: "outside_lists".into(),
            ..Request::default()
        },
        "registry-releases",
        "1",
    );
    report.done.insert(
        "look-alike-package".into(),
        vec!["npm/example@1".into(), "cargo/example@2".into()],
    );
    let output = super::result_with(&report, &Catalog::load().unwrap(), "quality", |_| {
        Err(Reason::ListTooOld)
    });
    assert_eq!((output.examined, output.expected), (0, Some(2)));
    assert_eq!(output.unread.len(), 2);
}

#[test]
fn two_missing_score_publications_leave_two_named_gaps() {
    let mut report = Evidence::begin(
        &Request {
            adapter: "outside_lists".into(),
            ..Request::default()
        },
        "registry-releases",
        "1",
    );
    for name in ["cvss", "epss"] {
        report.left_out.push(crate::adapters::LeftOut::new(
            name,
            "publication",
            Reason::NotRecorded,
        ));
    }
    let catalog = Catalog::load().unwrap();
    let output = super::result_with(&report, &catalog, "quality", |_| Err(Reason::NotRecorded));
    assert_eq!((output.examined, output.expected), (0, Some(2)));
    let gaps = output
        .unread
        .iter()
        .map(|g| g.path.to_string_lossy())
        .collect::<Vec<_>>();
    assert_eq!(gaps, ["cvss", "epss"]);
}

#[test]
fn one_test_name_can_be_missing_in_two_separate_reports() {
    let catalog = Catalog::load().unwrap();
    let mut evidence = Evidence::begin(
        &Request {
            adapter: "named_tests".into(),
            ..Request::default()
        },
        "named-tests",
        "1",
    );
    for row in ["full-small-domain", "bounded-exhaustive"] {
        evidence.left_out.push(crate::adapters::LeftOut::new(
            row,
            "shape",
            Reason::NotRecorded,
        ));
    }
    let output = super::result_with(&evidence, &catalog, "quality", |_| Err(Reason::NotRecorded));
    assert_eq!((output.examined, output.expected), (0, Some(2)));
    assert_ne!(output.unread[0].path, output.unread[1].path);
}
