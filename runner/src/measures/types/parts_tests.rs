//! Large independent groups in a file or a type.
use super::tests::{judged, values};
use crate::engine::answer::{BaseValue, Outcome, Reason};
use crate::measures::{Catalog, Crossing, RunWhen, run};

const ROW: &str = "lcom4-parts";

fn function(signature: &str, lines: usize, result: &str) -> String {
    let indent = if signature.starts_with(' ') {
        "        "
    } else {
        "    "
    };
    let body = format!("{indent}x = 0\n").repeat(lines - 2);
    format!("{signature}:\n{body}{indent}return {result}\n")
}
fn check(source: &str, base: &str, name: &str, now: f64, old: f64) -> Crossing {
    let rows = values(judged(ROW, &[("a.py", source)], &[("a.py", base)]));
    let (row, cross) = rows
        .iter()
        .find(|(row, _)| row.place.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("{rows:?}"));
    assert_eq!(row.sides.head.amount.as_number(), Some(now));
    assert!(
        matches!(row.sides.bases.as_slice(), [BaseValue::Known{value,..}] if value.amount.as_number()==Some(old)),
        "{row:?}"
    );
    *cross
}

#[test]
fn the_thirtieth_line_can_make_a_second_part_but_a_call_joins_it() {
    let a = function("def a()", 30, "x");
    let file = |lines, expr| a.clone() + &function("def b()", lines, expr);
    assert_eq!(
        check(&file(30, "x"), &file(29, "x"), "file", 2., 1.),
        Crossing::Beyond
    );
    assert_ne!(
        check(&file(30, "a()"), &file(30, "x"), "file", 1., 2.),
        Crossing::Beyond
    );
    assert_ne!(
        check(&file(31, "x"), &file(30, "x"), "file", 2., 2.),
        Crossing::Beyond
    );
}
#[test]
fn taking_a_reference_connects_even_without_a_call() {
    let a = function("def a()", 30, "x");
    let file = |expr| a.clone() + &function("def b()", 30, expr);
    check(&file("a"), &file("x"), "file", 1., 2.);
}
#[test]
fn each_group_gets_the_lines_of_all_its_members() {
    let file = |n| {
        function("def a()", 15, "x")
            + &function("def b()", n, "a()")
            + &function("def other()", 30, "x")
    };
    check(&file(15), &file(14), "file", 2., 1.);
}

#[test]
fn initialization_cannot_glue_unrelated_methods_together() {
    let class = |expr| {
        String::from(
            "class C:\n    x=0\n    y=0\n    def __init__(self):\n        self.x=1\n        self.y=2\n",
        ) + &function("    def a(self)", 30, "self.x")
            + &function("    def b(self)", 30, expr)
    };
    check(&class("self.y"), &class("self.x"), "C", 2., 1.);
    check(&class("self.a()"), &class("self.y"), "C", 1., 2.);
}

#[test]
fn an_unknown_receiver_cannot_settle_a_split() {
    let source = function("def a()", 30, "x") + &function("def b(obj)", 30, "obj.a()");
    let result = judged(ROW, &[("a.py", &source)], &[]);
    assert!(
        matches!(result.outcome, Outcome::Unknown{ref why,..} if why.contains(&Reason::UnclearLink)),
        "{result:?}"
    );
}

#[test]
fn counting_groups_stays_explicit() {
    let catalog = Catalog::load().unwrap();
    let row = catalog.find(ROW).unwrap();
    assert!(!run::is_due(row, RunWhen::Verify));
    assert!(run::is_due(row, RunWhen::Schedule));
}
