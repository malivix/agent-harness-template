//! Count written values at their reads, including earlier trips through a loop.
use crate::engine::answer::Outcome;
use crate::measures::Crossing;
use crate::measures::shape::tests::{change, judged};
use std::fmt::Write;

const PAIRS: &str = "dep-degree";
const OUTSIDE: &str = "oviedo-data-flow";

fn counts(code: &str, pairs: u64, outside: u64) {
    for (row, want) in [(PAIRS, pairs), (OUTSIDE, outside)] {
        let old = "def run(x):\n    return 0\n";
        let new = format!("def run(x):\n    {code}\n");
        assert_eq!(
            change(row, "src/a.py", old, &new),
            [format!("run 0 -> {want}")],
            "{row} {code}"
        );
    }
}

#[test]
fn straight_line_reads_share_one_block() {
    counts("y = x + 1\n    z = y + y\n    return z", 4, 1);
    counts("a = 1\n    a = 2\n    return a", 1, 0);
    counts("return x + x", 2, 1);
}

#[test]
fn a_write_replaces_earlier_values_only_after_its_right_hand_side() {
    counts(
        "x = x + 1\n    if x > 2:\n        x = x + 2\n    return x + x",
        7,
        4,
    );
}

#[test]
fn a_loop_can_read_the_value_from_its_previous_trip() {
    counts("while x > 2:\n        x = x - 1\n    return x", 6, 5);
}

#[test]
fn unreachable_code_contributes_no_reads() {
    counts("a = x\n    return a\n    b = 2\n    return b + b", 2, 1);
}

#[test]
fn the_inner_variable_does_not_replace_the_outer_one() {
    let old = "fn run(x: i32) -> i32 { 0 }";
    let new = "fn run(x: i32) -> i32 { if x > 1 { let x = 2; let _y = x; } x }";
    for (row, want) in [(PAIRS, 3), (OUTSIDE, 2)] {
        assert_eq!(
            change(row, "src/a.rs", old, new),
            [format!("run 0 -> {want}")]
        );
    }
}

#[test]
fn a_rank_needs_two_hundred_functions_and_an_increase() {
    for (size, previous, expected) in [
        (199, "0", Crossing::TooFew),
        (200, "0", Crossing::Beyond),
        (200, "x + y + 1", Crossing::Within),
    ] {
        let mut peers = String::new();
        for n in 1..size {
            writeln!(peers, "def peer{n}(x): return x").unwrap();
        }
        let old = format!("{peers}def run(x,y): return {previous}\n");
        let new = format!("{peers}def run(x,y): return x + y\n");
        for row in [PAIRS, OUTSIDE] {
            let got = judged(row, &[("src/a.py", &new)], Some(&[("src/a.py", &old)]));
            assert_eq!(got.crossings, [expected], "{row} {size} {previous}");
        }
    }
}

#[test]
fn the_data_count_also_reports_control_flow_edges() {
    let got = judged(
        OUTSIDE,
        &[("src/a.py", "def run(x): return x\n")],
        Some(&[]),
    );
    let Outcome::Found { rows, .. } = got.outcome else {
        panic!("{got:?}")
    };
    assert_eq!(rows[0].0.text, "2 control flow edges, 1 outside definition");
}

fn among(peers: &str, row: &str) -> Vec<Crossing> {
    let old = [
        ("src/a.py", "def run(a,b): return a\n"),
        ("src/other.py", peers),
    ];
    let new = [
        ("src/a.py", "def run(a,b): return a+b\n"),
        ("src/other.py", peers),
    ];
    judged(row, &new, Some(&old)).crossings
}
fn small(n: usize) -> String {
    let mut peers = String::new();
    for x in 0..n {
        writeln!(peers, "def peer{x}(a): return a").unwrap();
    }
    peers
}

#[test]
fn unsampled_unchanged_functions_do_not_hide_a_rank() {
    let peers = small(2001);
    assert_eq!(among(&peers, PAIRS), [Crossing::Beyond]);
}

#[test]
fn a_gap_that_can_hide_any_number_of_peers_leaves_the_rank_unknown() {
    let peers = small(199) + "def incomplete(:\n";
    assert_eq!(among(&peers, OUTSIDE), [Crossing::NotComparable]);
}

#[test]
fn one_unknown_peer_cannot_change_a_rank_but_many_might() {
    let mut peers = small(199);
    for x in 0..20 {
        writeln!(peers, "def late{x}(a):\n    f = lambda: a\n    return f").unwrap();
        if x == 0 {
            assert_eq!(among(&peers, PAIRS), [Crossing::Beyond]);
        }
    }
    assert_eq!(among(&peers, PAIRS), [Crossing::NotComparable]);
}

const LIVE: &str = "live-variables-span";

fn interval(text: &str, mean: &str, detail: &str) {
    let result = judged(LIVE, &[("src/a.py", text)], Some(&[]));
    let Outcome::Found { rows, .. } = result.outcome else {
        panic!("{result:?}")
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0.sides.head.to_string(), mean);
    assert_eq!(rows[0].0.text, detail);
}

#[test]
fn span_counts_statements_and_counts_each_local_once_per_statement() {
    for text in [
        "def run(x):\n    a=x+x\n    # skip\n\n    b=2\n    return a + b + b\n",
        "def run(x): a=x+x; b=2; return a + b + b\n",
    ] {
        interval(text, "2", "3 statements, mean gap 0.5");
    }
}

#[test]
fn a_single_mention_has_no_gap() {
    interval(
        "def run(x): return x + x\n",
        "1",
        "1 statement, no repeated mentions",
    );
}

#[test]
fn a_condition_counts_once_and_a_ternary_stays_in_its_statement() {
    interval(
        "def run(x):\n    if x:\n        return x\n    return 0\n",
        "0.6667",
        "3 statements, mean gap 0",
    );
    interval(
        "def run(x):\n    a=1 if x else 2\n    return a\n",
        "1.5",
        "2 statements, mean gap 0",
    );
}

#[test]
fn span_uses_the_project_percentile_even_when_it_did_not_grow() {
    let peers = small(199);
    let old = "def run(x):\n    a=x\n    b=2\n    return a+b\n";
    let new = old.replace("b=2", "b=3");
    let report = judged(
        LIVE,
        &[("src/a.py", &new), ("src/b.py", &peers)],
        Some(&[("src/a.py", old), ("src/b.py", &peers)]),
    );
    assert_eq!(report.crossings, [Crossing::Beyond]);
}

#[test]
fn distinct_bindings_with_one_spelling_have_separate_intervals() {
    let old = "fn run() -> i32 { 0 }";
    let new = "fn run() -> i32 { let x = 1; { let x = 2; let _n = x; } x }";
    assert_eq!(change(LIVE, "src/a.rs", old, new), ["run 0 -> 1.75"]);
}

#[test]
fn go_named_results_belong_to_the_header() {
    let result = judged(
        LIVE,
        &[("src/a.go", "package a\nfunc run() (x int) { return }")],
        Some(&[]),
    );
    let Outcome::Found { rows, .. } = result.outcome else {
        panic!("{result:?}")
    };
    assert_eq!(rows[0].0.text, "1 statement, no repeated mentions");
    assert_eq!(rows[0].0.sides.head.to_string(), "1");
}

#[test]
fn a_new_let_in_the_same_block_opens_a_new_interval_after_its_value() {
    let old = "fn run() -> i32 { 0 }";
    for (rhs, value) in [("3", "1"), ("x+1", "1.5")] {
        let text = format!("fn run() -> i32 {{ let x=1; let y=2; let x={rhs}; x }}");
        assert_eq!(
            change(LIVE, "src/a.rs", old, &text),
            [format!("run 0 -> {value}")]
        );
    }
}

#[test]
fn a_nested_function_owns_its_own_statements_and_mentions() {
    let text = "def run(x):\n    def inner():\n        return x\n    return x\n";
    let result = judged(LIVE, &[("src/a.py", text)], Some(&[]));
    let Outcome::Found { rows, .. } = result.outcome else {
        panic!("{result:?}")
    };
    let own = rows
        .iter()
        .find(|r| r.0.place.name.as_deref() == Some("run"))
        .expect("outer function");
    assert_eq!(own.0.sides.head.to_string(), "1");
    assert_eq!(own.0.text, "1 statement, no repeated mentions");
}
