//! The components of Card and Glass complexity.
use crate::engine::answer::{Amount, BaseValue, Bound, Outcome};
use crate::measures::Crossing;
use crate::measures::shape::tests::judged;
use std::fmt::Write;

const ROW: &str = "card-glass";

fn score(path: &str, text: &str) -> (f64, String) {
    let report = judged(ROW, &[(path, text)], Some(&[]));
    let Outcome::Found { rows, open, .. } = report.outcome else {
        panic!("{report:?}")
    };
    assert!(open.is_empty(), "{open:?}");
    let hit = &rows
        .iter()
        .find(|(f, _)| f.place.name.as_deref() == Some("run"))
        .unwrap()
        .0;
    assert_eq!(hit.sides.head.bound, Bound::Exact);
    let Amount::Number(n) = hit.sides.head.amount else {
        panic!("{hit:?}")
    };
    (n, hit.text.clone())
}

#[test]
fn the_two_components_are_visible_beside_the_sum() {
    let (n, text) = score(
        "core.rs",
        "fn one(){} fn two(){} fn run(x:i32, y:i32)->i32 { one();two();x+y }",
    );
    assert_eq!(n.to_bits(), 5f64.to_bits());
    assert!(
        text.contains("Structure 4") && text.contains("data 1") && text.contains("total 5"),
        "{text}"
    );
}

#[test]
fn repeated_calls_and_self_calls_do_not_raise_fan_out() {
    let (n, _) = score(
        "core.go",
        "package core\nfunc one(){}\nfunc run(x int) {one();one();run(x)}",
    );
    assert_eq!(n.to_bits(), 1.5f64.to_bits());
}

#[test]
fn a_python_method_has_one_result_and_no_input_for_self() {
    let (n, _) = score(
        "core.py",
        "class Square:\n    def run(self,x):\n        if x: return x*x\n        return 0\n",
    );
    assert_eq!(n.to_bits(), 2f64.to_bits());
}

#[test]
fn an_empty_return_is_not_an_output() {
    for (path, code) in [
        ("core.ts", "function run(x:number):void { if (x) return; }"),
        ("core.py", "def run(x):\n    if x: return\n"),
        ("core.rs", "fn run(x:bool)->() { if x { return; } }"),
    ] {
        assert_eq!(score(path, code).0.to_bits(), 1f64.to_bits(), "{path}");
    }
}

#[test]
fn a_fraction_does_not_round_to_a_count() {
    let (n, _) = score(
        "core.ts",
        "function one(){} function two(){} function run(x:number){ one();two(); }",
    );
    assert!((n - (4.0 + 1.0 / 3.0)).abs() < 1e-12);
}

#[test]
fn equal_fan_out_keeps_the_old_value() {
    let old = "fn one(){}\nfn run(){one();}";
    let new = "fn one(){}\nfn run(){one();one();}";
    let report = judged(ROW, &[("core.rs", new)], Some(&[("core.rs", old)]));
    let Outcome::Found { rows, .. } = report.outcome else {
        panic!("{report:?}")
    };
    assert_eq!(rows.len(), 1);
    let sides = &rows[0].0.sides;
    let [BaseValue::Known { value, .. }] = sides.bases.as_slice() else {
        panic!("{sides:?}")
    };
    assert_eq!(sides.head, *value);
    assert_eq!(value.amount, Amount::Number(1.0));
}

#[test]
fn a_doubtful_receiver_prevents_an_exact_value() {
    let old = "class Job:\n    def send(self): pass\n";
    let new = format!("{old}def run(job): job.send()\n");
    let report = judged(ROW, &[("job.py", &new)], Some(&[("job.py", old)]));
    assert!(
        matches!(report.outcome, Outcome::Unknown { ref why, .. } if why.contains(&crate::engine::answer::Reason::UnclearLink)),
        "{report:?}"
    );
}

#[test]
fn the_rank_needs_two_hundred_functions_and_growth() {
    for (total, prior, expected) in [
        (199, "", Crossing::TooFew),
        (200, "", Crossing::Beyond),
        (200, "unit0();", Crossing::Within),
    ] {
        let mut others = String::new();
        for i in 1..total {
            writeln!(others, "fn unit{}() {{}}", i - 1).unwrap();
        }
        let before = format!("{others}fn run(){{{prior}}}");
        let after = format!("{others}fn run(){{unit0();unit0();}}");
        let report = judged(ROW, &[("core.rs", &after)], Some(&[("core.rs", &before)]));
        assert_eq!(report.crossings, [expected], "{report:?}");
    }
}

#[test]
fn uncertain_peers_can_change_the_rank() {
    let mut before =
        String::from("class Job:\n    def send(self): pass\ndef run(): pass\ndef do_job(): pass\n");
    for i in 0..200 {
        writeln!(before, "def use_job{i}(job): job.send()").unwrap();
    }
    let after = before.replace("def run(): pass", "def run(): do_job()");
    let report = judged(ROW, &[("job.py", &after)], Some(&[("job.py", &before)]));
    assert_eq!(report.crossings, [Crossing::NotComparable], "{report:?}");
}

#[test]
fn an_existing_doubt_does_not_hide_a_reliable_rank() {
    let mut before = String::from(
        "class Job:\n    def send(self): pass\ndef use_job(job): job.send()\ndef run(): pass\n",
    );
    for i in 0..200 {
        writeln!(before, "def unit{i}(): pass").unwrap();
    }
    let after = before.replace("def run(): pass", "def run(): unit1()");
    let report = judged(ROW, &[("job.py", &after)], Some(&[("job.py", &before)]));
    let Outcome::Found { open, .. } = &report.outcome else {
        panic!("{report:?}")
    };
    assert!(open.is_empty(), "{report:?}");
    assert_eq!(report.crossings, [Crossing::Beyond], "{report:?}");
}

#[test]
fn a_new_ambiguity_elsewhere_can_break_an_unchanged_call() {
    let before = "def one(): pass\ndef run(): one()\n";
    let after = format!("{before}def one(): return 1\n");
    let report = judged(ROW, &[("job.py", &after)], Some(&[("job.py", before)]));
    let Outcome::Found { open, .. } = &report.outcome else {
        panic!("{report:?}")
    };
    assert!(
        open.iter().any(|g| g.lines.is_some_and(|l| l.first == 2)),
        "{report:?}"
    );
}
