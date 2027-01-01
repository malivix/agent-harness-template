//! Use the heaviest role when a parameter does several jobs.
use crate::engine::answer::Outcome;
use crate::measures::shape::tests::{change, judged};

const ROLE: &str = "chapin-q";

#[test]
fn parameter_roles_have_separate_counts() {
    let text = "def run(a,b,c,d,e):\n    if c:\n        b=b+1\n    send(d)\n    return a+b\n";
    let got = judged(ROLE, &[("src/a.py", text)], Some(&[]));
    let Outcome::Found { rows, .. } = got.outcome else {
        panic!("{got:?}")
    };
    assert_eq!(rows[0].0.sides.head.to_string(), "2.55");
    assert_eq!(
        rows[0].0.text,
        "1 needed, 1 modified, 1 control, 1 forwarded"
    );
}

#[test]
fn a_control_parameter_outweighs_a_write_or_pass() {
    for (before, after, want) in [
        ("send(x)", "send(x+1)", "0.7071 -> 1"),
        ("return x", "x=4", "1 -> 1.414"),
        ("x=2", "while x:\n        x-=1", "1.414 -> 1.732"),
        ("send(x)", "send(x)\n    if x: return 1", "0.7071 -> 1.732"),
        ("return x", "return 1 if x else 2", "1 -> 1.732"),
        ("return 1", "return x if ready() else 0", "0 -> 1"),
    ] {
        let text = |body: &str| format!("def run(x):\n    {body}\n");
        assert_eq!(
            change(ROLE, "src/a.py", &text(before), &text(after)),
            [format!("run {want}")],
            "{after}"
        );
    }
}

#[test]
fn the_body_of_an_arrow_function_is_not_a_condition() {
    assert_eq!(
        change(
            ROLE,
            "src/a.ts",
            "const run = (x:number) => 0;",
            "const run = (x:number) => x + 1;"
        ),
        ["run 0 -> 1"]
    );
}

#[test]
fn local_decisions_do_not_promote_parameters_with_the_same_spelling() {
    assert_eq!(
        change(
            ROLE,
            "src/a.rs",
            "fn run(x:bool) { send(x); }",
            "fn run(x:bool) { send(x); let x=true; if x { send(x); } }"
        ),
        ["run 0.7071 -> 0.7071"]
    );
}

#[test]
fn forwarding_uses_the_call_arguments_after_type_arguments() {
    for (ext, before, after) in [
        ("rs", "fn run(x:u8) {}", "fn run(x:u8) { send::<u8>(x); }"),
        (
            "ts",
            "function run(x:number) {}",
            "function run(x:number) { send<number>(x); }",
        ),
        (
            "ts",
            "function run(x:number) {}",
            "function run(x:number) { send?.(x); }",
        ),
        (
            "rs",
            "impl S { fn run(self) {} }",
            "impl S { fn run(self) { send(self); } }",
        ),
    ] {
        assert_eq!(
            change(ROLE, &format!("src/a.{ext}"), before, after),
            ["run 0 -> 0.7071"],
            "{after}"
        );
    }
}

#[test]
fn only_the_test_in_a_go_header_controls_the_choice() {
    for header in [
        "if send(x); y {}",
        "switch send(x); y { case true: return }",
    ] {
        let start = "package a\nfunc run(x int, y bool)";
        assert_eq!(
            change(
                ROLE,
                "src/a.go",
                &format!("{start} {{}}"),
                &format!("{start} {{ {header} }}")
            ),
            ["run 0 -> 1.871"],
            "{header}"
        );
    }
}

#[test]
fn a_short_declaration_can_write_a_parameter_in_go() {
    let start = "package a\nfunc run(x int) int";
    assert_eq!(
        change(
            ROLE,
            "src/a.go",
            &format!("{start} {{ return x }}"),
            &format!("{start} {{ x,y := 1,2; return x+y }}")
        ),
        ["run 1 -> 1.414"]
    );
}

#[test]
fn expanding_an_argument_is_a_use() {
    for (ext, before, after) in [
        (
            "go",
            "package a\nfunc run(x []int) { send(x) }",
            "package a\nfunc run(x []int) { send(x...) }",
        ),
        (
            "ts",
            "function run(x:number[]) { send(x); }",
            "function run(x:number[]) { send(...x); }",
        ),
        ("py", "def run(x): send(x)\n", "def run(x): send(*x)\n"),
    ] {
        assert_eq!(
            change(ROLE, &format!("src/a.{ext}"), before, after),
            ["run 0.7071 -> 1"],
            "{after}"
        );
    }
}
