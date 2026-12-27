//! What the planted faults of `fixtures/measures/copies/` do not show: damaged input, edits that
//! fit only one copy, and copies that were there before.

use std::collections::BTreeSet;
use std::path::Path;

use super::edits::{edits, line_now};
use crate::checks::ReadingCell;
use crate::checks::measures::judge_rows;
use crate::engine::Limits;
use crate::engine::answer::{LineRange, Newness, Outcome};
use crate::engine::facts::{ChangeStatus, ChangedFile, FactSet};
use crate::fixture::{Fixture, Random};
use crate::measures::{Catalog, RunWhen};
use crate::parsers::facts::RowCases;

const LEFT: &str = "copy-left-behind";
const NEAR: &str = "near-copies";
const NEW: &str = "new-copies";

/// A function that is no copy of anything.
const SHORT: &str = "def width(box):\n    return box.width\n";

/// The languages, with the end of a file name, the name of the function and its first statement.
const LANGUAGES: [[&str; 4]; 4] = [
    ["python", "py", "load_prices", "    prices = []\n"],
    [
        "typescript",
        "ts",
        "loadPrices",
        "  const prices: number[] = [];\n",
    ],
    ["go", "go", "loadPrices", "\tprices := []int{}\n"],
    [
        "rust",
        "rs",
        "load_prices",
        "    let mut prices = Vec::new();\n",
    ],
];

/// A function of 14 to 20 lines with another name.
fn function_in([language, end, old, _]: [&str; 4], name: &str) -> String {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures/measures/copies");
    let path = folder.join(NEW).join("cases.toml");
    let all = RowCases::read(&std::fs::read_to_string(&path).unwrap(), &path).unwrap();
    let case = all[language].fault.as_ref().unwrap();
    case.files[&format!("src/goods.{end}")].replace(old, name)
}

fn function(name: &str) -> String {
    function_in(LANGUAGES[0], name)
}

/// A repository with `base` in its first commit and `files` written over it, not committed.
fn project(name: &str, base: &[(&str, &str)], files: &[(&str, &str)]) -> Fixture {
    let fixture = Fixture::new(&format!("copies_{name}"));
    fixture.git_init();
    for (file, text) in base {
        fixture.write(file, text);
    }
    fixture.commit("chore: start");
    fixture.branch("feat");
    for (file, text) in files {
        fixture.write(file, text);
    }
    fixture
}

/// The first line of each finding, with `new` or `old`, and the files with a gap beside them. Or the
/// outcome in one word.
fn judged(fixture: &Fixture, row: &str) -> Vec<String> {
    let catalog = Catalog::load().unwrap();
    let due = [catalog.find(row).unwrap()];
    let root = fixture.root().to_path_buf();
    let cell = ReadingCell::new(
        root,
        Some("main".to_owned()),
        FactSet::default(),
        Vec::new(),
    );
    let shared = cell.for_rows(&due).unwrap();
    let project = cell.project(RunWhen::Ci).unwrap();
    let mut answers = judge_rows((shared, project), &due, &Limits::gate()).unwrap();
    match answers.pop().unwrap().outcome {
        Outcome::Found { rows, open, .. } => {
            let open = open.iter().map(|gap| crate::walk::path_text(&gap.path));
            let open: BTreeSet<_> = open.map(|path| format!("{path} open")).collect();
            let words = rows.iter().map(|(finding, newness)| {
                let path = crate::walk::path_text(finding.place.path.as_ref().unwrap());
                let line = finding.place.lines.unwrap().first;
                let age = match newness {
                    Newness::New => "new",
                    Newness::Old => "old",
                    Newness::NotKnown(_) | Newness::NotAsked => "not known",
                };
                format!("{path}:{line} {age}")
            });
            words.chain(open).collect()
        }
        Outcome::Clear { .. } => vec!["clear".to_owned()],
        Outcome::Unknown { .. } => vec!["unknown".to_owned()],
        Outcome::Unchanged { .. } => vec!["unchanged".to_owned()],
        Outcome::NoneNew { .. } => vec!["none new".to_owned()],
        Outcome::NotHere => vec!["not here".to_owned()],
    }
}

#[test]
fn a_file_that_nobody_can_read_is_never_clear() {
    let (one, two) = (function("one"), function("two"));
    let base = [("a.py", &*one), ("b.py", &*two)];
    let fixture = project("unread", &base, &[("a.py", SHORT)]);
    for row in [NEW, NEAR, LEFT] {
        assert_eq!(judged(&fixture, row), ["clear"], "{row}");
    }
    // It is not of the change, and it can hold the other place of a copy.
    fixture.git(&["checkout", "-q", "-f", "main"]);
    std::fs::write(fixture.root().join("d.py"), b"x = '\xff\xfe'\n").unwrap();
    fixture.commit("chore: damage");
    fixture.git(&["checkout", "-q", "-B", "feat"]);
    fixture.write("a.py", SHORT);
    for row in [NEW, NEAR, LEFT] {
        assert_eq!(judged(&fixture, row), ["unknown"], "{row}");
    }
}

#[test]
fn an_edit_that_does_not_fit_the_other_copy_is_silent() {
    let (one, two) = (function("one"), function("two"));
    let line = "        rate = rates[number]\n";
    let fixed = one.replace(line, "        rate = rates.get(number, 100)\n");
    let base = [("a.py", &*one), ("b.py", &*two)];
    let of = |name: &str, a: &str, b: &str| {
        judged(&project(name, &base, &[("a.py", a), ("b.py", b)]), LEFT)
    };
    assert_eq!(of("fits", &fixed, &two), ["b.py:5 new"]);
    // Lines above the other copy move it.
    assert_eq!(
        of("shifted", &fixed, &format!("x = 1\n\n\n{two}")),
        ["b.py:8 new"]
    );
    assert_eq!(of("gone", &fixed, "x = 1\n"), ["clear"]);
    let call = "import b\n\n\ndef one(text, rates):\n    return b.two(text, rates)\n";
    assert_eq!(of("call", call, &two), ["clear"]);
    let comment = one.replace(line, &format!("        # A comment.\n{line}"));
    assert_eq!(of("comment", &comment, &two), ["clear"]);
    // The first line has the name of the function, which the other one does not have.
    let name = one.replace("text, rates)", "text, rates, more)");
    assert_eq!(of("name", &name, &two), ["clear"]);
}

#[test]
fn a_copy_that_was_there_is_old() {
    let (one, two) = (function("one"), function("two"));
    let base = [("a.py", &*one), ("b.py", &*two)];
    // The file is written new, and the text in it stands in the project as often as before.
    let fixture = project("old", &base, &[("c.py", &two)]);
    std::fs::remove_file(fixture.root().join("b.py")).unwrap();
    for row in [NEW, NEAR] {
        assert_eq!(judged(&fixture, row), ["c.py:1 old"], "{row}");
    }
    let third = project("third", &base, &[("c.py", &function("three"))]);
    for row in [NEW, NEAR] {
        assert_eq!(judged(&third, row), ["c.py:1 new"], "{row}");
    }
    // One change that writes most of both copies anew makes neither of them a copy.
    let again = |text: &str| {
        let is_end = |line: &str| line.ends_with(')') || line.ends_with(']');
        let more = |line: &str| if is_end(line) { " or 0" } else { "" };
        let lines = text.lines().map(|line| format!("{line}{}\n", more(line)));
        lines.collect::<String>()
    };
    let both = [("a.py", &*again(&one)), ("b.py", &*again(&two))];
    let both = project("both_old", &base, &both);
    assert_eq!(judged(&both, NEW), ["clear"]);
    assert_eq!(judged(&both, NEAR), ["a.py:1 old"]);
    // Two edited lines make two old functions no copy of the change.
    let edited = project(
        "edited",
        &base,
        &[("b.py", &two.replace("prices", "costs"))],
    );
    assert_eq!(judged(&edited, NEAR), ["clear"]);
}

/// A text at more places than the search compares leaves a doubt, never a clear row.
#[test]
fn a_text_at_too_many_places_is_never_clear() {
    // Every function has the form of the others and other names, so none is a copy.
    let words = [
        "text", "rates", "prices", "line", "name", "found", "amount", "rate",
    ];
    let other = |number: usize| {
        let rename = |text: String, word: &str| text.replace(word, &format!("{word:.1}{number}"));
        words.into_iter().fold(function("one"), rename)
    };
    let base: Vec<_> = (0..40).map(|at| (format!("f{at}.py"), other(at))).collect();
    let base: Vec<_> = base.iter().map(|(file, text)| (&**file, &**text)).collect();
    let fixture = project("many", &base, &[("new.py", &other(99))]);
    for row in [NEW, NEAR] {
        assert_eq!(judged(&fixture, row), ["unknown"], "{row}");
    }
}

/// Lines with a number each, changed at random, against the ranges that a list of changes gives.
#[test]
fn each_old_line_is_found_again() {
    let mut random = Random::new(34);
    for _ in 0..2_000 {
        let mut file = ChangedFile {
            path: Path::new("a.py").into(),
            old_path: None,
            status: ChangeStatus::Modified,
            added: Vec::new(),
            removed: Vec::new(),
        };
        let mut kept = Vec::new();
        let (mut old, mut new) = (1, 1);
        for _ in 0..random.below(30) {
            match random.below(4) {
                0 => {
                    file.removed.push(LineRange::one(old));
                    old += 1;
                }
                1 => {
                    file.added.push(LineRange::one(new));
                    new += 1;
                }
                _ => {
                    kept.push((old, new));
                    old += 1;
                    new += 1;
                }
            }
        }
        let edits = edits(&file);
        for &(before, now) in &kept {
            assert_eq!(line_now(&edits, before), now, "{file:?}");
        }
        let removed: u32 = edits.iter().map(|edit| edit.old.end - edit.old.start).sum();
        assert_eq!(removed as usize, file.removed.len());
        let is_new = |line: u32| edits.iter().any(|edit| edit.new.contains(&line));
        assert!(file.added.iter().all(|range| is_new(range.first)));
    }
}

#[test]
fn an_edit_of_the_original_does_not_hide_its_copy() {
    for language in LANGUAGES {
        let (one, two) = (function_in(language, "one"), function_in(language, "two"));
        let [a, z] = ["a", "z"].map(|name| format!("{name}.{}", language[1]));
        let edited = one.replace("rates[", "costs[");
        for (old, new) in [(&*a, &*z), (&*z, &*a)] {
            let files = [(old, &*edited), (new, &*two)];
            let fixture = project("touched", &[(old, &one)], &files);
            let found = judged(&fixture, NEW);
            assert!(
                matches!(&found[..], [text] if text.starts_with(new) && text.ends_with(" new")),
                "{new}: {found:?}"
            );
        }
    }
}

#[test]
fn an_edit_below_the_name_fits_the_other_copy() {
    for language in LANGUAGES {
        let (one, two) = (function_in(language, "one"), function_in(language, "two"));
        let [a, b] = ["a", "b"].map(|name| format!("{name}.{}", language[1]));
        let first = language[3];
        let guard = format!("{}{first}", first.replace("prices", "others"));
        let base = [(&*a, &*one), (&*b, &*two)];
        let guarded = one.replace(first, &guard);
        let line = if language[1] == "go" { 3 } else { 1 };
        let missed = format!("{b}:{line} new");
        let top = project("top", &base, &[(&a, &guarded)]);
        assert_eq!(judged(&top, LEFT), [&*missed]);
        // An edit elsewhere in the other copy does not repair it.
        let other = two.replace("100", "1000");
        let both_edited = project("other", &base, &[(&a, &guarded), (&b, &other)]);
        assert!(judged(&both_edited, LEFT).contains(&missed));
        let both = [(&*a, &*guarded), (&*b, &*two.replace(first, &guard))];
        assert_eq!(judged(&project("both", &base, &both), LEFT), ["clear"]);
    }
}

#[test]
fn a_damaged_file_hides_no_finding_in_another_one() {
    let (one, two) = (function("one"), function("two"));
    let fixed = two.replace("rates[number]", "rates.get(number)");
    let base = [("a.py", &*one), ("b.py", &*two), ("c.py", &*two)];
    let fixture = project("damaged", &base, &[("b.py", &fixed)]);
    std::fs::write(fixture.root().join("a.py"), b"x = '\xff\xfe'\n").unwrap();
    assert_eq!(judged(&fixture, LEFT), ["c.py:5 new", "a.py open"]);
}

#[test]
fn a_moved_copy_is_old_and_one_from_a_test_is_new() {
    let (one, two) = (function("one"), function("two"));
    let gone = |fixture: Fixture, file: &str| {
        std::fs::remove_file(fixture.root().join(file)).unwrap();
        fixture
    };
    let edited = two.replace("rates[number]", "rates.get(number)");
    let edited = edited.replace("prices.sort(", "prices.sort(key=abs, ");
    let base = [("a.py", &*one), ("b.py", &*two)];
    let moved = gone(project("moved", &base, &[("c.py", &edited)]), "b.py");
    assert_eq!(judged(&moved, NEAR), ["c.py:1 old"]);
    let tested = [("a.py", &*one), ("tests/test_b.py", &*two)];
    let own = gone(
        project("own", &tested, &[("c.py", &two)]),
        "tests/test_b.py",
    );
    for row in [NEW, NEAR] {
        assert_eq!(judged(&own, row), ["c.py:1 new"], "{row}");
    }
}

#[test]
fn what_is_no_copy_or_the_same_one_is_said_once_or_not() {
    let [one, two, three] = ["one", "two", "three"].map(function);
    // Two new functions repeat each other.
    let new = project(
        "two_new",
        &[("x.py", SHORT)],
        &[("a.py", &one), ("b.py", &two)],
    );
    for row in [NEW, NEAR] {
        assert_eq!(judged(&new, row), ["a.py:1 new"], "{row}");
    }
    // Git keeps the lines that the old text shares with a copy that replaces it.
    let shared = "def three(x):\n    for y in x:\n        if not found:\n            pass\n        rate = rates[number]\n";
    let base = [("a.py", &*one), ("c.py", shared)];
    let replaced = project("replaced", &base, &[("c.py", &three)]);
    assert_eq!(judged(&replaced, NEW), ["c.py:1 new"]);
    // One half of a copy is a run of equal lines, and the functions are not near.
    let half: Vec<&str> = three.lines().take(10).collect();
    let half = format!(
        "{}\n{}",
        half.join("\n"),
        "    call(1, [2], {3: 4})\n".repeat(12)
    );
    let halved = project("half", &[("a.py", &one)], &[("c.py", &half)]);
    assert_eq!(judged(&halved, NEW), ["c.py:1 new"]);
    assert_eq!(judged(&halved, NEAR), ["clear"]);
    // A table, and a copy of two long lines.
    let table = |name: &str| format!("def {name}(add):\n{}", "    add(1, \"one\")\n".repeat(16));
    let sum = "(a + b * 2 - a // 3 % b) | call(a, b)[0] & ~a ^ b << 2 >> a if not b else {a: b}";
    let long = |name: &str| {
        format!(
            "def {name}(a, b):\n    x = {sum}\n    return x, [a, *b], a < b <= x != 3 and b or [a]\n"
        )
    };
    for (name, text) in [
        ("table", &table as &dyn Fn(&str) -> String),
        ("long", &long),
    ] {
        let fixture = project(name, &[("a.py", &text("one"))], &[("b.py", &text("two"))]);
        assert_eq!(judged(&fixture, NEW), ["clear"], "{name}");
    }
}

#[test]
fn one_missed_copy_is_said_once_and_a_split_function_is_no_repair() {
    let [one, two, three] = ["one", "two", "three"].map(function);
    let repaired = |text: &str| text.replace("rates[number]", "rates.get(number)");
    let base = [("a.py", &*one), ("b.py", &*two), ("c.py", &*three)];
    let both = [("a.py", &*repaired(&one)), ("b.py", &*repaired(&two))];
    assert_eq!(judged(&project("once", &base, &both), LEFT), ["c.py:5 new"]);
    let rust = LANGUAGES[3];
    let (first, second) = (function_in(rust, "one"), function_in(rust, "two"));
    let line = "        let rate = rates[number];\n";
    let split = first.replace(line, &format!("}}\n}}\nfn rest() {{\n    {{\n{line}"));
    let old = [("a.rs", &*first), ("b.rs", &*second)];
    let fixture = project("split", &old, &[("a.rs", &split)]);
    assert_eq!(judged(&fixture, LEFT), ["clear"]);
}

/// Who edits one of two copies in a file sees the other one.
#[test]
fn a_copy_in_the_same_file_is_not_reported() {
    let [one, two] = ["one", "two"].map(function);
    let both = format!("{one}\n\n{two}");
    let now = both.replacen("rates[number]", "rates.get(number)", 1);
    let fixture = project("same_file", &[("a.py", &both)], &[("a.py", &now)]);
    assert_eq!(judged(&fixture, LEFT), ["clear"]);
}

/// The doubt about one function is not answered by the copy of the one before it.
#[test]
fn a_copy_beside_a_crowded_text_leaves_its_doubt() {
    let words = [
        "text", "rates", "prices", "line", "name", "found", "amount", "rate",
    ];
    let other = |number: usize| {
        let rename = |text: String, word: &str| text.replace(word, &format!("{word:.1}{number}"));
        words.into_iter().fold(function("one"), rename)
    };
    let both = |number: usize| format!("{}{}", other(number), other(number + 100));
    let base: Vec<_> = (0..40).map(|at| (format!("f{at}.py"), both(at))).collect();
    let base: Vec<_> = base.iter().map(|(file, text)| (&**file, &**text)).collect();
    let text = format!("{}{}", other(30), other(99)).replace("def one", "def two");
    let fixture = project("beside", &base, &[("f30a.py", &text)]);
    let found = judged(&fixture, NEAR);
    assert_eq!(found, ["f30a.py:1 new", "f30a.py open"]);
}

/// A block goes on from a function into lines that the tree reader did not understand.
#[test]
fn a_block_that_runs_into_an_unclear_function_leaves_a_gap() {
    let go = LANGUAGES[2];
    let broken = function_in(go, "two").replace("package shop\n", "");
    let broken = broken.replace("(text string", "((text string");
    let both = format!("{}{broken}", function_in(go, "one"));
    let other = both.replace("one(", "three(").replace("two(", "four(");
    let base = [("a.go", &*both)];
    let fixture = project("unclear", &base, &[("b.go", &other)]);
    for row in [NEW, NEAR] {
        let found = judged(&fixture, row);
        assert!(found.contains(&"a.go open".to_owned()), "{row}: {found:?}");
    }
}
