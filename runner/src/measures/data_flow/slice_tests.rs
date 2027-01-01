//! Hand-computed output slices. Returning two values is one shared statement.
use crate::engine::answer::Outcome;
use crate::measures::Crossing;
use crate::measures::shape::tests::judged;
use std::fmt::Write;

const ROW: &str = "slice-cohesion";
const PATH: &str = "src/f.py";

fn check(path: &str, text: &str, expected: f64) -> String {
    let got = judged(ROW, &[(path, text)], Some(&[]));
    let Outcome::Found { rows, .. } = got.outcome else {
        panic!("{text} {got:?}")
    };
    let f = &rows[0].0;
    assert!(
        (f.sides.head.amount.as_number().unwrap() - expected).abs() < 1e-10,
        "{text} {f:?}"
    );
    f.text.clone()
}

#[test]
fn separate_calculations_share_only_the_return() {
    for (path, text) in [
        (
            PATH,
            "def run(x,y):\n    a=x+1\n    b=y+1\n    return a,b\n",
        ),
        (
            "src/f.rs",
            "fn run(x:i32,y:i32)->(i32,i32){let a=x+1;let b=y+1;(a,b)}",
        ),
        (
            "src/f.go",
            "package f\nfunc run(x,y int)(int,int){a:=x+1;b:=y+1;return a,b}\n",
        ),
        (
            "src/f.ts",
            "function run(x:number,y:number){let a=x+1;let b=y+1;return [a,b];}\n",
        ),
    ] {
        let text = check(path, text, 1. / 3.);
        assert!(text.contains("coverage 0.6667"), "{text}");
        assert!(text.contains("overlap 0.5"), "{text}");
    }
}

#[test]
fn a_shared_definition_counts_for_both_results() {
    let code = "def run(x,y):\n    a=x+y\n    b=a/2\n    return a,b\n";
    let text = check(PATH, code, 2. / 3.);
    assert!(text.contains("coverage 0.8333"), "{text}");
    assert!(text.contains("min 0.6667, max 1"), "{text}");
    check(PATH, "def run(x):\n    a=x*2\n    return a,a+1\n", 1.);
    check(PATH, "def run(x):\n    a=x*2\n    return x\n", 1.);
}

#[test]
fn a_guard_is_part_of_each_result_that_it_changes() {
    check(
        PATH,
        "def run(x,y):\n    a=1\n    b=2\n    if x:\n        a=y\n        b=x\n    return a,b\n",
        2. / 6.,
    );
    check(
        PATH,
        "def run(x,y):\n    a=1\n    b=2\n    if x:\n        a=y\n    return a,b\n",
        1. / 5.,
    );
    check(
        PATH,
        "def run(x,y):\n    a=x+1\n    b=y+1\n    if x: return a,b\n    return b,a\n",
        1.,
    );
}

#[test]
fn two_independent_loops_do_not_share_a_guard() {
    check(
        PATH,
        "def run(x,y):\n    a=0\n    b=0\n    while x>0:\n        a+=x\n        x-=1\n    while y>0:\n        b+=y\n        y-=1\n    return a,b\n",
        1. / 9.,
    );
}

#[test]
fn unknown_outputs_do_not_get_perfect_cohesion() {
    for code in [
        "def run(x):\n    send(x)\n",
        "def run(x):\n    if x: return x,x\n    return x\n",
        "def run(x):\n    return (*x,1)\n",
    ] {
        let got = judged(ROW, &[(PATH, code)], Some(&[]));
        assert!(
            matches!(&got.outcome,Outcome::Unknown{why,..} if why.contains(&crate::engine::answer::Reason::UnknownForm)),
            "{code} {got:?}"
        );
    }
}

#[test]
fn mark_a_fall_below_the_fifth_percentile_with_enough_peers() {
    let mut peers = String::new();
    for i in 1..=199 {
        writeln!(peers, "def peer{i}(x): return x").unwrap();
        if i >= 198 {
            let before = format!("def run(x,y):\n    a=x+y\n    return a,a\n{peers}");
            let after = format!("def run(x,y):\n    a=x+1\n    b=y+1\n    return a,b\n{peers}");
            let got = judged(ROW, &[(PATH, &after)], Some(&[(PATH, &before)]));
            let expected = if i == 199 {
                Crossing::Beyond
            } else {
                Crossing::TooFew
            };
            assert_eq!(got.crossings, [expected]);
        }
    }
}

#[test]
fn no_exit_makes_even_one_result_unknown() {
    for (path, text) in [
        ("src/f.rs", "fn dead()->i32 { loop {} 1 }"),
        (PATH, "def run(x):\n    while True: pass\n    return x\n"),
    ] {
        let got = judged(ROW, &[(path, text)], Some(&[]));
        assert!(matches!(got.outcome, Outcome::Unknown { .. }), "{got:?}");
    }
}

#[test]
fn array_assertions_preserve_both_results() {
    check(
        "src/f.ts",
        "function pair(x:number,y:number){let a=x+1;let b=y+1;return [a,b] as const;}\n",
        1. / 3.,
    );
}

#[test]
fn type_arguments_do_not_split_outputs() {
    check(
        "src/f.rs",
        "fn f(x:i32)->i32 { let a=x+1; g::<i32,u8>(a) }",
        1.,
    );
    let detail = check(
        "src/f.ts",
        "function pair(x:number,y:number){let a=x+1;let b=y+1;return [g<A,B>(a),b];}\n",
        1. / 3.,
    );
    assert!(detail.starts_with("2 outputs"), "{detail}");
}

#[test]
fn returning_a_closure_does_not_expose_its_parameters_as_results() {
    let text = "def f(x):\n    a=x+1\n    return lambda p,q: p+q\n";
    let got = judged(ROW, &[(PATH, text)], Some(&[]));
    assert!(matches!(got.outcome, Outcome::Unknown { .. }), "{got:?}");
}

#[test]
fn rust_comparisons_keep_their_output_separator() {
    check(
        "src/f.rs",
        "fn f(x:i32,y:i32)->(bool,bool){ let a=x+1; let b=y+1; (a < 0, b > -1) }",
        1. / 3.,
    );
}

#[test]
fn typescript_comparisons_keep_their_output_separator() {
    check(
        "src/f.ts",
        "function f(x:number,y:number){ const a=x+1; const b=y+1; return [a < 0, b > -1]; }",
        1. / 3.,
    );
}

#[test]
fn a_prefix_operand_after_a_comparison_cannot_end_type_arguments() {
    for rhs in ["~0", "Number(!false)", "this.value"] {
        let text = format!(
            "function f(this:{{value:number}},x:number,y:number){{const a=x+1;const b=y+1;return [a<0,b>{rhs}];}}"
        );
        check("src/f.ts", &text, 1. / 3.);
    }
}
