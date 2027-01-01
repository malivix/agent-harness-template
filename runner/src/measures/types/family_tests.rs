//! Class depth, direct subclasses and changes to concrete methods.
use super::tests::{judged, values};
use crate::engine::answer::{BaseValue, Newness, Outcome};
use crate::measures::{Catalog, Crossing, RunWhen, run};
use std::fmt::Write as _;

const SIZE: &str = "dit-noc";
const STUB: &str = "refused-inheritance";

#[test]
fn the_longest_branch_of_a_diamond_counts_but_grandchildren_do_not() {
    let code = "class A: pass\nclass B(A): pass\nclass C(A): pass\nclass D(B,C): pass\nclass E(D,A): pass\n";
    let rows = values(judged(SIZE, &[("a.py", code)], &[]));
    assert_eq!(rows.len(), 10);
    for (name, n) in [
        ("A DIT", 0.),
        ("A NOC", 3.),
        ("B NOC", 1.),
        ("C NOC", 1.),
        ("D DIT", 2.),
        ("E DIT", 3.),
        ("E NOC", 0.),
    ] {
        let (f, _) = rows
            .iter()
            .find(|(f, _)| f.place.name.as_deref() == Some(name))
            .unwrap();
        assert_eq!(f.sides.head.amount.as_number(), Some(n), "{name}");
    }
}
#[test]
fn both_sides_resolve_aliases_and_ignore_implemented_interfaces() {
    let files = [
        ("base.ts", "export class Parent {}\n"),
        (
            "child.ts",
            "import { Parent as A } from './base';\ninterface Job {}\nclass C extends A implements Job {}\nclass D implements Job {}\n",
        ),
    ];
    let mut before = files;
    before[1].1 = "import { Parent as A } from './base';\ninterface Job {}\nclass C implements Job {}\nclass D implements Job {}\n";
    let rows = values(judged(SIZE, &files, &before));
    assert_eq!(rows.len(), 6);
    for (name, n) in [("C DIT", 1.), ("Parent NOC", 1.), ("D DIT", 0.)] {
        let (f, _) = rows
            .iter()
            .find(|(f, _)| f.place.name.as_deref() == Some(name))
            .unwrap();
        assert_eq!(f.sides.head.amount.as_number(), Some(n));
        assert!(
            matches!(f.sides.bases.as_slice(),[BaseValue::Known{value,..}] if value.amount.as_number()==Some(0.))
        );
    }
}
#[test]
fn cycles_and_missing_parents_leave_depth_open_but_keep_the_other_roots() {
    let s = "from .missing import Lost\nclass A(B): pass\nclass B(A): pass\nclass C(B): pass\nclass D(Lost): pass\nclass E: pass\n";
    let j = judged(SIZE, &[("pkg/a.py", s)], &[]);
    assert!(
        matches!(j.outcome, Outcome::Found{ref open,..} if !open.is_empty()),
        "{j:?}"
    );
    let rows = values(j);
    for (f, _) in &rows {
        let name = f.place.name.as_deref().unwrap();
        assert!(!name.ends_with(" DIT") || name == "E DIT", "{name}");
    }
    assert!(
        rows.iter()
            .any(|(f, _)| f.place.name.as_deref() == Some("E DIT"))
    );
}
#[test]
fn depth_and_child_count_have_separate_populations() {
    for count in [29, 30] {
        let mut old = "class A: pass\nclass B: pass\n".to_string();
        for i in 2..count {
            writeln!(old, "class D{i}(A): pass").unwrap();
        }
        let new = old.replace("class B:", "class B(A):");
        let rows = values(judged(SIZE, &[("a.py", &new)], &[("a.py", &old)]));
        for (name, beyond) in [("A NOC", count == 30), ("B DIT", false)] {
            let (_, mark) = rows
                .iter()
                .find(|(f, _)| f.place.name.as_deref() == Some(name))
                .unwrap();
            assert_eq!(*mark == Crossing::Beyond, beyond);
        }
    }
}

fn check(parent: &str, old: &str, now: &str, want: Option<Newness>) {
    let sample = |body: &str| {
        format!("class A:\n    def save(self): {parent}\nclass C(A):\n    def save(self): {body}\n")
    };
    let j = judged(STUB, &[("a.py", &sample(now))], &[("a.py", &sample(old))]);
    match (&j.outcome, want) {
        (Outcome::Found { rows, .. }, Some(expected)) => {
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].1, expected);
            assert_eq!(j.crossings[0] == Crossing::Beyond, expected == Newness::New);
        }
        (Outcome::Clear { .. } | Outcome::NoneNew { .. }, None) => {}
        _ => panic!("{j:?}"),
    }
}
#[test]
fn only_new_rejections_of_concrete_methods_are_marked() {
    let delegate = "return super().save()";
    for body in [
        "pass",
        "raise NotImplementedError",
        "raise RuntimeError('unsupported')",
    ] {
        check("return 3", delegate, body, Some(Newness::New));
        check("return 3", body, body, Some(Newness::Old));
        check("raise NotImplementedError", delegate, body, None);
        check("pass", delegate, body, None);
        check("return 3", body, delegate, None);
    }
}
#[test]
fn a_conditional_throw_and_a_call_before_a_throw_are_real_code() {
    for now in ["validate(); raise ValueError", "return 0", "raise_error()"] {
        check("return 3", "pass", now, None);
    }
    let old =
        "class A { save() { return 1; } }\nclass B extends A { save() { return super.save(); } }\n";
    let new = old.replace(
        "return super.save();",
        "if (invalid()) throw new Error(); return 2;",
    );
    let j = judged(STUB, &[("a.ts", &new)], &[("a.ts", old)]);
    assert!(
        matches!(j.outcome, Outcome::Clear { .. } | Outcome::NoneNew { .. }),
        "{j:?}"
    );
}
#[test]
fn a_concrete_grandparent_is_found_and_an_abstract_parent_is_not_a_contract() {
    let head =
        "class A { save() { return 1; } }\nclass B extends A {}\nclass C extends B { save() {} }\n";
    let before = head.replace("save() {}", "save() { return 0; }");
    let rows = values(judged(STUB, &[("a.ts", head)], &[("a.ts", &before)]));
    assert_eq!(rows[0].1, Crossing::Beyond);
    let s = "abstract class A { abstract save(): void; }\nclass C extends A { save() { throw new Error(); } }\n";
    let j = judged(STUB, &[("a.ts", s)], &[]);
    assert!(
        matches!(j.outcome, Outcome::Clear { .. } | Outcome::NoneNew { .. }),
        "{j:?}"
    );
}
#[test]
fn an_invalid_cycle_and_conflicting_parents_keep_the_override_open() {
    for code in [
        "class A(C):\n    def save(self): return 3\nclass C(A):\n    def save(self): pass\n",
        "class A:\n    def save(self): return 3\nclass B:\n    def save(self): pass\nclass C(A,B):\n    def save(self): pass\n",
        "class C(Unknown):\n    def save(self): pass\n",
    ] {
        let j = judged(STUB, &[("a.py", code)], &[]);
        assert!(matches!(j.outcome, Outcome::Unknown { .. }), "{j:?}");
    }
}

#[test]
fn inheritance_checks_do_not_change_default_work() {
    let c = Catalog::load().unwrap();
    for id in [SIZE, STUB] {
        let row = c.find(id).unwrap();
        assert!(!run::is_due(row, RunWhen::Verify));
        assert!(run::is_due(row, RunWhen::Schedule));
    }
}

#[test]
fn only_shared_instance_names_can_refuse_an_inherited_method() {
    for (definition, shared) in [
        ("def __save(self)", false),
        ("@staticmethod\n    def save()", false),
        ("@staticmethod\n    def save(value)", false),
        ("def _save(self)", true),
        ("def __len__(self)", true),
    ] {
        let head =
            format!("class A:\n    {definition}: return 1\nclass C(A):\n    {definition}: pass\n");
        let old = head.replace(": pass", ": return 2");
        let j = judged(STUB, &[("a.py", &head)], &[("a.py", &old)]);
        if shared {
            assert!(
                matches!(&j.outcome,Outcome::Found{rows,..} if rows.len()==1 && rows[0].1==Newness::New),
                "{definition}: {j:?}"
            );
        } else {
            assert!(
                matches!(&j.outcome, Outcome::Clear { .. } | Outcome::NoneNew { .. }),
                "{definition}: {j:?}"
            );
        }
    }
}
