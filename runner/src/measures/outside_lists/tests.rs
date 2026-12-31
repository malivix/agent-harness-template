//! Dated versions compared against the same target on both sides.
use crate::adapters::{Evidence, EvidenceFact, Request};
use crate::engine::answer::{Amount, Outcome};
use crate::measures::{Catalog, Crossing, Judged};
use crate::parsers::facts::{Beside, Case};

const ROW: &str = "technical-lag";
const OLD: &str = "golang/example.org/a@v1.0.0";
const NEW: &str = "golang/example.org/a@v1.1.0";
const FILE: &str = "lib/go.mod";

fn sample() -> (Case, Evidence) {
    let files = |version: &str| {
        [(
            FILE.to_owned(),
            format!("module example.org/app\nrequire example.org/a {version}\n"),
        )]
        .into()
    };
    let case = Case {
        files: files("v1.0.0"),
        base: Some(files("v1.1.0")),
        ..Case::default()
    };
    let request = Request {
        adapter: "outside_lists".into(),
        id: "sample".into(),
        ..Request::default()
    };
    let mut reports = Evidence::begin(&request, "registry-releases", "1");
    reports
        .done
        .insert(ROW.into(), vec![OLD.into(), NEW.into()]);
    for (name, date, value) in [(NEW, "2025-01-12", 0.), (OLD, "2025-01-01", 11.)] {
        reports.facts.push(EvidenceFact {
            row: ROW.into(),
            item: name.into(),
            name: Some(name.into()),
            value,
            unit: Some("days".into()),
            text: Some(format!("2025-01-31 {date} 2025-01-12")),
            base: None,
            path: None,
            line: None,
            tries: None,
        });
    }
    (case, reports)
}

fn answer(case: &Case, reports: &Evidence) -> Judged {
    let catalog = Catalog::load().unwrap();
    let row = catalog.find(ROW).unwrap();
    case.judge(
        row,
        &super::UNIT,
        Beside {
            evidence: Some(reports),
            ..Beside::NOTHING
        },
    )
    .unwrap()
}

#[test]
fn the_older_of_two_versions_has_more_lag_even_when_it_is_listed_last() {
    let (case, reports) = sample();
    let judged = answer(&case, &reports);
    let Outcome::Found { rows, open, .. } = judged.outcome else {
        panic!("{judged:?}")
    };
    assert!(open.is_empty(), "{open:?}");
    assert_eq!(rows.len(), 2);
    let index = rows
        .iter()
        .position(|(f, _)| f.place.name.as_deref() == Some(OLD))
        .unwrap();
    assert_eq!(rows[index].0.sides.head.amount, Amount::Number(11.));
    assert_eq!(judged.crossings[index], Crossing::Beyond);
    assert_eq!(judged.crossings[1 - index], Crossing::NoMark);
}

#[test]
fn the_request_covers_every_side_once_including_indirect_modules_but_not_go_sum_history() {
    use crate::engine::{Work, facts::FactSet};
    use crate::formats::{FormatFile, Formats};
    use std::{path::Path, sync::Arc};
    let read = |path: &str, text: &str| {
        let mut data = Formats::default();
        let path = Arc::from(Path::new(path));
        data.read(
            &FormatFile { path: &path, text },
            &Work::new(u64::MAX, None, FactSet::ALL),
        );
        assert!(data.gaps.is_empty(), "{data:?}");
        data
    };
    let head = read(
        FILE,
        "module example.org/app\nrequire example.org/a v1.0.0\n",
    );
    let other = read(
        FILE,
        "module example.org/app\nrequire example.org/a v1.1.0 // indirect\n",
    );
    let history = read("lib/go.sum", "example.org/b v1.0.0 h1:A\n");
    let npm = read(
        "lib/package-lock.json",
        r#"{"lockfileVersion":3,"packages":{"node_modules/@scope/a":{"version":"1.0.0","resolved":"https://registry.npmjs.org/@scope/a/-/a-1.0.0.tgz"}}}"#,
    );
    let bases = [head.clone(), other, history, npm];
    assert_eq!(
        super::release_items(&head, &bases),
        [OLD, NEW, "npm/@scope/a@1.0.0"]
    );
}

#[test]
fn a_contradictory_lookup_cannot_be_a_measured_downgrade() {
    for index in 0..6 {
        let (case, mut reports) = sample();
        match index {
            0 => reports.facts[1].value = 12.,
            1 => reports.facts[1].item = NEW.into(),
            2 => reports.facts.push(reports.facts[1].clone()),
            3 => reports.facts[1].unit = Some("years".into()),
            4 => reports.facts[0].text = Some("2025-01-30 2025-01-12 2025-01-12".into()),
            _ => reports.facts[1].base = Some(0.),
        }
        let result = answer(&case, &reports);
        assert!(
            matches!(result.outcome, Outcome::Unknown { .. }),
            "{index} {result:?}"
        );
    }
}

#[test]
fn an_unread_package_on_either_side_must_not_look_complete() {
    for (path, text) in [
        (
            "other/Cargo.lock",
            "version=4\n[[package]]\nname='local'\nversion='1.0.0'\nsource=7\n",
        ),
        (
            "other/package-lock.json",
            r#"{"lockfileVersion":4,"packages":{}}"#,
        ),
        ("other/uv.lock", "version=1\npackage='not a table'\n"),
    ] {
        for on_base in [false, true] {
            let (mut case, report) = sample();
            let files = if on_base {
                case.base.as_mut().unwrap()
            } else {
                &mut case.files
            };
            files.insert(path.into(), text.into());
            let judged = answer(&case, &report);
            assert!(
                matches!(judged.outcome, Outcome::Unknown { .. }),
                "{path} {on_base} {judged:?}"
            );
        }
    }
}

#[test]
fn no_base_keeps_the_number_and_the_comparison_gap() {
    let (mut case, mut report) = sample();
    case.base = None;
    report.facts.swap_remove(0);
    report.done.insert(ROW.into(), vec![OLD.into()]);
    let result = answer(&case, &report);
    assert!(
        matches!(result.outcome, Outcome::Found { .. }),
        "{result:?}"
    );
    assert!(
        result.crossings.contains(&Crossing::NotComparable),
        "{result:?}"
    );
}

#[test]
fn an_omission_does_not_hide_an_independent_downgrade() {
    use crate::adapters::LeftOut;
    use crate::engine::answer::Reason;
    let (mut case, mut report) = sample();
    case.files
        .get_mut(FILE)
        .unwrap()
        .push_str("require example.org/b v2.0.0\n");
    report.left_out.push(LeftOut::new(
        ROW,
        "golang/example.org/b@v2.0.0",
        Reason::ItemLeftOut,
    ));
    let judged = answer(&case, &report);
    let Outcome::Found { rows, open, .. } = judged.outcome else {
        panic!("{judged:?}")
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(judged.crossings, [Crossing::Beyond]);
    assert!(open.iter().any(|g| g.reason == Reason::ItemLeftOut));
}

#[test]
fn a_registry_chosen_by_local_npm_settings_has_no_public_identity() {
    use crate::engine::{Work, facts::FactSet};
    use crate::formats::{FormatFile, Formats};
    use std::{path::Path, sync::Arc};
    let path = Arc::from(Path::new("package-lock.json"));
    let text = r#"{"lockfileVersion":3,"packages":{"node_modules/a":{"version":"1.0.0"}}}"#;
    let mut formats = Formats::default();
    formats.read(
        &FormatFile { path: &path, text },
        &Work::new(u64::MAX, None, FactSet::ALL),
    );
    assert_eq!(formats.locks.len(), 1);
    assert_eq!(super::release_items(&formats, &[]), Vec::<String>::new());
}
