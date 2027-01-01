//! Only direct, single-use arguments give edges.
use crate::engine::answer::{Newness, Outcome};
use crate::measures::Crossing;
use crate::measures::shape::tests::judged;

const ROW: &str = "tramp-data";
const FILE: &str = "src/units.py";
const PREFIX: &str = "def a(x): return b(x)\ndef b(y): return c(y)\n";
const END: &str = "def c(z): return d(z)\ndef d(t): return t+1\n";

#[test]
fn three_edges_reach_the_limit_and_two_do_not() {
    let head = format!("{PREFIX}{END}");
    let base = format!("{PREFIX}def c(z): return z+1\n");
    let got = judged(ROW, &[(FILE, &head)], Some(&[(FILE, &base)]));
    let Outcome::Found { rows, .. } = got.outcome else {
        panic!("{got:?}")
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0.place.name.as_deref(), Some("a"));
    assert_eq!(rows[0].0.place.lines.unwrap().first, 1);
    assert!(rows[0].0.text.contains("3 calls"));
    assert_eq!(rows[0].1, Newness::New);
    assert_eq!(got.crossings, [Crossing::Beyond]);
    assert!(matches!(
        judged(ROW, &[(FILE, &base)], Some(&[])).outcome,
        Outcome::Clear { .. }
    ));
}

#[test]
fn count_only_the_longest_chain_from_a_changed_root() {
    let code = format!("def first(v): return a(v)\n{PREFIX}{END}");
    let got = judged(ROW, &[(FILE, &code)], Some(&[]));
    let Outcome::Found { rows, .. } = got.outcome else {
        panic!("{got:?}")
    };
    assert_eq!(rows.len(), 1);
    assert!(rows[0].0.text.contains("4 calls"));
}

#[test]
fn local_work_repeats_and_cycles_break_the_chain() {
    for body in [
        "z+1",
        "d(z+1)",
        "d(z)+z",
        "d(z)+d(z)",
        "a(z)",
        "b(z)",
        "c(z)",
    ] {
        let text = format!("{PREFIX}def c(z): return {body}\ndef d(t): return t+1\n");
        let got = judged(ROW, &[(FILE, &text)], Some(&[]));
        assert!(
            matches!(got.outcome, Outcome::Clear { .. }),
            "{body} {got:?}"
        );
    }
}

#[test]
fn the_argument_position_selects_the_next_parameter() {
    let code = "def a(x): return b(1,x)\ndef b(p,q): return c(q,p+1)\ndef c(u,v): return d(u)+v\ndef d(t): return t+1\n";
    assert_eq!(
        judged(ROW, &[(FILE, code)], Some(&[])).crossings,
        [Crossing::Beyond]
    );
    let other = code.replace("1,x", "x,1");
    assert!(matches!(
        judged(ROW, &[(FILE, &other)], Some(&[])).outcome,
        Outcome::Clear { .. }
    ));
}

#[test]
fn moves_preserve_old_chains_but_new_destinations_do_not() {
    let code = format!("{PREFIX}{END}");
    let moved = judged(ROW, &[(FILE, &code)], Some(&[("src/old.py", &code)]));
    assert_eq!(moved.crossings, [Crossing::Within], "{moved:?}");
    let base = format!("{code}def other(t): return t+2\n");
    let new = base.replace("return d(z)", "return other(z)");
    assert_eq!(
        judged(ROW, &[(FILE, &new)], Some(&[(FILE, &base)])).crossings,
        [Crossing::Beyond]
    );
}

#[test]
fn an_unknown_target_cannot_prove_a_new_chain() {
    let code = format!("{PREFIX}def c(z): return z.send(z)\n");
    let missing = format!("{PREFIX}def c(z): return service.send(z)\n");
    assert!(matches!(
        judged(ROW, &[(FILE, &missing)], Some(&[])).outcome,
        Outcome::Unknown { .. }
    ));
    assert!(matches!(
        judged(ROW, &[(FILE, &code)], Some(&[])).outcome,
        Outcome::Clear { .. }
    ));
    assert!(matches!(
        judged(ROW, &[(FILE, &missing)], None).outcome,
        Outcome::Unknown { .. }
    ));
}

#[test]
fn arguments_after_expansion_do_not_have_a_fixed_position() {
    for (path, text) in [
        (
            FILE,
            "def a(x): return b(*[], x)\ndef b(p,q=0): return c(q)+p\ndef c(v): return d(v)\ndef d(t): return t+1\n",
        ),
        (
            "src/units.ts",
            "function a(x:number){return b(...[],x);}\nfunction b(p:number,q=0){return c(q)+p;}\nfunction c(v:number){return d(v);}\nfunction d(t:number){return t+1;}\n",
        ),
    ] {
        let got = judged(ROW, &[(path, text)], Some(&[]));
        assert!(matches!(got.outcome, Outcome::Unknown { .. }), "{got:?}");
    }
}

#[test]
fn a_declaration_without_a_body_does_not_hide_a_clear_answer() {
    let code = "trait T { fn f(x:i32); }\nfn a(v:i32)->i32 {v+1}\n";
    let got = judged(ROW, &[("src/a.rs", code)], Some(&[]));
    assert!(matches!(got.outcome, Outcome::Clear { .. }), "{got:?}");
}

#[test]
fn rust_self_is_a_parameter_when_passed_to_a_free_function() {
    let text = "struct S;\nimpl S {fn run(self){ b(self) }}\nfn b(x:S){ c(x) }\nfn c(x:S){ d(x) }\nfn d(_v:S){}\n";
    let got = judged(ROW, &[("src/a.rs", text)], Some(&[]));
    assert_eq!(got.crossings, [Crossing::Beyond], "{got:?}");
}

#[test]
fn dereferencing_an_argument_preserves_the_next_position() {
    for (path, text) in [
        (
            "src/a.rs",
            "fn a(p:&i32,x:i32)->i32 { b(*p,x) }\nfn b(p:i32,q:i32)->i32 {c(q)+p}\nfn c(v:i32)->i32 {d(v)}\nfn d(t:i32)->i32 {t+1}\n",
        ),
        (
            "src/a.go",
            "package a\nfunc a(p *int,x int)int{return b(*p,x)}\nfunc b(p,q int)int{return c(q)+p}\nfunc c(v int)int{return d(v)}\nfunc d(t int)int{return t+1}\n",
        ),
    ] {
        let got = judged(ROW, &[(path, text)], Some(&[]));
        assert_eq!(got.crossings, [Crossing::Beyond], "{got:?}");
    }
}

#[test]
fn a_python_ellipsis_is_one_argument() {
    let text = "def a(x): return b(...,x)\ndef b(p,q): return c(q)\ndef c(v): return d(v)\ndef d(t): return t+1\n";
    let got = judged(ROW, &[(FILE, text)], Some(&[]));
    assert_eq!(got.crossings, [Crossing::Beyond], "{got:?}");
}
