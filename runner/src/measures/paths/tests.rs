//! Syntactic paths may be impossible when tests reuse a condition.

use crate::measures::shape::tests::change;

const PATHS: &str = "ball-larus-paths";

fn diamonds(n: usize) -> String {
    format!(
        "def choose(x):\n    a = 0\n{}    return a\n",
        "    if x: a += 1\n".repeat(n)
    )
}

#[test]
fn the_path_count_must_grow_and_exceed_sixty_four() {
    for (before, now, answer) in [
        (5, 6, "choose 32 -> 64"),
        (6, 7, "choose 64 -> 128!"),
        (7, 8, "choose 128 -> 256!"),
        (8, 7, "choose 256 -> 128"),
    ] {
        assert_eq!(
            change(PATHS, "src/a.py", &diamonds(before), &diamonds(now)),
            [answer]
        );
    }
}

#[test]
fn short_circuiting_adds_a_way_to_skip_the_second_test() {
    for (path, old) in [
        (
            "src/a.py",
            "def choose(x, y):\n    if x: return 1\n    return 0\n",
        ),
        (
            "src/a.rs",
            "fn choose(x: bool, y: bool) -> i32 { if x { return 1; } 0 }",
        ),
        (
            "src/a.go",
            "package a\nfunc choose(x, y bool) int { if x { return 1 }; return 0 }",
        ),
        (
            "src/a.ts",
            "function choose(x: boolean, y: boolean) { if (x) { return 1; } return 0; }",
        ),
    ] {
        let new = old
            .replace("if x:", "if x and y:")
            .replace("if x {", "if x && y {")
            .replace("if (x)", "if (x && y)");
        assert_eq!(change(PATHS, path, old, &new), ["choose 2 -> 3"], "{path}");
    }
}

#[test]
fn the_two_ends_of_a_back_edge_start_and_finish_segments() {
    let old = "def choose(x):\n    return x\n";
    let new = "def choose(x):\n    while x:\n        x -= 1\n    return x\n";
    assert_eq!(change(PATHS, "src/a.py", old, new), ["choose 1 -> 4"]);
}

#[test]
fn large_counts_keep_a_lower_bound() {
    let result = change(PATHS, "src/a.py", &diamonds(5), &diamonds(64));
    assert_eq!(result, ["choose 32 -> at least 9223372036854775808!"]);
}

#[test]
fn no_history_leaves_the_comparison_open() {
    use crate::measures::shape::tests::{judged, told};
    assert_eq!(
        told(&judged(PATHS, &[("src/a.py", &diamonds(8))], None)),
        ["unknown"]
    );
}

#[test]
fn forward_continue_still_reaches_the_update_before_looping() {
    let old = "function choose(n: number) { return n; }";
    let new = "function choose(n: number) { for (let i=0; i<n; i++) { continue; } return n; }";
    assert_eq!(change(PATHS, "src/a.ts", old, new), ["choose 1 -> 4"]);
}

#[test]
fn a_jump_to_an_earlier_label_need_not_repeat_any_code() {
    let old = "package a\nfunc choose() int { return 1 }";
    let new =
        "package a\nfunc choose() int {\n goto second\nfirst:\n return 1\nsecond:\n goto first\n}";
    assert_eq!(change(PATHS, "src/a.go", old, new), ["choose 1 -> 1"]);
}

#[test]
fn moving_a_branch_out_one_level_changes_paths_without_changing_tokens() {
    let tail = "    if x: a += 1\n".repeat(5);
    let old = format!(
        "def choose(x, y):\n    a = 0\n    if x:\n        a += 1\n        if y: a += 2\n{tail}    return a\n"
    );
    let new = old.replace("        if y", "    if y");
    assert_eq!(change(PATHS, "src/a.py", &old, &new), ["choose 96 -> 128!"]);
}
#[test]
fn two_lower_bounds_do_not_prove_growth() {
    let count = "at least 9223372036854775808";
    assert_eq!(
        change(PATHS, "src/a.py", &diamonds(64), &diamonds(65)),
        [format!("choose {count} -> {count}?")]
    );
}

#[test]
fn unchanged_tokens_and_equal_lower_bounds_cannot_rule_out_a_change() {
    let tail = "    if x: a += 1\n".repeat(62);
    let old = format!(
        "def choose(x, y):\n    a = 0\n    if x:\n        a += 1\n        if y: a += 2\n{tail}    return a\n"
    );
    let new = old.replace("        if y", "    if y");
    let count = "at least 9223372036854775808";
    assert_eq!(
        change(PATHS, "src/a.py", &old, &new),
        [format!("choose {count} -> {count}?")]
    );
}

#[test]
fn a_comment_alone_leaves_the_count_unchanged() {
    let old = "def run(x): return x\n";
    let new = format!("# note\n{old}");
    assert_eq!(change(PATHS, "src/a.py", old, &new), ["unchanged"]);
}

const KNOTS: &str = "knots";

#[test]
fn the_label_order_distinguishes_crossing_and_nested_jumps() {
    let source = |first: &str, second: &str| {
        format!(
            "package a\nfunc run(x,y bool) {{\n if x {{ goto {first} }}\n if y {{ goto {second} }}\na: send(1)\nb: send(2)\n}}\n"
        )
    };
    assert_eq!(
        change(KNOTS, "src/a.go", &source("b", "a"), &source("a", "b")),
        ["run 0 -> 1"]
    );
}

#[test]
fn jumps_on_one_line_do_not_cross_even_if_the_tokens_match_a_crossing() {
    let head =
        "fn run(mut i:i32) {\n while i>0 {\n if i>3 { break; }\n i-=1; continue;\n }\n send(i);\n}";
    let base = head.replace("}\n i-=", "} i-=");
    assert_eq!(change(KNOTS, "src/a.rs", &base, head), ["run 0 -> 1"]);
}

#[test]
fn transfers_in_dead_code_and_ordinary_branches_add_no_crossing() {
    let base = "def run(x):\n    if x: send(1)\n    else: send(2)\n";
    let head = "def run(x):\n    while x:\n        break\n        continue\n    return x\n";
    assert_eq!(change(KNOTS, "src/a.py", base, head), ["run 0 -> 0"]);
}

#[test]
fn loop_breaks_with_the_same_target_do_not_cross_each_other() {
    let base = "function run(x:number) { return x; }";
    let head = "function run(x:number) {\n while(x>0) {\n if(x>4) break;\n if(x<2) break;\n x--; continue;\n }\n return x;\n}";
    assert_eq!(change(KNOTS, "src/a.ts", base, head), ["run 0 -> 2"]);
}

#[test]
fn go_separators_are_not_break_destinations() {
    let base = "package a\nfunc run(x bool) { send(x) }";
    for sep in ["\n", ";\n"] {
        let head = format!(
            "package a\nfunc run(x bool) {{\n for {{\n  if x {{ break }}\n  goto done\n }}{sep}done: send(x)\n}}"
        );
        assert_eq!(
            change(KNOTS, "src/a.go", base, &head),
            ["run 0 -> 0"],
            "{head}"
        );
    }
}

#[test]
fn the_end_of_a_python_function_is_after_its_last_statement() {
    let base = "def run(x):\n    return x\n";
    let head =
        "def run(x):\n    while x:\n        if x == 3: break\n        x -= 1\n        continue\n";
    assert_eq!(change(KNOTS, "src/a.py", base, head), ["run 0 -> 1"]);
}

const ESSENTIAL: &str = "essential-complexity";

#[test]
fn a_conditional_exit_inside_a_tested_loop_leaves_two_decisions() {
    let source = |middle: &str| {
        format!(
            "def run(x):\n    while x > 0:\n        x -= 1\n        {middle}\n        send(x)\n    return x\n"
        )
    };
    let plain = source("if x == 3: send(x)");
    let exit = source("if x == 3: break");
    assert_eq!(
        change(ESSENTIAL, "src/a.py", &plain, &exit),
        ["run 1 -> 3!"]
    );
    assert_eq!(change(ESSENTIAL, "src/a.py", &exit, &plain), ["run 3 -> 1"]);
}

#[test]
fn a_loop_inside_a_choice_inside_a_loop_folds_to_one() {
    for (ext, base, head) in [
        (
            "rs",
            "fn run(x:i32) -> i32 { x }",
            "fn run(mut x:i32) -> i32 { while x>0 { if x>2 { while x>4 { x-=1; } } x-=1; } x }",
        ),
        (
            "ts",
            "function run(x:number) { return x; }",
            "function run(x:number) { do { if(x>2) { do { x--; } while(x>4); } x--; } while (x>0); return x; }",
        ),
        (
            "go",
            "package a\nfunc run(x int) int { return x }",
            "package a\nfunc run(x int) int { for x>0 { if x>2 { for x>4 { x-- } }; x-- }; return x }",
        ),
    ] {
        assert_eq!(
            change(ESSENTIAL, &format!("src/a.{ext}"), base, head),
            ["run 1 -> 1"],
            "{head}"
        );
    }
}

#[test]
fn entering_a_cycle_at_two_different_places_is_not_a_structured_loop() {
    let base = "package a\nfunc run(x int) int { return x }";
    let head = "package a\nfunc run(x int) int {\n if x > 0 { goto inside }\nstart: x++\ninside: if x < 3 { goto start }\n return x\n}";
    assert_eq!(change(ESSENTIAL, "src/a.go", base, head), ["run 1 -> 3!"]);
}

const DESIGN: &str = "module-design-complexity";

#[test]
fn keep_a_decision_over_a_call_but_not_over_a_local_value() {
    let source = |text: &str| {
        format!("def adjust(x): return x+1\ndef other(x): return x+2\ndef run(x):\n    {text}\n")
    };
    let plain = source("return adjust(x)");
    for (body, answer) in [
        ("if x: x = x+2\n    return adjust(x)", "run 1 -> 1"),
        ("if x: return adjust(x)\n    return other(x)", "run 1 -> 2"),
        ("if adjust(x): return 1\n    return 0", "run 1 -> 1"),
        ("while x: x-=1\n    return adjust(x)", "run 1 -> 1"),
        ("while x: x=adjust(x)\n    return x", "run 1 -> 2"),
        ("while adjust(x): x-=1\n    return x", "run 1 -> 2"),
        ("if x and adjust(x): x=3\n    return x", "run 1 -> 2"),
    ] {
        assert_eq!(
            change(DESIGN, "src/a.py", &plain, &source(body)),
            [answer],
            "{body}"
        );
    }
}

#[test]
fn the_integration_count_is_separate_from_the_function_value() {
    use crate::engine::answer::Outcome;
    use crate::measures::shape::tests::judged;
    let text = "def send(x): return x\ndef first(x):\n    if x: send(x)\ndef second(x):\n    if x: send(x)\n    if x>2: send(0)\n";
    let got = judged(DESIGN, &[("src/a.py", text)], Some(&[]));
    let Outcome::Found { rows, .. } = got.outcome else {
        panic!("{got:?}")
    };
    assert_eq!(rows.len(), 3);
    assert!(
        rows.iter().all(|(f, _)| f.text.contains("S1 = 4")),
        "{rows:?}"
    );
}

#[test]
fn a_callback_leaves_the_caller_open() {
    let base = "def run(x, missing): return x\n";
    let head = "def run(x, missing):\n    if x: return missing(x)\n    return x\n";
    assert_eq!(change(DESIGN, "src/a.py", base, head), ["unknown"]);
}

#[test]
fn an_argument_can_exit_before_invocation() {
    let source = |value: &str| {
        format!(
            "fn send(x:u8)->Option<u8> {{Some(x)}}\nfn run(x:Option<u8>)->Option<u8> {{send({value})}}"
        )
    };
    assert_eq!(
        change(DESIGN, "src/a.rs", &source("1"), &source("x?")),
        ["run 1 -> 2"]
    );
}

#[test]
fn a_branch_between_calls_on_one_line_matters() {
    let source = |expr: &str| {
        format!(
            "function f(x:number) {{ return x+1; }} function g(x:number) {{return x+2;}} function run(x:number) {{ return {expr}; }}"
        )
    };
    assert_eq!(
        change(
            DESIGN,
            "src/a.ts",
            &source("f(x)"),
            &source("x ? f(x) : g(x)")
        ),
        ["run 1 -> 2"]
    );
}

#[test]
fn returning_a_closure_does_not_invoke_its_body() {
    let source = |text: &str| {
        format!(
            "def send(x): return x\ndef run(x):\n    if x: return lambda: {text}\n    return None\n"
        )
    };
    assert_eq!(
        change(DESIGN, "src/a.py", &source("x"), &source("send(x)")),
        ["run 1 -> 1"]
    );
}

#[test]
fn a_python_lambda_default_runs_at_creation() {
    let source = |text: &str| {
        format!(
            "def send(x): return x\ndef run(x):\n    if x: return lambda y={text}: y\n    return None\n"
        )
    };
    assert_eq!(
        change(DESIGN, "src/a.py", &source("x"), &source("send(x)")),
        ["run 1 -> 2"]
    );
}

#[test]
fn an_unmodeled_branch_inside_a_lambda_default_is_not_an_unconditional_call() {
    let source =
        |text: &str| format!("def send(x): return x\ndef run(x):\n    return lambda y={text}: y\n");
    assert_eq!(
        change(
            DESIGN,
            "src/a.py",
            &source("x"),
            &source("send(x) if x else 1")
        ),
        ["unknown"]
    );
}

#[test]
fn the_integration_count_is_unknown_if_a_function_has_an_unresolved_call() {
    use crate::engine::answer::Outcome;
    use crate::measures::shape::tests::judged;
    let text = "def outer(callback): return callback()\ndef inner(x): return x\n";
    let got = judged(DESIGN, &[("src/a.py", text)], Some(&[]));
    let Outcome::Found { rows, .. } = got.outcome else {
        panic!("{got:?}")
    };
    assert_eq!(rows.len(), 1);
    assert!(rows[0].0.text.contains("S1 unknown"));
}
