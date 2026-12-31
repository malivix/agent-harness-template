//! Rare shared helpers can point to an existing piece of work.
use super::{Newness, Outcome, clear, found, judge, unknown};
use std::fmt::Write;

const ROW: &str = "function-written-again";
const OLD: &str = "fn current(){ alpha(); beta(); gamma(); delta(); epsilon(); }";
const SAME: &str = "fn repeated(){ gamma(); beta(); alpha(); epsilon(); delta(); }";

fn program(count: usize, functions: &str) -> String {
    let mut source = String::new();
    for word in ["alpha", "beta", "gamma", "delta", "epsilon"] {
        writeln!(source, "fn {word}() {{}}").unwrap();
    }
    for i in 5..count {
        writeln!(source, "fn extra{i}() {{}}").unwrap();
    }
    format!("{source}{functions}\n")
}

fn compare(count: usize, old: &str, addition: &str) -> Outcome {
    let before = program(count, old);
    let after = format!("{before}{addition}\n");
    judge(ROW, "core.rs", &before, &after)
}

#[test]
fn at_most_one_twentieth_of_the_functions_may_use_a_name() {
    found(compare(38, OLD, SAME), 40, "repeated", "current");
    clear(&compare(37, OLD, SAME));
}

#[test]
fn four_fifths_in_common_is_enough() {
    found(
        compare(
            45,
            OLD,
            "fn repeated(){ beta(); alpha(); gamma(); delta(); }",
        ),
        47,
        "repeated",
        "4 of 5",
    );
    clear(&compare(
        45,
        OLD,
        "fn repeated(){ alpha(); beta(); gamma(); }",
    ));
}

#[test]
fn repeated_uses_count_once() {
    found(
        compare(
            38,
            OLD,
            "fn repeated(){ alpha(); beta(); gamma(); delta(); delta(); }",
        ),
        40,
        "repeated",
        "4 of 5",
    );
    clear(&compare(
        50,
        "fn current(){ alpha(); beta(); alpha(); }",
        "fn repeated(){ alpha(); beta(); alpha(); }",
    ));
}

#[test]
fn direct_reuse_is_already_an_answer() {
    clear(&compare(
        45,
        OLD,
        "fn repeated(){ current(); alpha(); beta(); gamma(); delta(); epsilon(); }",
    ));
}

#[test]
fn exclude_test_setup() {
    clear(&compare(45, OLD, &format!("#[test]\n{SAME}")));
}

#[test]
fn two_new_functions_do_not_prove_a_previous_solution() {
    clear(&compare(45, "", &format!("{OLD}\n{SAME}")));
}

#[test]
fn a_renamed_function_is_not_a_new_function() {
    let before = program(65, &format!("{OLD}\n{SAME}"));
    let after = before.replace("repeated", "moved");
    clear(&judge(ROW, "core.rs", &before, &after));
}

#[test]
fn ask_about_each_companion_once_and_in_order() {
    let out = compare(
        65,
        &format!("{OLD}\n{}", OLD.replace("current", "another")),
        SAME,
    );
    let Outcome::Found { rows, .. } = out else {
        panic!("{out:?}")
    };
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|(_, n)| *n == Newness::New));
    assert!(rows[0].0.text.contains("current"));
    assert!(rows[1].0.text.contains("another"));
}

#[test]
fn uncertain_calls_cannot_establish_overlap() {
    unknown(&compare(
        45,
        OLD,
        "fn repeated(op: Handler){ alpha(); beta(); gamma(); delta(); op.missing(); }",
    ));
}

#[test]
fn a_separate_outside_call_does_not_hide_known_helpers() {
    found(
        compare(
            45,
            OLD,
            "fn repeated(){ alpha(); beta(); gamma(); delta(); missing(); }",
        ),
        47,
        "repeated",
        "4 of 5",
    );
}

#[test]
fn include_external_helper_names() {
    let before = program(
        45,
        "fn current(){ import_sheet(); parse_sheet(); check_sheet(); }",
    );
    let after = format!("{before}fn repeated(){{ check_sheet(); parse_sheet(); import_sheet(); }}");
    found(
        judge(ROW, "core.rs", &before, &after),
        47,
        "repeated",
        "3 of 3",
    );
}
