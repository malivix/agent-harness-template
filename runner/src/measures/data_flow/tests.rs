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
