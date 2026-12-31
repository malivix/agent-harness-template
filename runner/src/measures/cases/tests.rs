//! Decisions that keep compiling when the project adds another choice.
use crate::engine::answer::{Newness, Outcome, Value};
use crate::measures::Catalog;
use crate::parsers::facts::{Beside, Case};

const WILD: &str = "catch-all-over-closed-type";
const SILENT: &str = "silent-paths";
const RUST: &str = "enum Part { Left, Middle, Right, Top, Bottom }\n";
const MATCH: &str =
    "fn side(p: Part) -> i32 {\n match p { Part::Left | Part::Right => 1, _ => 0 }\n}\n";
const PY: &str =
    "from enum import Enum\nclass Part(Enum):\n    LEFT = 1\n    RIGHT = 2\n    TOP = 3\n";
const PY_MATCH: &str = "def side(p):\n    match p:\n        case Part.LEFT | Part.RIGHT: return 1\n        case _: return None\n";
const GO: &str = "package main\ntype Part int\nconst (\n Left Part = iota\n Middle\n Right\n)\n";
const GO_SWITCH: &str = "func side(p Part) string {\n switch p {\n case Left, Right: return \"side\"\n default: return \"\"\n }\n}\n";
const TS: &str = "type Part = 'left' | 'middle' | 'right';\n";
const TS_SWITCH: &str = "function side(p: Part) {\n switch(p) { case 'left': case 'right': return 'side'; default: return null; }\n}";

fn judge(row: &str, path: &str, before: &str, after: &str) -> Outcome {
    let source = |text: &str| [(path.to_string(), text.to_owned())].into_iter().collect();
    let case = Case {
        base: Some(source(before)),
        files: source(after),
        ..Case::default()
    };
    let catalog = Catalog::load().unwrap();
    case.judge(catalog.find(row).unwrap(), &super::UNIT, Beside::NOTHING)
        .unwrap()
        .outcome
}

fn found(out: Outcome, line: u32, count: u64, when: &Newness) {
    let Outcome::Found { rows, open, .. } = out else {
        panic!("{out:?}")
    };
    assert_eq!(open, vec![]);
    assert_eq!(rows.len(), 1, "{rows:?}");
    let (hit, new) = &rows[0];
    assert_eq!(new, when);
    assert_eq!(hit.place.lines.unwrap().first, line);
    assert_eq!(hit.sides.head, Value::count(count));
}

fn clear(out: &Outcome) {
    assert!(matches!(out, Outcome::Clear { .. }), "{out:?}");
}

#[test]
fn rust_counts_unlisted_variants_once_even_with_or_patterns() {
    found(
        judge(WILD, "src/lib.rs", RUST, &format!("{RUST}{MATCH}")),
        3,
        3,
        &Newness::New,
    );
}

#[test]
fn python_enum_and_an_empty_answer() {
    for row in [WILD, SILENT] {
        found(
            judge(row, "app.py", PY, &format!("{PY}{PY_MATCH}")),
            7,
            1,
            &Newness::New,
        );
    }
}

#[test]
fn a_typed_go_constant_can_inherit_the_previous_type() {
    for row in [WILD, SILENT] {
        found(
            judge(row, "main.go", GO, &format!("{GO}{GO_SWITCH}")),
            9,
            1,
            &Newness::New,
        );
    }
}

#[test]
fn script_literal_union_and_fallthrough() {
    for row in [WILD, SILENT] {
        found(
            judge(row, "app.ts", TS, &format!("{TS}{TS_SWITCH}")),
            3,
            1,
            &Newness::New,
        );
    }
}

#[test]
fn a_new_unhandled_value_changes_an_old_default() {
    let before = format!("{TS}{TS_SWITCH}");
    let after = before.replace("'middle'", "'top' | 'middle'");
    for row in [WILD, SILENT] {
        found(judge(row, "app.ts", &before, &after), 3, 2, &Newness::New);
    }
}

#[test]
fn a_line_shift_does_not_add_a_second_problem() {
    let before = format!("{RUST}{MATCH}");
    found(
        judge(WILD, "lib.rs", &before, &format!("// Header\n{before}")),
        4,
        3,
        &Newness::Old,
    );
}

#[test]
fn matching_an_integer_is_open() {
    let text = "fn side(p:i32) -> i32 { match p { 1 | 2 => 1, _ => 0 } }";
    clear(&judge(WILD, "lib.rs", "", text));
}

#[test]
fn every_named_member_and_a_default_is_complete() {
    let text = format!("{TS}{TS_SWITCH}").replace("case 'left':", "case 'middle': case 'left':");
    for row in [WILD, SILENT] {
        clear(&judge(row, "app.ts", TS, &text));
    }
}

#[test]
fn explicit_rejection_is_an_answer() {
    let text = format!("{PY}{PY_MATCH}").replace("return None", "raise ValueError()");
    clear(&judge(SILENT, "app.py", PY, &text));
}

#[test]
fn a_guard_is_not_a_decision_over_every_value() {
    let text = format!("{PY}def side(p):\n    if p == Part.LEFT: return\n    process(p)\n");
    clear(&judge(SILENT, "app.py", PY, &text));
}

#[test]
fn rust_none_is_a_silent_return() {
    let code = format!(
        "{RUST}fn side(p: Part) -> Option<i32> {{\n match p {{ Part::Left => Some(1), Part::Right => Some(2), _ => None }}\n}}"
    );
    found(judge(SILENT, "lib.rs", RUST, &code), 3, 3, &Newness::New);
}

#[test]
fn a_newly_swallowed_member_matters_when_the_count_stays_flat() {
    let before = format!("{TS}{TS_SWITCH}");
    let after = before.replace("case 'left':", "case 'middle':");
    for row in [WILD, SILENT] {
        found(judge(row, "app.ts", &before, &after), 3, 1, &Newness::New);
    }
}

#[test]
fn a_chain_over_the_same_subject_can_fall_off_the_end() {
    let before = format!(
        "{PY}def side(p):\n    if p == Part.LEFT: return 1\n    elif p == Part.RIGHT: return 2\n"
    );
    found(judge(SILENT, "sides.py", PY, &before), 7, 1, &Newness::New);
    clear(&judge(
        SILENT,
        "sides.py",
        PY,
        &format!("{before}    return 3\n"),
    ));
    clear(&judge(
        SILENT,
        "sides.py",
        PY,
        &format!("{before}    else: raise ValueError\n"),
    ));
    clear(&judge(
        SILENT,
        "sides.py",
        PY,
        &before.replace("elif p", "elif q"),
    ));
}

#[test]
fn a_match_with_no_default_can_be_silent_at_the_end() {
    let text = format!(
        "{PY}{}",
        PY_MATCH.replace("        case _: return None\n", "")
    );
    clear(&judge(WILD, "app.py", PY, &text));
    found(judge(SILENT, "app.py", PY, &text), 7, 1, &Newness::New);
    clear(&judge(
        SILENT,
        "app.py",
        PY,
        &format!("{text}    return 2\n"),
    ));
}

#[test]
fn qualified_outside_names_do_not_belong_to_the_local_enum() {
    clear(&judge(
        WILD,
        "app.py",
        PY,
        &format!("{PY}{}", PY_MATCH.replace("Part.", "Other.")),
    ));
}

#[test]
fn the_same_type_name_in_two_modules_cannot_make_one_larger_set() {
    let extra = "enum Part { Left, Right, Other }";
    let case = Case {
        base: Some(
            [
                ("other.rs".to_owned(), extra.to_owned()),
                ("lib.rs".to_owned(), RUST.to_owned()),
            ]
            .into_iter()
            .collect(),
        ),
        files: [
            ("other.rs".to_owned(), extra.to_owned()),
            ("lib.rs".to_owned(), format!("{RUST}{MATCH}")),
        ]
        .into_iter()
        .collect(),
        ..Case::default()
    };
    let catalog = Catalog::load().unwrap();
    let answer = case
        .judge(catalog.find(WILD).unwrap(), &super::UNIT, Beside::NOTHING)
        .unwrap()
        .outcome;
    assert!(matches!(answer, Outcome::Unknown { .. }), "{answer:?}");
}

#[test]
fn an_enum_of_strings_does_not_close_a_text_parameter() {
    let text = format!("{TS}{}", TS_SWITCH.replace("p: Part", "p: string"));
    clear(&judge(WILD, "app.ts", TS, &text));
}

mod probe;
mod table;
mod value;
