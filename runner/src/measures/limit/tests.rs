//! Each kind of limit, just beyond it and just inside.

use super::super::Crossing;
use super::Limit;
use crate::engine::answer::{Amount, BaseValue, Bound, Sides, Value};

fn limit(text: &str) -> Limit {
    let limit: Limit = toml::from_str(text).unwrap();
    assert_eq!(limit.fault(), None, "{text}");
    limit
}

fn number(value: f64) -> Value {
    Value::exact(Amount::Number(value))
}

fn known(value: f64) -> BaseValue {
    BaseValue::same(number(value))
}

fn sides(head: f64, bases: Vec<BaseValue>) -> Sides {
    Sides {
        head: number(head),
        bases,
    }
}

fn cross(text: &str, head: f64, bases: Vec<BaseValue>) -> Crossing {
    limit(text).crossing(&sides(head, bases), &[])
}

#[test]
fn a_fixed_value_has_four_edges() {
    let at = |text: &str, head| cross(text, head, Vec::new());
    for (edge, inside, beyond) in [
        ("over = 5", 5.0, 5.1),
        ("from = 5", 4.9, 5.0),
        ("under = 5", 5.0, 4.9),
        ("up_to = 5", 5.1, 5.0),
    ] {
        let text = format!("kind = \"fixed\"\n{edge}");
        assert_eq!(at(&text, inside), Crossing::Within, "{edge}");
        assert_eq!(at(&text, beyond), Crossing::Beyond, "{edge}");
    }
    let both = "kind = \"fixed\"\nover = 2\nunder = 1";
    assert_eq!(at(both, 1.5), Crossing::Within);
    assert_eq!(at(both, 0.5), Crossing::Beyond);
    assert_eq!(at("kind = \"fixed\"", 1.0), Crossing::ByUnit);
}

#[test]
fn a_bound_on_the_wrong_side_leaves_it_open() {
    let at = |bound, head| {
        let head = Value {
            amount: Amount::Count(head),
            bound,
        };
        limit("kind = \"fixed\"\nover = 5").crossing(&Sides::head(head), &[])
    };
    assert_eq!(at(Bound::AtLeast, 6), Crossing::Beyond);
    assert_eq!(at(Bound::AtLeast, 5), Crossing::NotComparable);
    assert_eq!(at(Bound::AtMost, 5), Crossing::Within);
    assert_eq!(at(Bound::AtMost, 6), Crossing::NotComparable);
    assert_eq!(at(Bound::Estimate, 6), Crossing::NotComparable);
}

#[test]
fn worse_needs_the_base() {
    let text = "kind = \"worse\"\nbad = \"above\"\nover = 10";
    assert_eq!(cross(text, 12.0, vec![known(11.0)]), Crossing::Beyond);
    assert_eq!(cross(text, 12.0, vec![known(12.0)]), Crossing::Within);
    assert_eq!(cross(text, 10.0, vec![known(1.0)]), Crossing::Within);
    let unknown = vec![BaseValue::Unknown(crate::engine::answer::Reason::TooLarge)];
    assert_eq!(cross(text, 12.0, unknown), Crossing::NotComparable);
    // A new item has only the fixed value.
    assert_eq!(cross(text, 12.0, vec![BaseValue::Absent]), Crossing::Beyond);
    let plain = "kind = \"worse\"\nbad = \"below\"";
    assert_eq!(cross(plain, 1.0, vec![known(2.0)]), Crossing::Beyond);
    assert_eq!(cross(plain, 1.0, vec![BaseValue::Absent]), Crossing::Within);
    let step = "kind = \"worse\"\nbad = \"above\"\nstep = 0.25";
    assert_eq!(cross(step, 1.25, vec![known(1.0)]), Crossing::Within);
    assert_eq!(cross(step, 1.5, vec![known(1.0)]), Crossing::Beyond);
}

#[test]
fn a_step_that_the_bounds_leave_open_is_not_within() {
    let of = |text: &str, head, now, before| {
        let value = |amount, bound| Value {
            amount: Amount::Count(amount),
            bound,
        };
        let sides = Sides {
            head: value(head, now),
            bases: vec![BaseValue::same(value(9, before))],
        };
        limit(text).crossing(&sides, &[])
    };
    let above = "kind = \"worse\"\nbad = \"above\"\nstep = 5";
    let below = "kind = \"worse\"\nbad = \"below\"\nstep = 5";
    for (text, head, now, before, expected) in [
        // The truth can be 20.
        (
            above,
            10,
            Bound::AtLeast,
            Bound::Exact,
            Crossing::NotComparable,
        ),
        (
            above,
            10,
            Bound::Exact,
            Bound::AtMost,
            Crossing::NotComparable,
        ),
        (above, 15, Bound::AtLeast, Bound::AtMost, Crossing::Beyond),
        (above, 10, Bound::Exact, Bound::Exact, Crossing::Within),
        (
            below,
            8,
            Bound::AtMost,
            Bound::Exact,
            Crossing::NotComparable,
        ),
        (
            below,
            8,
            Bound::Exact,
            Bound::AtLeast,
            Crossing::NotComparable,
        ),
    ] {
        let crossing = of(text, head, now, before);
        assert_eq!(crossing, expected, "{text}: {head} {now:?} {before:?}");
    }
}

#[test]
fn new_means_beyond_now_and_not_before() {
    let text = "kind = \"new\"\nover = 64";
    assert_eq!(cross(text, 65.0, vec![known(64.0)]), Crossing::Beyond);
    assert_eq!(cross(text, 65.0, vec![BaseValue::Absent]), Crossing::Beyond);
    assert_eq!(cross(text, 99.0, vec![known(65.0)]), Crossing::Within);
    assert_eq!(cross(text, 64.0, vec![BaseValue::Absent]), Crossing::Within);
    assert_eq!(cross(text, 65.0, Vec::new()), Crossing::NotComparable);
}

#[test]
fn a_percentile_needs_enough_values_and_growth() {
    let text = "kind = \"percentile\"\nbad = \"above\"\nat = 95\nleast = 200\ngrown = true";
    let many: Vec<f64> = (1..=200).map(f64::from).collect();
    let at = |head, base, all: &[f64]| limit(text).crossing(&sides(head, vec![known(base)]), all);
    // The 95th percentile of 1 to 200 is 190.
    assert_eq!(at(191.0, 1.0, &many), Crossing::Beyond);
    assert_eq!(at(190.0, 1.0, &many), Crossing::Within);
    assert_eq!(at(191.0, 191.0, &many), Crossing::Within);
    assert_eq!(at(191.0, 1.0, &many[..199]), Crossing::TooFew);
    let low = "kind = \"percentile\"\nbad = \"below\"\nat = 5\nleast = 200";
    let below = |head| limit(low).crossing(&sides(head, Vec::new()), &many);
    assert_eq!(below(9.0), Crossing::Beyond);
    assert_eq!(below(10.0), Crossing::Within);
}

#[test]
fn a_percentile_can_leave_out_small_growth_but_no_new_item() {
    let text =
        "kind = \"percentile\"\nbad = \"above\"\nat = 95\nleast = 200\ngrown = true\nstep = 2";
    let many: Vec<f64> = (1..=200).map(f64::from).collect();
    let at = |head, bases| limit(text).crossing(&sides(head, bases), &many);
    assert_eq!(at(195.0, vec![known(193.0)]), Crossing::Within);
    assert_eq!(at(195.0, vec![known(192.0)]), Crossing::Beyond);
    assert_eq!(at(195.0, vec![BaseValue::Absent]), Crossing::Beyond);
    // One merge base is enough to say that it did not grow much.
    assert_eq!(
        at(195.0, vec![known(100.0), known(194.0)]),
        Crossing::Within
    );
    let open = Value {
        amount: Amount::Number(195.0),
        bound: Bound::AtLeast,
    };
    let open = Sides {
        head: open,
        bases: vec![known(194.0)],
    };
    assert_eq!(
        limit(text).crossing(&open, &many),
        Crossing::NotComparable,
        "the truth can be 300"
    );
    assert_eq!(
        limit(text).to_string(),
        "among the worst 5 % of at least 200 values, and grown by more than 2"
    );
}

#[test]
fn some_kinds_never_mark() {
    assert_eq!(
        cross("kind = \"trend\"\nvalues = 20", 9.0, vec![known(1.0)]),
        Crossing::NoMark
    );
    assert_eq!(cross("kind = \"each\"", 9.0, Vec::new()), Crossing::NoMark);
    assert_eq!(
        cross("kind = \"declared\"", 9.0, Vec::new()),
        Crossing::ByUnit
    );
}

#[test]
fn a_limit_that_says_too_little_or_too_much_is_a_fault() {
    for text in [
        "kind = \"worse\"",
        "kind = \"percentile\"\nbad = \"above\"\nat = 95",
        "kind = \"percentile\"\nbad = \"above\"\nat = 100\nleast = 30",
        "kind = \"trend\"",
        "kind = \"each\"\nover = 1",
        "kind = \"fixed\"\nat = 5",
        "kind = \"fixed\"\nover = nan",
        "kind = \"fixed\"\nover = 5\nstep = 1",
        // Without `grown` nothing would look at the step.
        "kind = \"percentile\"\nbad = \"above\"\nat = 95\nleast = 200\nstep = 2",
    ] {
        let limit: Limit = toml::from_str(text).unwrap();
        assert!(limit.fault().is_some(), "{text}");
    }
    let unknown = toml::from_str::<Limit>("kind = \"fixed\"\nabove = 1").unwrap_err();
    assert!(unknown.to_string().contains("above"));
}
