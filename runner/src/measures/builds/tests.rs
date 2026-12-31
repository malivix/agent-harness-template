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

fn script_sample() -> (Case, Evidence) {
    let (mut case, mut data) = sample();
    let policy = |suffix: &str| {
        LIMIT
            .replace(ROW, "script-size")
            .replace(ITEM, &format!("src/app.ts#{suffix}"))
            .replace("100", "8")
    };
    case.base = Some([(RULE.into(), policy("raw") + &policy("gzip"))].into());
    case.files
        .insert(RULE.into(), policy("raw").replace('8', "500"));
    let names = ["src/app.ts#raw", "src/app.ts#gzip"];
    data.done
        .insert("script-size".into(), names.map(String::from).to_vec());
    for name in names {
        let mut fact = data.facts[0].clone();
        fact.row = "script-size".into();
        fact.item = name.into();
        fact.name = Some(name.into());
        data.facts.push(fact);
    }
    (case, data)
}

fn scripts(case: &Case, data: &Evidence) -> Judged {
    let catalog = Catalog::load().unwrap();
    case.judge(
        catalog.find("script-size").unwrap(),
        &super::UNIT,
        Beside {
            evidence: Some(data),
            ..Beside::NOTHING
        },
    )
    .unwrap()
}

#[test]
fn raw_and_compressed_growth_have_independent_boundary_marks() {
    let (case, mut data) = script_sample();
    for index in [1, 2] {
        data.facts[index].value = 102.;
        let judged = scripts(&case, &data);
        let Outcome::Found { rows, open, .. } = &judged.outcome else {
            panic!("{judged:?}")
        };
        assert_eq!(rows.len(), 2);
        assert!(open.is_empty(), "{open:?}");
        for ((value, _), mark) in rows.iter().zip(&judged.crossings) {
            let exceeds = value.place.name.as_deref() == data.facts[index].name.as_deref();
            assert_eq!(
                *mark,
                if exceeds {
                    Crossing::ByUnit
                } else {
                    Crossing::NoMark
                }
            );
            assert_eq!(
                value.sides.head,
                Value::count(if exceeds { 102 } else { 101 })
            );
        }
        data.facts[index].value = 101.;
    }
}

#[test]
fn script_growth_requires_a_dimension_and_a_previous_policy() {
    let (mut case, data) = script_sample();
    for rule in ["", LIMIT, "app.ts", "src/app.ts#brotli", "../app.ts#raw"] {
        case.base = Some(
            [(
                RULE.into(),
                LIMIT.replace(ROW, "script-size").replace(ITEM, rule),
            )]
            .into(),
        );
        let judged = scripts(&case, &data);
        assert!(
            matches!(judged.outcome, Outcome::Unknown { .. }),
            "{judged:?}"
        );
    }
}

#[test]
fn conflicting_help_allowances_do_not_hide_the_app() {
    use crate::config::declared::{Declared, DeclaredLimit};
    let limit = |place: &str, value| DeclaredLimit {
        place: place.into(),
        unit: "bytes".into(),
        row: "script-size".into(),
        value,
    };
    let base = |help| Declared {
        limits: vec![limit("app.ts#raw", 0.), limit("help.ts#raw", help)],
        ..Declared::default()
    };
    let bases = [base(1.), base(2.)];
    let stable = super::budgets(&bases, super::SCRIPT).unwrap();
    assert_eq!(stable["app.ts#raw"], Ok(0));
    assert_eq!(stable["help.ts#raw"], Err(Reason::UnclearLink));
}

#[test]
fn an_invalid_allowance_names_the_page_even_without_a_report() {
    let (mut case, mut data) = script_sample();
    case.base = Some(
        [(
            RULE.into(),
            LIMIT
                .replace(ROW, "script-size")
                .replace(ITEM, "app.ts#raw")
                .replace("bytes", "kB"),
        )]
        .into(),
    );
    data.left_out.push(LeftOut::new(
        "script-size",
        LeftOut::WHOLE_ROW,
        Reason::NotReported,
    ));
    let judged = scripts(&case, &data);
    let Outcome::Unknown { open, .. } = judged.outcome else {
        panic!("unexpected value")
    };
    assert!(
        open.iter()
            .any(|g| g.path.ends_with("app.ts#raw") && g.reason == Reason::UnknownForm),
        "{open:?}"
    );
}

const REPRO: &str = "reproducible-build";

fn rebuild(before: f64, now: f64) -> Judged {
    let (mut case, mut report) = sample();
    case.base
        .as_mut()
        .unwrap()
        .insert(RULE.into(), "reproducible=['linux/app.zip']\n".into());
    case.files.remove(RULE);
    report.done.remove(ROW);
    report.done.insert(REPRO.into(), vec![ITEM.into()]);
    let fact = &mut report.facts[0];
    fact.row = REPRO.into();
    fact.unit = Some("identical".into());
    fact.base = Some(before);
    fact.value = now;
    let catalog = Catalog::load().unwrap();
    let row = catalog.find(REPRO).unwrap();
    assert!(row.is_built());
    case.judge(
        row,
        &super::UNIT,
        Beside {
            evidence: Some(&report),
            ..Beside::NOTHING
        },
    )
    .unwrap()
}

#[test]
fn the_first_byte_difference_after_identical_builds_is_a_regression() {
    for (before, now, crossing) in [
        (1., 0., Crossing::Beyond),
        (1., 1., Crossing::Within),
        (0., 0., Crossing::Within),
        (0., 1., Crossing::Within),
    ] {
        let judged = rebuild(before, now);
        assert_eq!(judged.crossings, [crossing], "{judged:?}");
        let Outcome::Found { rows, open, .. } = judged.outcome else {
            panic!()
        };
        assert!(open.is_empty(), "{open:?}");
        assert_eq!(rows[0].0.place.name.as_deref(), Some(ITEM));
        assert_eq!(rows[0].0.sides.head, Value::count(u64::from(now > 0.)));
    }
}

#[test]
fn an_invalid_digest_comparison_cannot_mean_the_outputs_differ() {
    for (before, now) in [(0., 2.), (0.1, 1.), (1., -1.)] {
        assert!(matches!(
            rebuild(before, now).outcome,
            Outcome::Unknown { .. }
        ));
    }
}

#[test]
fn invalid_package_names_do_not_reach_the_report() {
    let (mut case, mut report) = sample();
    case.base
        .as_mut()
        .unwrap()
        .insert(RULE.into(), "reproducible=['/outside/app.zip']\n".into());
    report.done.clear();
    report.facts.clear();
    let catalog = Catalog::load().unwrap();
    let row = catalog.find(REPRO).unwrap();
    let judged = case
        .judge(
            row,
            &super::UNIT,
            Beside {
                evidence: Some(&report),
                ..Beside::NOTHING
            },
        )
        .unwrap();
    let Outcome::Unknown { open, .. } = judged.outcome else {
        panic!()
    };
    assert_eq!(open.len(), 1);
    assert!(!open[0].path.to_string_lossy().contains("outside"));
}
