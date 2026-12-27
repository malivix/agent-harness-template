//! What is new, and input that cannot be judged. The faults and look-alikes of the rows stand in
//! `fixtures/measures/marks/` and `fixtures/measures/handlers/`.

use std::fmt::Write as _;

use crate::checks::ReadingCell;
use crate::checks::measures::judge_rows;
use crate::counted::assert_linear;
use crate::engine::Limits;
use crate::engine::answer::{Newness, Outcome};
use crate::engine::facts::FactSet;
use crate::fixture::Fixture;
use crate::measures::{Catalog, Judged, RunWhen, UNITS};
use crate::parsers::facts::{Beside, Case};

const ROWS: [&str; 11] = [
    "swallowed-errors",
    "commented-code-and-stubs",
    "suppressed-warnings",
    "type-escapes",
    "lost-cause",
    "overbroad-handler",
    "unsafe-code",
    "unsafe-package",
    "literals-and-clumps",
    "atoms-of-confusion",
    "comment-noise",
];

fn judged(row: &str, case: &Case) -> Judged {
    let catalog = Catalog::load().unwrap();
    let row = catalog.find(row).unwrap();
    let unit = UNITS.iter().find(|entry| entry.unit.name() == row.unit);
    case.judge(row, unit.unwrap().unit, Beside::NOTHING)
        .unwrap()
}

/// The places and texts of what is new.
fn new(judged: &Judged) -> Vec<String> {
    let Outcome::Found { rows, .. } = &judged.outcome else {
        return Vec::new();
    };
    let new = rows.iter().filter(|(_, newness)| *newness == Newness::New);
    let text = new.map(|(finding, _)| {
        let path = finding.place.path.as_ref().unwrap().display();
        let line = finding.place.lines.unwrap().first;
        format!("{path}:{line} {}", finding.text)
    });
    text.collect()
}

type Files<'a> = &'a [(&'a str, &'a str)];

fn case(base: Option<Files<'_>>, files: Files<'_>) -> Case {
    let owned = |side: Files<'_>| {
        let all = side.iter();
        all.map(|(path, text)| ((*path).to_owned(), (*text).to_owned()))
            .collect()
    };
    Case {
        files: owned(files),
        base: base.map(owned),
        ..Case::default()
    }
}

const STUB: &str = "fn load() {\n    todo!()\n}\n";

#[test]
fn code_that_moved_is_old_and_a_second_copy_is_new() {
    let base: Files<'_> = &[("a.rs", STUB), ("b.rs", "fn size() {}\n")];
    let moved = case(Some(base), &[("a.rs", ""), ("b.rs", STUB)]);
    let stubs = "commented-code-and-stubs";
    assert_eq!(new(&judged(stubs, &moved)), [""; 0]);
    let copied = case(Some(base), &[("a.rs", STUB), ("b.rs", STUB)]);
    assert_eq!(
        new(&judged(stubs, &copied)),
        ["b.rs:2 not written yet: `todo!()`"]
    );
}

#[test]
fn the_same_thing_in_one_file_is_one_finding() {
    let text = format!("{STUB}{STUB}");
    let twice = case(
        Some(&[("a.rs", STUB)]),
        &[("a.rs", &format!("{text}{STUB}"))],
    );
    assert_eq!(
        new(&judged("commented-code-and-stubs", &twice)),
        ["a.rs:5 not written yet: `todo!()`, 2 times"]
    );
}

#[test]
fn without_a_merge_base_nothing_is_said() {
    for row in ROWS {
        let outcome = judged(row, &case(None, &[("a.rs", STUB)])).outcome;
        assert!(
            matches!(outcome, Outcome::Unknown { .. } | Outcome::NotHere),
            "{row}: {outcome:?}"
        );
    }
}

/// A file that the lexer gives up on holds everything or nothing.
#[test]
fn damaged_input_is_never_clear() {
    let files = [
        ("a.rs", "fn load() {\n    let a = \"todo!()"),
        ("a.py", "def load():\n    a = '''raise"),
        ("a.ts", "export function load() {\n  return `any ${"),
        ("a.go", "package app\n\nfunc load() {\n\ta := `panic"),
    ];
    for (path, text) in files {
        for row in ROWS {
            let outcome = judged(row, &case(Some(&[(path, "")]), &[(path, text)])).outcome;
            assert!(
                !matches!(outcome, Outcome::Clear { .. } | Outcome::Unchanged { .. }),
                "{row} on {path}: {outcome:?}"
            );
        }
    }
}

/// A file that the change left alone can hold the constant.
#[test]
fn a_constant_that_nobody_could_read_is_a_doubt() {
    let names = "HEADER = '''x-request-token";
    let base: Files<'_> = &[("names.py", names), ("a.py", "")];
    let of = |text: &str| {
        let change = case(Some(base), &[("names.py", names), ("a.py", text)]);
        judged("literals-and-clumps", &change).outcome
    };
    let outcome = of("load('x-request-token')\n");
    assert!(matches!(outcome, Outcome::Unknown { .. }), "{outcome:?}");
    // A text that does not stand there is no constant there.
    let other = of("load('x-another-token')\n");
    assert!(matches!(other, Outcome::Clear { .. }), "{other:?}");
}

#[test]
fn unsafe_code_is_unknown_until_a_crate_is_declared() {
    let base: Files<'_> = &[("src/a.rs", "fn load() {}\n")];
    let change = case(Some(base), &[("src/a.rs", "unsafe fn load() {}\n")]);
    let outcome = judged("unsafe-code", &change).outcome;
    assert!(matches!(outcome, Outcome::Unknown { .. }), "{outcome:?}");
}

/// What stands at one of two merge bases only is not surely new.
#[test]
fn each_of_two_merge_bases_counts() {
    let fixture = Fixture::new("marks_two_bases");
    fixture.git_init();
    fixture.write("a.rs", "fn size() {}\n");
    fixture.commit("chore: start");
    fixture.branch("feat");
    fixture.write("b.rs", STUB);
    fixture.commit("feat: add b");
    fixture.git(&["branch", "-q", "left"]);
    fixture.git(&["checkout", "-q", "main"]);
    fixture.write("c.rs", "fn other() {}\n");
    fixture.commit("feat: add c");
    fixture.git(&["branch", "-q", "right"]);
    fixture.git(&["merge", "-q", "-m", "chore: merge left", "left"]);
    fixture.git(&["checkout", "-q", "feat"]);
    fixture.git(&["merge", "-q", "-m", "chore: merge right", "right"]);
    fixture.write(
        "b.rs",
        &format!("{STUB}\nfn more() {{\n    unimplemented!()\n}}\n"),
    );
    let catalog = Catalog::load().unwrap();
    let rows = [catalog.find("commented-code-and-stubs").unwrap()];
    let root = fixture.root().to_path_buf();
    let cell = ReadingCell::new(
        root,
        Some("main".to_owned()),
        FactSet::default(),
        Vec::new(),
    );
    let input = (
        cell.for_rows(&rows).unwrap(),
        cell.project(RunWhen::Ci).unwrap(),
    );
    let judged = judge_rows(input, &rows, &Limits::gate()).unwrap().pop();
    let Outcome::Found { rows: found, .. } = judged.unwrap().outcome else {
        panic!("both stubs are found");
    };
    let bases: Vec<_> = found.iter().map(|(own, _)| own.at_base.len()).collect();
    assert_eq!(bases, [2, 2]);
    let is_new = |at: usize| found[at].1 == Newness::New;
    let todo = found
        .iter()
        .position(|(own, _)| own.text.contains("todo"))
        .unwrap();
    assert!(!is_new(todo) && is_new(1 - todo), "{found:?}");
}

/// Handlers inside of handlers, long chains and long comments.
#[test]
fn deep_and_long_code_stays_linear() {
    // Deeper code is not read at all.
    const DEPTH: usize = 25;
    let text = |size: usize| {
        let mut text = String::from("export function load() {\n");
        for _ in 0..size / DEPTH {
            text.push_str(&"try { a(); b(); c(); } catch { if (x) {\n".repeat(DEPTH));
            text.push_str("try { a(); } catch {}\n");
            text.push_str(&"} }\n".repeat(DEPTH));
        }
        for at in 0..size {
            writeln!(text, "// a = {at};\na && b;\ntry {{ a(); }} catch {{}}").unwrap();
        }
        for at in 0..size {
            writeln!(text, "// a = {at};").unwrap();
        }
        text + "}\n"
    };
    assert_linear(500, |size| {
        let change = case(Some(&[("a.ts", "")]), &[("a.ts", &text(size))]);
        for row in ["swallowed-errors", "commented-code-and-stubs"] {
            let outcome = judged(row, &change);
            assert!(!new(&outcome).is_empty(), "{row}: {outcome:.300?}");
        }
    });
}

/// Each code is new in a file of its own: the row, the path, the code and what the row says.
type Told<'a> = (&'a str, &'a str, &'a str, &'a [&'a str]);

#[track_caller]
fn tells(cases: &[Told<'_>]) {
    for (row, path, code, wanted) in cases {
        let found = new(&judged(row, &case(Some(&[(path, "")]), &[(path, code)])));
        assert_eq!(found, *wanted, "{row} on {code}");
    }
}

#[test]
fn a_handler_is_judged_by_its_own_words() {
    let row = "swallowed-errors";
    tells(&[
        // The comment is about the line that failed.
        (
            row,
            "a.ts",
            "try {\n  read(p); // the whole file\n} catch (e) {}\n",
            &["a.ts:3 an error that nobody sees: `catch (e) {}`"],
        ),
        (
            row,
            "a.rs",
            "fn a() {\n    b(); // the first of them\n    remove(p).ok();\n}\n",
            &["a.rs:3 an error that nobody sees: `remove(p).ok`"],
        ),
        // It writes a file and no message.
        (
            row,
            "a.rs",
            "fn a() {\n    fs::write(p, b).ok();\n}\n",
            &["a.rs:2 an error that nobody sees: `fs::write(p, b).ok`"],
        ),
        // A kind that says all does not cover the root beside it.
        (
            row,
            "a.py",
            "try:\n    read(p)\nexcept (Exception, KeyError):\n    pass\n",
            &["a.py:3 an error that nobody sees: `except (Exception, KeyError): pass`"],
        ),
        // A method has the name too.
        (
            row,
            "a.ts",
            "class A {\n  then(f) {}\n  catch(f) {}\n}\n",
            &[],
        ),
        // The call can be longer than the lines before it.
        (
            row,
            "a.go",
            &format!(
                "package a\n\nfunc a() (int, error) {{\n\tb, err := c([]int{{{}}})\n\tif err != nil {{\n\t\treturn 0, nil\n\t}}\n\treturn b, nil\n}}\n",
                "1, ".repeat(60)
            ),
            &["a.go:5 an error becomes a normal result: `err != nil { return 0, nil`"],
        ),
    ]);
}

#[test]
fn a_new_error_needs_the_cause_itself() {
    let row = "lost-cause";
    let long = format!(
        "try {{\n  a();\n}} catch (e) {{\n{}  throw new Error(\"no\");\n}}\n",
        "  b(1, 2);\n".repeat(80)
    );
    let body = |text: &str| format!("try {{\n  a();\n}} catch (e) {{\n  {text}\n}}\n");
    let lost = &["a.ts:5 a new error without its cause: `throw new Error(\"no\")`"][..];
    tells(&[
        (
            row,
            "a.ts",
            &body("if (e.code === 1) return;\n  throw new Error(\"no\");"),
            lost,
        ),
        (
            row,
            "a.ts",
            &body("const text = e.message;\n  throw new Error(text);"),
            &[],
        ),
        (
            row,
            "a.ts",
            &body("const { text } = parts(e);\n  throw new Error(`no: ${text}`);"),
            &[],
        ),
        (
            row,
            "a.ts",
            "try {\n  a();\n} catch ({ message }) {\n  throw new Error(message);\n}\n",
            &[],
        ),
        // One kind says what went wrong, and of two nobody learns which one it was.
        (
            row,
            "a.py",
            "try:\n    a()\nexcept KeyError:\n    raise No(\"b\") from None\n",
            &[],
        ),
        (
            row,
            "a.py",
            "try:\n    a()\nexcept (KeyError, ValueError):\n    raise No(\"b\") from None\n",
            &["a.py:4 a new error without its cause: `raise No(\"b\") from None`"],
        ),
        // The condition asks what the error is, and behind it nobody knows.
        (
            row,
            "a.ts",
            &body("if (e.code === 1) throw new Error(\"none\");\n  throw e;"),
            &[],
        ),
        (
            row,
            "a.ts",
            &body("if (e.code === 1) {\n    throw new Error(\"none\");\n  }"),
            &[],
        ),
        (
            row,
            "a.go",
            "package a\n\nfunc a() error {\n\tif err := b(); err != nil {\n\t\tif os.IsNotExist(err) {\n\t\t\treturn errors.New(\"none\")\n\t\t}\n\t\treturn errors.New(\"no\")\n\t}\n\treturn nil\n}\n",
            &["a.go:8 a new error without its cause: `errors.New(\"no\")`"],
        ),
        (
            row,
            "a.ts",
            &long,
            &["a.ts:84 a new error without its cause: `throw new Error(\"no\")`"],
        ),
        (
            row,
            "a.go",
            "package a\n\nfunc a() error {\n\tif err := b(); err != nil {\n\t\ttext := err.Error()\n\t\treturn errors.New(text)\n\t}\n\treturn nil\n}\n",
            &[],
        ),
    ]);
}

#[test]
fn a_wide_handler_must_tell_somebody() {
    let row = "overbroad-handler";
    let code =
        |text: &str| format!("try:\n    a()\nexcept Exception:\n    {text}\n    return None\n");
    let found = |text: &str| {
        format!("a.py:3 takes every error and tells nobody: `except Exception: {text} return None`")
    };
    // Parts of other words are no telling.
    tells(&[
        (row, "a.py", &code("catalog()"), &[&found("catalog()")]),
        (
            row,
            "a.py",
            &code("dialog.close()"),
            &[&found("dialog.close()")],
        ),
        (row, "a.py", &code("sys.stderr.write(b)"), &[]),
        (row, "a.py", &code("app_logger.info(b)"), &[]),
    ]);
    let long = code(&"b(1, 2)\n    ".repeat(90));
    let outcome = judged(row, &case(Some(&[("a.py", "")]), &[("a.py", &long)]));
    assert_eq!(new(&outcome).len(), 1, "{outcome:?}");
}

/// Reading each of many handlers inside of each other would take the square of the time.
#[test]
fn handlers_too_deep_to_read_are_a_doubt() {
    let deep = "try { a(); } catch (e) {\n".repeat(400) + &"}\n".repeat(400);
    let change = case(Some(&[("a.ts", "")]), &[("a.ts", &deep)]);
    let outcome = judged("lost-cause", &change).outcome;
    assert!(matches!(outcome, Outcome::Unknown { .. }), "{outcome:?}");
}

#[test]
fn a_mark_of_open_work_is_no_word_in_a_sentence() {
    let row = "commented-code-and-stubs";
    tells(&[
        (row, "a.ts", "throw new Error('Todo list is empty');\n", &[]),
        (
            row,
            "a.go",
            "package a\n\nfunc a() {\n\tpanic(\"todolist missing\")\n}\n",
            &[],
        ),
        (
            row,
            "a.go",
            "package a\n\nfunc a() {\n\tpanic(\"TODO\")\n}\n",
            &["a.go:4 not written yet: `panic(\"TODO\")`"],
        ),
        // A number is no issue.
        (
            row,
            "a.py",
            "# TODO: handle n-1\n",
            &["a.py:1 TODO without an issue: `TODO: handle n-1`"],
        ),
        (
            row,
            "a.py",
            "# TODO: support UTF-8\n",
            &["a.py:1 TODO without an issue: `TODO: support UTF-8`"],
        ),
        (
            row,
            "a.py",
            "# TODO: remove in 2024-05\n",
            &["a.py:1 TODO without an issue: `TODO: remove in 2024-05`"],
        ),
        (row, "a.py", "# TODO(ABC-123): remove\n", &[]),
        // Go shows how to use an item in the comment above it.
        (
            row,
            "a.go",
            "package a\n\n// Load reads it:\n//\n//\tb := New(1)\n//\tb.Do(1)\n//\tb.Close()\nfunc Load() {}\n",
            &[],
        ),
        (
            row,
            "a.go",
            "package a\n\n// b := New(1)\n// b.Do(1)\nfunc Load() {}\n",
            &["a.go:3 code in a comment: `b := New(1)`"],
        ),
    ]);
}

#[test]
fn an_escape_is_known_by_its_import_and_its_reason() {
    let row = "type-escapes";
    let safe = "// The number is below the length of\n// `a`.\n";
    let code = |note: &str| format!("fn a() {{\n{note}unsafe {{\n    a.get_unchecked(i)\n}}\n}}\n");
    tells(&[
        (
            row,
            "a.py",
            "from sqlalchemy import cast\nA = cast(B, C)\n",
            &[],
        ),
        (
            row,
            "a.py",
            "import typing as t\nA = t.cast(int, B)\n",
            &["a.py:2 cast"],
        ),
        (
            row,
            "a.py",
            "from typing import cast as c\nA = c(int, B)\n",
            &["a.py:2 cast"],
        ),
        (
            row,
            "a.py",
            "import typing\ndef a(b: typing.Any) -> int:\n    return 1\n",
            &["a.py:2 Any"],
        ),
        (row, "a.rs", &code(safe), &[]),
        (row, "a.rs", &code(""), &["a.rs:3 get_unchecked"]),
        // `any` is a value here, and `unknown` is not.
        (
            row,
            "a.ts",
            "import { any } from 'b';\nconst a = any(1) as unknown as C;\n",
            &["a.ts:2 as unknown as"],
        ),
    ]);
}

/// Two parameters of one type are the same two as before when somebody writes the type once.
#[test]
fn an_escape_of_go_has_the_name_of_its_field_or_parameter() {
    let of = |old: &str, now: &str| {
        let [old, now] = [old, now].map(|text| format!("package a\n\n{text}\n"));
        new(&judged(
            "type-escapes",
            &case(Some(&[("a.go", &old)]), &[("a.go", &now)]),
        ))
    };
    let old = "func Set(key any, value any) {}";
    assert_eq!(of(old, "func Set(key, value any) {}"), [""; 0]);
    let fields = "type Event struct {\n\tName string\n\tPayload any\n}";
    assert_eq!(of("", fields), ["a.go:5 Payload any"]);
    let table = "func Send(extra map[string]any) {}";
    assert_eq!(of("", table), ["a.go:3 extra map[string]any"]);
    assert_eq!(of("", "func send(extra map[string]any) {}"), [""; 0]);
}

/// Somebody who words an old mark better leaves no new work.
#[test]
fn a_mark_of_open_work_with_other_words_is_old() {
    let row = "commented-code-and-stubs";
    let of = |old: &str, now: &str| {
        new(&judged(
            row,
            &case(Some(&[("a.rs", old)]), &[("a.rs", now)]),
        ))
    };
    let old = "// FIXME: we udpate it\nfn a() {}\n";
    assert_eq!(of(old, "// FIXME: we update it\nfn a() {}\n"), [""; 0]);
    // A second one is new, and so is one of another kind.
    let two = of(
        old,
        "// FIXME: we update it\nfn a() {}\n// FIXME: b\nfn b() {}\n",
    );
    assert_eq!(two.len(), 1, "{two:?}");
    let kept = of(
        old,
        "// FIXME: we udpate it\nfn a() {}\n// FIXME: b\nfn b() {}\n",
    );
    assert_eq!(kept, ["a.rs:3 FIXME without an issue: `FIXME: b`"]);
    let other = of(old, "// TODO: update it\nfn a() {}\n");
    assert_eq!(other, ["a.rs:1 TODO without an issue: `TODO: update it`"]);
}

/// Whoever finishes one thing and leaves another open leaves new work.
#[test]
fn a_mark_of_other_open_work_is_new() {
    let of = |old: &str, now: &str| {
        let case = case(Some(&[("a.rs", old)]), &[("a.rs", now)]);
        new(&judged("commented-code-and-stubs", &case))
    };
    let old = "// TODO: read the settings of the user\nfn a() {}\n";
    let other = of(old, "// TODO: encrypt the password\nfn a() {}\n");
    assert_eq!(
        other,
        ["a.rs:1 TODO without an issue: `TODO: encrypt the password`"]
    );
    let same = "// TODO: read the settings of each user\nfn a() {}\n";
    assert_eq!(of(old, same), [""; 0]);
    // The mark alone says nothing, so words behind it are better words.
    assert_eq!(of("// TODO\nfn a() {}\n", same), [""; 0]);
}

/// A bare `return` gives the named result to the caller, and so the error in it.
#[test]
fn a_bare_return_with_a_named_error_tells_the_caller() {
    let go = |result: &str| {
        format!(
            "package a\n\nfunc read() {result} {{\n\tn, err := f()\n\tif err != nil {{\n\t\treturn\n\t}}\n\tg()\n\treturn\n}}\n"
        )
    };
    let row = "swallowed-errors";
    tells(&[(row, "a.go", &go("(n int, err error)"), &[])]);
    let all = case(
        Some(&[("a.go", "package a\n")]),
        &[("a.go", &go("(n int, other error)"))],
    );
    assert_eq!(new(&judged(row, &all)).len(), 1);
}

#[test]
fn a_stub_can_say_first_what_is_missing() {
    let row = "commented-code-and-stubs";
    let stub = |text: &str| format!("def a():\n    raise NotImplementedError(\"{text}\")\n");
    let said =
        |text: &str| format!("a.py:2 not written yet: `raise NotImplementedError(\"{text}\")`");
    let missing = "export is not implemented yet";
    let method = "export function a() {\n  throw new Error('Method not implemented.');\n}\n";
    tells(&[
        (row, "a.py", &stub(missing), &[&said(missing)]),
        (
            row,
            "a.py",
            &stub("Not implemented for it"),
            &[&said("Not implemented for it")],
        ),
        (
            row,
            "a.py",
            &stub("lists are not implemented for bytes"),
            &[],
        ),
        (
            row,
            "a.ts",
            method,
            &["a.ts:2 not written yet: `throw new Error('Method not implemented.')`"],
        ),
    ]);
}

#[test]
fn a_question_mark_of_rust_ends_no_condition() {
    let code = "fn a() {\n    if b && c()? || d {}\n}\n";
    let found = &["a.rs:2 `and` beside `or` without brackets"];
    tells(&[("atoms-of-confusion", "a.rs", code, found)]);
}

#[test]
fn a_sign_says_what_a_word_says() {
    let row = "comment-noise";
    let said = |text| format!("a.ts:2 the comment says what its line says: `{text}`");
    tells(&[
        (
            row,
            "a.ts",
            "let counter = 1;\n// increment counter\ncounter += 1;\n",
            &[&said("increment counter")],
        ),
        (
            row,
            "a.ts",
            "// load user\nloadUser(); // because of it\n",
            &["a.ts:1 the comment says what its line says: `load user`"],
        ),
        (
            row,
            "a.ts",
            "let counter = 1;\n// Reset the counter\ncounter += 1;\n",
            &[],
        ),
    ]);
}

#[test]
fn the_package_unsafe_of_go_has_other_names_too() {
    let row = "unsafe-package";
    tells(&[
        (
            row,
            "a.go",
            "package a\n\nimport u \"unsafe\"\n\nvar A = u.Sizeof(1)\n",
            &["a.go:5 u.Sizeof"],
        ),
        (
            row,
            "a.go",
            "package a\n\nimport . \"unsafe\"\n\nvar A = Sizeof(1)\n",
            &["a.go:3 . \"unsafe\""],
        ),
        (
            row,
            "a.go",
            "package a\n\nimport _ \"unsafe\"\n\n//go:linkname now time.now\nfunc now() int64\n",
            &["a.go:3 _ \"unsafe\""],
        ),
    ]);
}

/// The place of the constant is no use of it, whatever else changed in its file.
#[test]
fn a_constant_does_not_pay_for_a_new_copy_of_its_text() {
    let base: Files<'_> = &[
        ("names.ts", "const HEADER = 'x-request-token';\n"),
        ("a.ts", ""),
    ];
    let names = "const OTHER = 1;\nconst HEADER = 'x-request-token';\n";
    // Two forms of quotes hold one text.
    let change = case(
        Some(base),
        &[
            ("names.ts", names),
            ("a.ts", "read(\"x-request-token\");\n"),
        ],
    );
    let found = new(&judged("literals-and-clumps", &change));
    assert_eq!(
        found,
        ["a.ts:1 \"x-request-token\" is the constant HEADER in names.ts"]
    );
}

const RULES: &str = "version = 1\nlayers = [\"core\"]\n\n[crates.app]\nlayer = \"core\"\n\n[crates.fast]\nlayer = \"core\"\nunsafe = true\n";
const UNSAFE: &str = "pub fn a() {\n    unsafe { b() }\n}\n";
const FAST: &str = "[package]\nname = \"fast\"\n";

/// What is new for `row` in a repository. An empty text removes the file.
fn in_git(row: &str, name: &str, base: Files<'_>, files: Files<'_>) -> Vec<String> {
    let fixture = Fixture::new(&format!("marks_{name}"));
    fixture.git_init();
    fixture.write("harness/architecture.toml", RULES);
    fixture.write("Cargo.toml", "[package]\nname = \"app\"\n");
    for (path, text) in base {
        fixture.write(path, text);
    }
    fixture.commit("chore: start");
    fixture.branch("feat");
    for (path, text) in files {
        if text.is_empty() {
            std::fs::remove_file(fixture.root().join(path)).unwrap();
        } else {
            fixture.write(path, text);
        }
    }
    new(&of_repository(&fixture, row))
}

fn of_repository(fixture: &Fixture, row: &str) -> Judged {
    let catalog = Catalog::load().unwrap();
    let rows = [catalog.find(row).unwrap()];
    let root = fixture.root().to_path_buf();
    let cell = ReadingCell::new(
        root,
        Some("main".to_owned()),
        FactSet::default(),
        Vec::new(),
    );
    let input = (
        cell.for_rows(&rows).unwrap(),
        cell.project(RunWhen::Ci).unwrap(),
    );
    judge_rows(input, &rows, &Limits::gate())
        .unwrap()
        .pop()
        .unwrap()
}

#[test]
fn a_change_cannot_allow_its_own_unsafe_code() {
    let found = |name, base: Files<'_>, files: Files<'_>| in_git("unsafe-code", name, base, files);
    let wanted = ["src/a.rs:2 unsafe { b"];
    assert_eq!(
        found(
            "renamed",
            &[],
            &[("src/a.rs", UNSAFE), ("Cargo.toml", FAST)]
        ),
        wanted
    );
    // Its crate could hold it, and the new place cannot.
    let old: Files<'_> = &[("fast/Cargo.toml", FAST), ("fast/src/b.rs", UNSAFE)];
    let gone: Files<'_> = &[
        ("fast/Cargo.toml", ""),
        ("fast/src/b.rs", ""),
        ("src/a.rs", UNSAFE),
    ];
    assert_eq!(found("gone", old, gone), wanted);
    let inner: Files<'_> = &[("fast/Cargo.toml", FAST)];
    let damaged: Files<'_> = &[
        ("fast/in/Cargo.toml", "[package\n"),
        ("fast/in/src/a.rs", UNSAFE),
    ];
    assert_eq!(
        found("damaged", inner, damaged),
        ["fast/in/src/a.rs:2 unsafe { b"]
    );
    let attribute = "#[cfg_attr(unix, no_mangle)]\npub fn a() {}\n";
    assert_eq!(
        found("attribute", &[], &[("src/a.rs", attribute)]),
        ["src/a.rs:1 no_mangle)]"]
    );
    assert_eq!(
        found("allowed", inner, &[("fast/src/a.rs", UNSAFE)]),
        [""; 0]
    );
}

/// A file that a tool wrote has no finding, so what it had pays for nothing.
#[test]
fn a_generated_file_does_not_hide_a_new_escape() {
    let old: Files<'_> = &[("src/api.gen.ts", "export type A = any;\n")];
    let files: Files<'_> = &[
        (
            "src/api.gen.ts",
            "export type A = any;\nexport type B = 1;\n",
        ),
        ("src/a.ts", "export const a = b as any;\n"),
    ];
    assert_eq!(
        in_git("type-escapes", "generated", old, files),
        ["src/a.ts:1 any"]
    );
}

/// The comment of an item of Go starts with its name, and one in a function does not.
#[test]
fn a_go_comment_that_repeats_its_line_is_noise_only_in_a_function() {
    tells(&[
        (
            "comment-noise",
            "a.go",
            "package a\n\n// Close file\nfunc Close(file F) {}\n\ntype A struct {\n\t// Name string\n\tName string\n}\n",
            &[],
        ),
        (
            "comment-noise",
            "a.go",
            "package a\n\nfunc a() {\n\t// Close the file\n\tdefer file.Close()\n}\n",
            &["a.go:4 the comment says what its line says: `Close the file`"],
        ),
    ]);
}

/// Real projects have all of these, and nobody would change them.
#[test]
fn what_is_only_noise_is_not_said() {
    let go = |result: &str, code: &str| {
        format!(
            "package a\n\nfunc a() {result} {{\n{code}\n\tif err != nil {{\n\t\treturn 0, false\n\t}}\n\treturn 1, true\n}}\n"
        )
    };
    let wide = "try:\n    a()\nexcept Exception:  # noqa: BLE001\n    return None\n";
    let mapped = "fn a() -> fmt::Result {\n    b().map_err(|_| fmt::Error)\n}\n";
    tells(&[
        ("overbroad-handler", "a.py", wide, &[]),
        ("lost-cause", "a.rs", mapped, &[]),
        (
            "swallowed-errors",
            "a.rs",
            "fn a() {\n    writeln!(b, \"c\").ok();\n}\n",
            &[],
        ),
        (
            "swallowed-errors",
            "a.py",
            "try:\n    a()\nexcept KeyError:\n    pass\n",
            &[],
        ),
        // The caller learns that it failed.
        (
            "swallowed-errors",
            "a.go",
            &go("(int, bool)", "\t_, err := b()"),
            &[],
        ),
        // The result with a name carries the error out.
        (
            "swallowed-errors",
            "a.go",
            "package a\n\nfunc a() (b int, err error) {\n\tb, err = c()\n\tif err != nil {\n\t\treturn\n\t}\n\treturn\n}\n",
            &[],
        ),
        (
            "commented-code-and-stubs",
            "a.ts",
            "// It has two parts here:\n// a = 1\n// b = 2\n// and a third one\n// that follows later\n",
            &[],
        ),
        (
            "atoms-of-confusion",
            "a.ts",
            "const a = b ? 1 : c ? 2 : d ? 3 : 4;\n",
            &["a.ts:1 a ternary inside of a ternary"],
        ),
        (
            "comment-noise",
            "a.ts",
            "const a = [\n  // user names\n  'user names',\n];\n",
            &[],
        ),
        (
            "comment-noise",
            "a.ts",
            "// and more of it\n// load user\nloadUser();\n",
            &[],
        ),
        ("comment-noise", "a.ts", "// the user\nloadUser();\n", &[]),
        (
            "type-escapes",
            "a.ts",
            "import { any } from 'b';\nconst a = [any, any];\n",
            &[],
        ),
        (
            "type-escapes",
            "a.go",
            "package a\n\nfunc A(b, c any, d ...any) {}\n",
            &["a.go:3 b any", "a.go:3 c any"],
        ),
    ]);
}
