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
