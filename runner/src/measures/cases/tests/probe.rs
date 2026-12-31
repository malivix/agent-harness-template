//! A comparison of exact fractions.
use super::{Beside, Case, Catalog, Outcome, RUST, TS};
use crate::engine::answer::{Amount, BaseValue, Value};
use crate::measures::{Crossing, Judged};

const ROW: &str = "new-variant-probe";
const WIDE: &str = "fn side(p: Part) -> i32 { match p { Part::Left=>1,Part::Right=>2,_=>3 } }\n";
const COMPLETE: &str = "fn side(p: Part) -> i32 { match p { Part::Left=>1,Part::Right=>2,Part::Middle|Part::Top|Part::Bottom=>3 } }\n";

fn run(path: &str, old: &str, new: &str) -> Judged {
    let side = |code: &str| [(path.to_owned(), code.to_owned())].into_iter().collect();
    let case = Case {
        base: Some(side(old)),
        files: side(new),
        ..Case::default()
    };
    let catalog = Catalog::load().unwrap();
    case.judge(
        catalog.find(ROW).unwrap(),
        &super::super::UNIT,
        Beside::NOTHING,
    )
    .unwrap()
}

fn compare(answer: Judged, old: (u64, u64), new: (u64, u64), mark: Crossing) {
    let Outcome::Found { rows, open, .. } = answer.outcome else {
        panic!("{:?}", answer.outcome)
    };
    assert_eq!(open, vec![]);
    assert_eq!(rows.len(), 1);
    let at = &rows[0].0;
    assert_eq!(at.place.name.as_deref(), Some("Part"));
    assert_eq!(at.place.lines.unwrap().first, 1);
    let share = |(part, whole)| Value::exact(Amount::Share { part, whole });
    assert_eq!(at.sides.head, share(new));
    assert_eq!(at.sides.bases, [BaseValue::same(share(old))]);
    assert_eq!(answer.crossings, [mark]);
}

#[test]
fn replacing_a_complete_match_with_a_catch_all_reduces_the_share() {
    let old = format!("{RUST}{COMPLETE}");
    let new = format!("{RUST}{WIDE}");
    compare(run("a.rs", &old, &new), (1, 1), (0, 1), Crossing::Beyond);
    compare(run("a.rs", &new, &old), (0, 1), (1, 1), Crossing::Within);
}

#[test]
fn count_sites_and_exclude_constructors() {
    let second = COMPLETE.replace("side", "other");
    let later = WIDE.replace("side", "other");
    let old = format!("{RUST}{COMPLETE}{second}");
    let new = format!("{RUST}{COMPLETE}{later}fn new() -> Part {{Part::Left}}");
    compare(run("a.rs", &old, &new), (2, 2), (1, 2), Crossing::Beyond);
}

#[test]
fn the_never_check_requires_a_new_answer() {
    let before = format!(
        "{TS}function run(p:Part) {{ switch(p) {{ case 'left': case 'right': return 0; case 'middle': return 1; }} }}"
    );
    let after = before.replace(
        "return 1;",
        "return 1; default: const check: never = p; return check;",
    );
    compare(
        run("type.ts", &before, &after),
        (1, 1),
        (1, 1),
        Crossing::Within,
    );
    let message = before.replace("return 1;", "return 1; default: throw new Error('never');");
    compare(
        run("type.ts", &before, &message),
        (1, 1),
        (0, 1),
        Crossing::Beyond,
    );
}

#[test]
fn a_single_variant_does_not_make_a_decision() {
    let text = format!("{RUST}fn new() -> Part {{ Part::Right }}");
    let answer = run("a.rs", RUST, &text);
    assert!(matches!(answer.outcome, Outcome::NotHere), "{answer:?}");
}
