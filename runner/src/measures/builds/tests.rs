//! An exact size only has meaning for one target and the project's existing budget.
use crate::adapters::{Evidence, EvidenceFact, LeftOut, Request};
use crate::engine::answer::{BaseValue, Outcome, Reason, Value};
use crate::measures::{Catalog, Crossing, Judged};
use crate::parsers::facts::{Beside, Case};

const ROW: &str = "shipped-size";
const ITEM: &str = "linux/app.zip";
const RULE: &str = "harness/declared.toml";
const LIMIT: &str =
    "[[limit]]\nrow='shipped-size'\nplace='linux/app.zip'\nunit='bytes'\nvalue=100\n";

fn sample() -> (Case, Evidence) {
    let files = [(RULE.to_owned(), LIMIT.to_owned())];
    let case = Case {
        files: files.clone().into(),
        base: Some(files.into()),
        ..Case::default()
    };
    let request = Request {
        adapter: "builds".into(),
        id: "sample".into(),
        bases: vec!["base".into()],
        ..Request::default()
    };
    let mut report = Evidence::begin(&request, "artifacts", "1");
    report.done.insert(ROW.into(), vec![ITEM.into()]);
    report.facts.push(EvidenceFact {
        row: ROW.into(),
        item: ITEM.into(),
        name: Some(ITEM.into()),
        unit: Some("bytes".into()),
        value: 101.,
        base: Some(93.),
        text: None,
        line: None,
        path: None,
        tries: None,
    });
    (case, report)
}

fn answer(case: &Case, report: &Evidence) -> Judged {
    let catalog = Catalog::load().unwrap();
    let row = catalog.find(ROW).unwrap();
    case.judge(
        row,
        &super::UNIT,
        Beside {
            evidence: Some(report),
            ..Beside::NOTHING
        },
    )
    .unwrap()
}

#[test]
fn one_byte_over_the_base_budget_survives_a_branch_increase() {
    let (mut case, report) = sample();
    case.files.insert(RULE.into(), LIMIT.replace("100", "120"));
    let judged = answer(&case, &report);
    let Outcome::Found { rows, open, .. } = judged.outcome else {
        panic!("{judged:?}")
    };
    assert!(open.is_empty(), "{open:?}");
    assert_eq!(rows.len(), 1);
    let value = &rows[0].0;
    assert_eq!(value.place.name.as_deref(), Some(ITEM));
    assert_eq!(value.sides.head, Value::count(101));
    assert_eq!(value.sides.bases, [BaseValue::same(Value::count(93))]);
    assert!(
        value.text.contains("+8") && value.text.contains("100"),
        "{value:?}"
    );
    assert_eq!(judged.crossings, [Crossing::ByUnit]);
}

#[test]
fn equality_and_a_smaller_result_both_keep_the_actual_size() {
    let (case, mut report) = sample();
    for size in [100u32, 89] {
        report.facts[0].value = size.into();
        let judged = answer(&case, &report);
        assert_eq!(judged.crossings, [Crossing::NoMark], "{judged:?}");
        let Outcome::Found { rows, .. } = judged.outcome else {
            panic!("size not shown")
        };
        assert_eq!(rows[0].0.sides.head, Value::count(size.into()));
    }
}

#[test]
fn a_new_budget_or_inconsistent_unit_cannot_authorize_the_result() {
    let (mut case, report) = sample();
    for rule in [
        String::new(),
        LIMIT.replace("bytes", "kB"),
        LIMIT.replace("100", "1.5"),
        LIMIT.repeat(2),
    ] {
        case.base = Some([(RULE.into(), rule)].into());
        let judged = answer(&case, &report);
        assert!(
            matches!(judged.outcome, Outcome::Unknown { .. }),
            "{judged:?}"
        );
    }
}

#[test]
fn incomplete_or_impossible_sizes_cannot_pass() {
    let (case, report) = sample();
    for (size, previous) in [
        (0., Some(93.)),
        (101., None),
        (101., Some(-1.)),
        (0.1, Some(93.)),
        (1e20, Some(93.)),
    ] {
        let mut data = report.clone();
        data.facts[0].value = size;
        data.facts[0].base = previous;
        let judged = answer(&case, &data);
        assert!(
            matches!(judged.outcome, Outcome::Unknown { .. }),
            "{judged:?}"
        );
    }
}

#[test]
fn a_missing_target_keeps_its_own_name_and_preserves_a_known_size() {
    let (mut case, mut report) = sample();
    let other = "mac/app.zip";
    let rules = format!("{LIMIT}{}", LIMIT.replace(ITEM, other));
    case.files.insert(RULE.into(), rules);
    case.base = Some(case.files.clone());
    report
        .left_out
        .push(LeftOut::new(ROW, other, Reason::ItemLeftOut));
    let judged = answer(&case, &report);
    let Outcome::Found { rows, open, .. } = judged.outcome else {
        panic!("{judged:?}")
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(open.len(), 1);
    assert!(open[0].path.ends_with(other), "{open:?}");
}
