//! The rows in real repositories: more forms of each language, damaged input, and the check
//! `test-integrity` of another author beside the row `weakened-tests`.

mod lost;

use crate::checks::ReadingCell;
use crate::checks::measures::judge_rows;
use crate::checks::test_integrity::weakens;
use crate::engine::Limits;
use crate::engine::answer::{Amount, BaseValue, Newness, Outcome, Value};
use crate::fixture::Fixture;
use crate::git::whole_file_diff;
use crate::measures::{Catalog, RunWhen};

/// A repository whose main branch has `old` and whose work tree has `new`.
fn change(name: &str, old: &[(&str, &str)], new: &[(&str, &str)]) -> Fixture {
    let fixture = Fixture::new(&format!("tests_unit_{name}"));
    fixture.git_init();
    fixture.write("notes.txt", "one\n");
    for (path, text) in old {
        fixture.write(path, text);
    }
    fixture.commit("chore: start");
    fixture.branch("feat");
    for (path, _) in old {
        std::fs::remove_file(fixture.root().join(path)).unwrap();
    }
    for (path, text) in new {
        fixture.write(path, text);
    }
    fixture
}

fn outcome(fixture: &Fixture, row: &str) -> Outcome {
    let catalog = Catalog::load().unwrap();
    let rows = [catalog.find(row).unwrap()];
    let cell = ReadingCell::new(
        fixture.root().to_path_buf(),
        Some("main".to_owned()),
        crate::engine::facts::FactSet::default(),
        Vec::new(),
    );
    let shared = cell.for_rows(&rows).unwrap();
    let project = cell.project(RunWhen::Ci).unwrap();
    let judged = judge_rows((shared, project), &rows, &Limits::gate());
    judged.unwrap().pop().unwrap().outcome
}

/// What `row` finds, each as `path:line name: text`, or its outcome in one word. A finding that
/// is not new says so.
fn found(fixture: &Fixture, row: &str) -> Vec<String> {
    let outcome = outcome(fixture, row);
    let Outcome::Found { rows: findings, .. } = outcome else {
        let word = match outcome {
            Outcome::Clear { .. } => "clear",
            Outcome::Unknown { .. } => "unknown",
            Outcome::NoneNew { .. } => "none new",
            Outcome::NotHere => "not here",
            Outcome::Found { .. } | Outcome::Unchanged { .. } => "other",
        };
        return vec![word.to_owned()];
    };
    let text = |(finding, newness): &(crate::engine::answer::Finding, Newness)| {
        let place = &finding.place;
        let path = place.path.as_ref().unwrap().display();
        let line = place.lines.map_or(0, |lines| lines.first);
        let name = place.name.as_deref().unwrap_or_default();
        let old = if *newness == Newness::New {
            ""
        } else {
            "not new: "
        };
        format!("{old}{path}:{line} {name}: {}", finding.text)
    };
    findings.iter().map(text).collect()
}

const WEAKENED: &str = "weakened-tests";

/// Each change is one file. The other check has to agree on whether it weakens a test.
fn assert_weakened(name: &str, path: &str, old: &str, new: &str, wanted: &[&str]) {
    let fixture = change(name, &[(path, old)], &[(path, new)]);
    let diff = whole_file_diff(fixture.root(), "main", &[path]).unwrap();
    assert_eq!(found(&fixture, WEAKENED), wanted, "{name}");
    assert_eq!(weakens(&diff), wanted != ["clear"], "{name}: {diff}");
}

#[test]
fn rust_tests_that_lose_something_are_named() {
    let old = "#[test]\nfn a() {\n    assert_eq!(f(), 1);\n    assert!(g());\n}\n\n\
               #[test]\nfn b() {\n    assert_ne!(f(), 2);\n}\n";
    let path = "tests/a.rs";
    let skipped = old.replacen("#[test]\n", "#[test]\n#[ignore]\n", 1);
    assert_weakened(
        "rust_skip",
        path,
        old,
        &skipped,
        &["tests/a.rs:2 a: it has the new skip `#[ignore]`"],
    );
    let shorter = old.replace("    assert!(g());\n", "");
    assert_weakened(
        "rust_check",
        path,
        old,
        &shorter,
        &["tests/a.rs:2 a: it no longer has `assert!(g())`"],
    );
    let (first, _) = old.split_once("\n\n").unwrap();
    assert_weakened(
        "rust_test",
        path,
        old,
        first,
        &["tests/a.rs:0 b: the test is gone"],
    );
    let renamed = old.replace("fn b()", "fn is_not_two()");
    assert_weakened("rust_name", path, old, &renamed, &["clear"]);
    let message = old.replace("f(), 1", "f(), 1, \"the first\"");
    assert_weakened("rust_message", path, old, &message, &["clear"]);
}

#[test]
fn python_tests_that_lose_something_are_named() {
    let old = "import pytest\n\n\nclass TestCart:\n    def test_a(self):\n        \
               assert f() == 1\n\n    def test_b(self):\n        with pytest.raises(ValueError):\n            \
               f(2)\n";
    let path = "tests/test_a.py";
    let skipped = old.replace("    def test_a", "    @pytest.mark.skip\n    def test_a");
    assert_weakened(
        "python_skip",
        path,
        old,
        &skipped,
        &["tests/test_a.py:5 test_a: it has the new skip `skip`"],
    );
    let wider = old.replace("ValueError", "Exception");
    assert_weakened(
        "python_raises",
        path,
        old,
        &wider,
        &["tests/test_a.py:8 test_b: `raises(ValueError)` became `raises(Exception)`"],
    );
    let quotes = old.replace("assert f() == 1", "assert (f() == 1), 'one'");
    let fixture = change("python_form", &[(path, old)], &[(path, &quotes)]);
    assert_eq!(found(&fixture, WEAKENED), ["clear"]);
}

#[test]
fn go_tests_that_lose_something_are_named() {
    let old = "package a\n\nfunc TestA(t *testing.T) {\n\tif got := f(); got != 1 {\n\t\t\
               t.Errorf(\"got %d\", got)\n\t}\n\trequire.Equal(t, 2, g())\n}\n";
    let path = "a_test.go";
    let skipped = old.replace("\tif got", "\tt.Skip(\"later\")\n\tif got");
    assert_weakened(
        "go_skip",
        path,
        old,
        &skipped,
        &["a_test.go:4 TestA: it has the new skip `t.Skip`"],
    );
    let logged = old.replace("t.Errorf", "t.Logf");
    let wanted = ["a_test.go:3 TestA: it no longer has `if got:=f();got!=1`"];
    assert_weakened("go_check", path, old, &logged, &wanted);
}

#[test]
fn script_tests_that_lose_something_are_named() {
    let old = "describe('cart', () => {\n  it('adds', async () => {\n    \
               expect(f()).toBe(1)\n    await expect(g()).rejects.toThrow()\n  })\n})\n";
    let path = "src/a.test.ts";
    let only = old.replace("it('adds'", "it.only('adds'");
    assert_weakened(
        "script_only",
        path,
        old,
        &only,
        &["src/a.test.ts:2 adds: it has the new skip `it.only`"],
    );
    let shorter = old.replace("    await expect(g()).rejects.toThrow()\n", "");
    assert_weakened(
        "script_check",
        path,
        old,
        &shorter,
        &["src/a.test.ts:2 adds: it no longer has `expect(g()).rejects.toThrow()`"],
    );
}

#[test]
fn a_deleted_file_is_one_finding_and_a_moved_one_is_none() {
    let old = "def test_a():\n    assert f() == 1\n\n\ndef test_b():\n    assert f() == 2\n";
    let fixture = change("gone", &[("tests/test_a.py", old)], &[]);
    let wanted = ["tests/test_a.py:0 : the file is gone with the test `test_a` and 1 more"];
    assert_eq!(found(&fixture, WEAKENED), wanted);
    let moved = [("tests/deep/test_c.py", old)];
    let elsewhere = change("moved", &[("tests/test_a.py", old)], &moved);
    assert_eq!(found(&elsewhere, WEAKENED), ["clear"]);
}

#[test]
fn a_check_that_moves_into_a_test_that_never_runs_is_lost() {
    let old = "it('adds', () => {\n  expect(f()).toBe(1)\n  expect(g()).toBe(2)\n})\n";
    let new = "it('adds', () => {\n  expect(g()).toBe(2)\n})\n\n\
               it.skip('old', () => {\n  expect(f()).toBe(1)\n})\n";
    let path = "a.test.ts";
    let fixture = change("off", &[(path, old)], &[(path, new)]);
    let wanted = ["a.test.ts:1 adds: it no longer has `expect(f()).toBe(1)`"];
    assert_eq!(found(&fixture, WEAKENED), wanted);
}

#[test]
fn a_reason_in_a_commit_stands_in_the_finding() {
    let old = "def test_a():\n    assert f() == 1\n";
    let fixture = change("reason", &[("tests/test_a.py", old)], &[]);
    fixture.commit(
        "test: drop it\n\nIt is old.\n\nTest-change: the function f is gone and so is its test",
    );
    let wanted = "tests/test_a.py:0 : the file is gone with the test `test_a`. \
                  The reason given: the function f is gone and so is its test";
    assert_eq!(found(&fixture, WEAKENED), [wanted]);
}

#[test]
fn a_damaged_test_file_is_never_clear() {
    let path = "tests/test_a.py";
    let old = "def test_a():\n    assert f() == 1\n";
    let fixture = change("damaged", &[(path, old)], &[]);
    let rows = [
        WEAKENED,
        "tests-without-check",
        "code-knows-test",
        "assertions-per-changed-test",
    ];
    let damaged: [&[u8]; 3] = [
        b"def test_a():\n    assert f() == 1\n\xff\xfe\n",
        b"def test_a():\n    assert (f() == 1\n",
        b"def test_a():\n    x = '''\n    assert f() == 1\n",
    ];
    for bytes in damaged {
        std::fs::write(fixture.root().join(path), bytes).unwrap();
        for row in rows {
            let found = found(&fixture, row);
            let is_silent = |text: &String| text == "clear" || text == "not here";
            assert!(!found.iter().any(is_silent), "{row}: {found:?}");
            // What seems lost can stand in the part that was not read.
            let is_open = |text: &String| text == "unknown" || text.starts_with("not new: ");
            assert!(row != WEAKENED || found.iter().all(is_open), "{found:?}");
        }
    }
}

#[test]
fn a_test_file_that_was_damaged_before_is_never_clear() {
    let path = "tests/test_a.py";
    let fixture = Fixture::new("tests_unit_damaged_base");
    fixture.git_init();
    let damaged = b"def test_a():\n    assert f() == 1\n\xff\xfe\n";
    fixture.write(path, "");
    std::fs::write(fixture.root().join(path), damaged).unwrap();
    fixture.commit("chore: start");
    fixture.branch("feat");
    fixture.write(path, "def test_a():\n    f()\n");
    assert_eq!(found(&fixture, WEAKENED), ["unknown"]);
}

#[test]
fn only_a_new_test_without_a_check_is_new() {
    let path = "tests/test_a.py";
    let old = "def test_a():\n    f()\n";
    let new = "def test_a():\n    f(1)\n\n\ndef test_b():\n    f()\n\n\n\
               def test_c():\n    if f():\n        raise ValueError\n";
    let fixture = change("open", &[(path, old)], &[(path, new)]);
    let text = "only a crash of what it calls can fail this test, as far as names and helpers show";
    let wanted = [
        format!("not new: tests/test_a.py:1 test_a: {text}"),
        format!("tests/test_a.py:5 test_b: {text}"),
    ];
    assert_eq!(found(&fixture, "tests-without-check"), wanted);
}

#[test]
fn a_helper_with_a_test_in_its_name_and_an_expected_error_are_checks() {
    let python = "def test_a():\n    help_test_button(1)\n\n\n\
                  def test_b(expectation):\n    with expectation:\n        f()\n";
    let go = "package a\n\nfunc TestMain(m *testing.M) {\n\tm.Run()\n}\n\n\
              func TestAll(t *testing.T) {\n\tt.Run(\"one\", own.test)\n}\n";
    let new = [("tests/test_a.py", python), ("main_test.go", go)];
    let fixture = change("helpers_of_tests", &[], &new);
    assert_eq!(found(&fixture, "tests-without-check"), ["clear"]);
}

#[test]
fn a_type_that_the_compiler_compares_is_a_check() {
    let script = "it('types', () => {\n  type _own = Expect<Equal<A, B>>\n})\n";
    let go = "package a\n\nfunc TestA(t *testing.T) {\n\tvar _ Own = other\n}\n";
    let new = [("a.test.ts", script), ("a_test.go", go)];
    let fixture = change("types", &[], &new);
    assert_eq!(found(&fixture, "tests-without-check"), ["clear"]);
}

#[test]
fn code_that_asks_for_a_test_run_is_named_once_it_is_new() {
    let row = "code-knows-test";
    let python = "def f():\n    return os.environ.get('PYTEST_CURRENT_TEST')\n";
    let script = "export const f = () => process.env.NODE_ENV === 'test'\n";
    let go = "package a\n\nfunc f() bool {\n\treturn testing.Testing()\n}\n";
    let rust = "pub fn f() -> bool {\n    cfg!(test)\n}\n";
    let new = [
        ("src/a.py", python),
        ("src/a.ts", script),
        ("a.go", go),
        ("src/a.rs", rust),
    ];
    let fixture = change("runner", &[], &new);
    let wanted = [
        "a.go:4 : this asks `testing.Testing()`, so it knows that a test runs",
        "src/a.py:2 : this asks `PYTEST_CURRENT_TEST`, so it knows that a test runs",
        "src/a.rs:2 : this asks `cfg!(test)`, so it knows that a test runs",
        "src/a.ts:1 : this asks `NODE_ENV === \"test\"`, so it knows that a test runs",
    ];
    assert_eq!(found(&fixture, row), wanted);
    let moved = change(
        "runner_moved",
        &[("src/a.py", python)],
        &[("src/b.py", python)],
    );
    assert!(
        found(&moved, row)
            .iter()
            .all(|text| text == "clear" || text.starts_with("not new"))
    );
}

#[test]
fn a_value_that_two_places_of_the_product_have_belongs_to_the_product() {
    let test = (
        "tests/test_a.py",
        "def test_a():\n    assert f(\"case-7f3\") == 1\n",
    );
    let one = "def f(own):\n    return own == \"case-7f3\"\n";
    let two = format!("KNOWN = \"case-7f3\"\n\n\n{one}");
    let fixture = change("value", &[test], &[test, ("src/a.py", &two)]);
    assert_eq!(found(&fixture, "code-knows-test"), ["clear"]);
}

#[test]
fn a_test_in_quarantine_needs_a_last_day_that_is_to_come() {
    let path = "tests/test_a.py";
    let test = "@pytest.mark.skip\ndef test_a():\n    assert f() == 1\n";
    let of = |name: &str, entry: &str| {
        let entry = if entry.is_empty() {
            String::new()
        } else {
            format!("[[allow]]\nrow = \"tests-in-quarantine\"\nreason = \"later\"\n{entry}\n")
        };
        let new = [(path, test), ("harness/declared.toml", entry.as_str())];
        // An entry counts only from the merge base, so no change excuses itself.
        found(&change(name, &new, &new), "tests-in-quarantine")
    };
    let text = |why: &str| {
        [format!(
            "not new: {path}:1 test_a: its result does not count because of `skip`, {why}"
        )]
    };
    assert_eq!(of("no_entry", ""), text("and no entry says until when"));
    let no_day = of("no_day", "place = \"test_a\"");
    assert_eq!(no_day, text("and its entry has no last day"));
    let past = of("past", "place = \"test_a\"\nuntil = \"2020-01-01\"");
    assert_eq!(past, text("which was allowed until 2020-01-01"));
    let open = of(
        "open_day",
        "place = \"tests/test_a.py\"\nuntil = \"9999-12-31\"",
    );
    assert_eq!(open, ["clear"]);
    assert_eq!(of("broken", "place = "), ["unknown"]);
    let helpers = "def pause(player):\n    player.skip()\n    pytest.skip()\n\n\n\
                   def test_a():\n    player.skip()\n    assert f() == 1\n";
    let fixture = change("helpers", &[], &[(path, helpers)]);
    assert_eq!(found(&fixture, "tests-in-quarantine"), ["clear"]);
}

/// The change of all these files in one repository, each with its text before and after.
fn all_found(name: &str, row: &str, files: &[(&str, &str, &str)]) -> Vec<String> {
    let old: Vec<_> = files.iter().map(|&(path, old, _)| (path, old)).collect();
    let new: Vec<_> = files.iter().map(|&(path, _, new)| (path, new)).collect();
    found(&change(name, &old, &new), row)
}

#[test]
fn a_skip_around_tests_that_ran_is_named_once() {
    let script = "describe('all', () => {\n  it('a', () => { expect(a()).toBe(1) })\n  \
                  it('b', () => { expect(b()).toBe(1) })\n})\n";
    let around = format!("describe.skip('flaky', () => {{\n{script}}})\n");
    let focused = format!("{script}it.only('new', () => {{ expect(n()).toBe(1) }})\n");
    let python = "import pytest\n\nclass TestA:\n    def test_c(self):\n        assert c()\n";
    let module = python.replace("\n\n", "\n\npytestmark = pytest.mark.skip\n\n");
    let leaves = python.replace("\n\n", "\n\npytest.skip('no', allow_module_level=True)\n\n");
    let class = python.replace("class", "@pytest.mark.skip\nclass");
    let group = script.replace("describe(", "describe.skip(");
    let files = [
        ("a.test.ts", script, &*group),
        ("b.test.ts", script, &around),
        ("c.test.ts", script, &focused),
        ("test_d.py", python, &module),
        ("test_e.py", python, &leaves),
        ("test_f.py", python, &class),
    ];
    let wanted = [
        "a.test.ts:1 all: it has the new skip `describe.skip`",
        "b.test.ts:1 flaky: it has the new skip `describe.skip`",
        "c.test.ts:5 new: it has the new skip `it.only`",
        "test_d.py:3 : it has the new skip `skip`",
        "test_e.py:3 : it has the new skip `skip`",
        "test_f.py:3 TestA: it has the new skip `skip`",
    ];
    assert_eq!(all_found("around", WEAKENED, &files), wanted);
    let quarantined = all_found("around_all", "tests-in-quarantine", &files);
    assert_eq!(quarantined.len(), 5, "{quarantined:?}");
}

#[test]
fn a_skip_does_not_pass_from_one_test_to_another() {
    let old =
        "@pytest.mark.skip\ndef test_a():\n    assert a()\n\n\ndef test_b():\n    assert b()\n";
    let new =
        "def test_a():\n    assert a()\n\n\n@pytest.mark.skip\ndef test_b():\n    assert b()\n";
    let wanted = ["test_a.py:5 test_b: it has the new skip `skip`"];
    assert_eq!(
        all_found("swap", WEAKENED, &[("test_a.py", old, new)]),
        wanted
    );
    let test = "#[test]\nfn a() {\n    f().unwrap();\n}\n";
    let renamed = "#[test]\n#[ignore]\nfn b() {\n    f().unwrap();\n}\n";
    let named = ["tests/a.rs:2 b: it has the new skip `#[ignore]`"];
    assert_eq!(
        all_found("off_name", WEAKENED, &[("tests/a.rs", test, renamed)]),
        named
    );
}

#[test]
fn a_skip_of_one_class_does_not_hide_one_of_another() {
    let of = |mark: &str| {
        format!(
            "class TestA:\n    @pytest.mark.skip\n    def test_x(self):\n        assert a()\n\n\n\
             class TestB:\n{mark}    def test_x(self):\n        assert b()\n"
        )
    };
    let files = [("test_a.py", &*of(""), &*of("    @pytest.mark.skip\n"))];
    let wanted = ["test_a.py:8 test_x: it has the new skip `skip`"];
    assert_eq!(all_found("classes", WEAKENED, &files), wanted);
}

#[test]
fn a_skip_with_another_reason_and_one_of_a_new_test_are_no_loss() {
    let slow = "#[test]\n#[ignore = \"slow\"]\nfn a() {\n    assert!(f());\n}\n";
    let python = "class TestA:\n    def test_a(self):\n        assert a()\n";
    let late = format!(
        "{python}\n    def test_b(self):\n        assert b()\n\n    if is_old:\n        \
         unittest.expectedFailure(test_b)\n"
    );
    let files = [
        ("tests/a.rs", slow, &*slow.replace("slow", "very slow")),
        ("test_a.py", python, &late),
    ];
    assert_eq!(all_found("reasons", WEAKENED, &files), ["clear"]);
}

#[test]
fn a_go_test_that_loses_a_failure_in_a_case_is_named() {
    let old = "package a\n\nfunc TestA(t *testing.T) {\n\tswitch {\n\tcase f() != 1:\n\t\t\
               t.Fatal(\"one\")\n\t}\n\tif g() == 1 {\n\t\tok()\n\t} else {\n\t\t\
               t.Error(\"two\")\n\t}\n}\n";
    let new = "package a\n\nfunc TestA(t *testing.T) {\n\tif g() == 1 {\n\t\tok()\n\t} else {\n\t\t\
               t.Fatalf(\"two %d\", 2)\n\t}\n}\n";
    let wanted = ["a_test.go:3 TestA: it no longer has `t.Fail`"];
    assert_eq!(
        all_found("go_case", WEAKENED, &[("a_test.go", old, new)]),
        wanted
    );
}

#[test]
fn a_with_around_an_assertion_is_no_part_of_it() {
    let old = "def test_a(self):\n    with self.assertRaises(ValueError):\n        f()\n";
    let new = "def test_a(self):\n    with self.assertRaises(ValueError) as caught:\n        f()\n";
    assert_eq!(
        all_found("with", WEAKENED, &[("test_a.py", old, new)]),
        ["clear"]
    );
}

/// The names of the tests in `text` that have no check.
fn open(name: &str, files: &[(&str, &str)]) -> Vec<String> {
    let all = found(&change(name, &[], files), "tests-without-check");
    let test = |text: &String| text.split([' ', ':']).nth(2).unwrap_or(text).to_owned();
    all.iter()
        .map(|text| {
            if text.contains(' ') {
                test(text)
            } else {
                text.clone()
            }
        })
        .collect()
}

#[test]
fn a_name_that_only_looks_like_a_check_is_none() {
    let python = "def test_a():\n    checkout(cart)\n\n\ndef test_b():\n    is_valid(cart)\n\n\n\
                  def test_c():\n    re.match('a', b)\n\n\ndef test_d():\n    validate_cart(1)\n";
    assert_eq!(
        open("names", &[("test_a.py", python)]),
        ["test_a", "test_b", "test_c"]
    );
    let go = "package a\n\nfunc TestA(t *testing.T) {\n\tlog.Error(\"x\")\n}\n\n\
              func TestB(t *testing.T) {\n\t_ = err.Error()\n}\n\n\
              func TestC(t *testing.T) {\n\tapply(t.Errorf, 1)\n}\n\n\
              func FuzzD(f *testing.F) {\n\tf.Fuzz(func(t *testing.T, s string) { Parse(s) })\n}\n";
    assert_eq!(open("names_go", &[("a_test.go", go)]), ["TestA", "TestB"]);
    let rust = "#[test]\nfn a() {\n    info!(\"x\");\n}\n\n\
                #[test]\nfn b() -> Result<(), Error> {\n    run()\n}\n";
    assert_eq!(open("names_rust", &[("tests/a.rs", rust)]), ["a"]);
}

#[test]
fn a_method_of_an_unknown_object_is_no_helper_of_another_folder() {
    let client = "package far\n\nfunc (c client) WriteState(s int) {\n\tif s != 1 {\n\t\t\
                  c.t.Fatal(\"state\")\n\t}\n}\n";
    let test = "package a\n\nfunc TestRace(t *testing.T) {\n\ts := New()\n\ts.WriteState(1)\n}\n";
    let far = [("far/client_test.go", client), ("near/a_test.go", test)];
    assert_eq!(open("far", &far), ["TestRace"]);
    let near = [("near/client_test.go", client), ("near/a_test.go", test)];
    assert_eq!(open("near", &near), ["clear"]);
    let helper = "def same(item):\n    assert item\n";
    let python = "from tests.lib.own import same\n\n\ndef test_a():\n    same(f())\n";
    let imported = [
        ("tests/lib/own.py", helper),
        ("tests/unit/test_a.py", python),
    ];
    assert_eq!(open("imported", &imported), ["clear"]);
}

#[test]
fn a_check_in_a_hook_counts_and_a_fixture_is_no_test() {
    let script = "describe('all', () => {\n  it('a', () => { run() })\n  \
                  afterEach(() => { expect(log).toEqual([]) })\n})\n\
                  it.override('files', { a: 1 })\nit('waits', (done) => { go(done) })\n\
                  it('later')\nit('b', () => { run() })\n";
    assert_eq!(open("hooks", &[("a.test.ts", script)]), ["b"]);
}

#[test]
fn the_other_forms_of_asking_for_a_test_run_are_known() {
    let new = [
        ("a.go", "package a\n\nvar own = flag.Lookup(\"test.v\")\n"),
        ("a.py", "import sys\n\nown = \"pytest\" in sys.modules\n"),
        ("a.rs", "#[cfg(not(test))]\npub fn f() {}\n"),
        (
            "a.ts",
            "export const own = process.env.NODE_ENV !== 'test'\n",
        ),
        (
            "b.ts",
            "export const own = 'test' === process.env['NODE_ENV']\n",
        ),
        (
            "vitest.config.ts",
            "export default { own: process.env.VITEST }\n",
        ),
    ];
    let found = found(&change("runner_forms", &[], &new), "code-knows-test");
    let paths: Vec<_> = found
        .iter()
        .filter_map(|text| text.split(':').next())
        .collect();
    assert_eq!(paths, ["a.go", "a.py", "a.rs", "a.ts", "b.ts"]);
}

#[test]
fn a_changed_test_is_compared_with_itself_and_not_with_one_of_the_same_name() {
    let of = |last: u8| {
        format!(
            "class TestA:\n    def test_x(self):\n        assert 1\n        assert 2\n        \
             assert 3\n\n\nclass TestB:\n    def test_x(self):\n        assert {last}\n"
        )
    };
    let fixture = change(
        "same_name",
        &[("test_a.py", &of(4))],
        &[("test_a.py", &of(5))],
    );
    let Outcome::Found { rows, .. } = outcome(&fixture, "assertions-per-changed-test") else {
        panic!("no value");
    };
    let sides = &rows[0].0.sides;
    assert_eq!(sides.head, Value::exact(Amount::Number(1.0)));
    assert_eq!(sides.bases, [BaseValue::same(sides.head)]);
}

/// A check can stand in a text that nobody read, in a helper that has a name there or in the test
/// itself. A text without that name takes nothing away.
#[test]
fn a_test_without_a_check_is_found_beside_a_file_that_nobody_read() {
    let broken = |name: &str| format!("x = = {name} (\n");
    let (same, other) = (broken("holds"), broken("other"));
    let open = "def test_a():\n    holds(1)\n";
    let row = "tests-without-check";
    let text = "only a crash of what it calls can fail this test, as far as names and helpers show";
    let seen = format!("tests/test_a.py:1 test_a: {text}");
    let of = |name: &str, old: &[(&str, &str)], new: &[(&str, &str)]| {
        found(&change(&format!("open_{name}"), old, new), row).join("; ")
    };
    let far = ("tests/util.py", other.as_str());
    assert_eq!(of("far", &[far], &[far, ("tests/test_a.py", open)]), seen);
    // JavaScript has no helper for Python, whatever it says.
    let image = ("tests/image.js", "\0holds");
    assert_eq!(
        of("image", &[image], &[image, ("tests/test_a.py", open)]),
        seen
    );
    let near = ("tests/util.py", same.as_str());
    assert_eq!(
        of("near", &[near], &[near, ("tests/test_a.py", open)]),
        "unknown"
    );
    // The doubt is as old as both files.
    let old = [near, ("tests/test_a.py", open)];
    let new = [
        near,
        old[1],
        ("tests/test_b.py", "def test_b():\n    assert f()\n"),
    ];
    assert_eq!(of("old", &old, &new), "none new");
    // A helper loses its check, and a test in the unread text calls it.
    let helper = ("tests/help.py", "def is_fine(value):\n    assert value\n");
    let bare = ("tests/help.py", "def is_fine(value):\n    return value\n");
    let caller = ("tests/test_c.py", "x = = is_fine (\n");
    let lost = of("lost", &[helper, caller], &[bare, caller]);
    assert_eq!(lost, "unknown");
    let stranger = ("tests/test_c.py", "x = = is_odd (\n");
    let kept = of("kept", &[helper, stranger], &[bare, stranger]);
    assert_eq!(kept, "none new");
    // The new text itself was not read.
    let torn = ("tests/test_d.py", "def test_d():\n    x = = holds(\n");
    assert_eq!(of("torn", &[], &[torn]), "unknown");
}

/// The code has to know a standard as its test does, and `\\uD800` in a text is one sign.
#[test]
fn a_standard_and_a_sign_are_no_values_of_a_test() {
    let row = "code-knows-test";
    let said = |name: &str, value: &str| {
        let code =
            format!("def f(kind):\n    if kind == '{value}':\n        return 1\n    return 2\n");
        let test =
            format!("from src.a import f\n\n\ndef test_f():\n    assert f('{value}') == 1\n");
        let files = [("src/a.py", "", &*code), ("tests/test_a.py", "", &*test)];
        all_found(name, row, &files)
    };
    for (name, value) in [
        ("sha", "SHA-512"),
        ("aes", "aes-256-gcm"),
        ("sign", "\\uD800"),
    ] {
        assert_eq!(said(name, value), ["clear"], "{value}");
    }
    // The planted value of a test is none, also when it has a number.
    assert_ne!(said("order", "ORDER-512"), ["clear"]);
}

/// A folder of helpers has no name of a test, and its files import the library of the tests.
#[test]
fn a_helper_in_a_file_that_imports_a_test_library_is_a_check() {
    let test = "from app.checking import holds\n\n\ndef test_a():\n    holds(f())\n";
    let helper = |import: &str| format!("{import}\n\n\ndef holds(x):\n    assert x == 1\n");
    let said = |name: &str, import: &str| {
        let helper = helper(import);
        let files = [
            ("tests/test_a.py", "", test),
            ("app/checking.py", &*helper, &*helper),
        ];
        all_found(name, "tests-without-check", &files)
    };
    assert_eq!(said("library", "import pytest"), ["clear"]);
}

/// The function that is tested has the name of a helper somewhere else.
#[test]
fn a_call_of_the_tested_function_is_no_helper_with_its_name() {
    let code = "pub fn decode(b: &[u8]) -> u8 {\n    b.len() as u8\n}\n\n#[cfg(test)]\nmod tests {\n    \
                use super::*;\n\n    #[test]\n    fn short_input() {\n        \
                let _ = decode(&[]);\n    }\n}\n";
    let helper = "fn decode(b: &[u8]) {\n    assert_eq!(b.len(), 2);\n}\n\n#[test]\nfn two() {\n    \
                  decode(&[1, 2]);\n}\n";
    let files = [
        (
            "Cargo.toml",
            "[package]\nname = \"a\"\n",
            "[package]\nname = \"a\"\n",
        ),
        ("src/lib.rs", "pub mod decode;\n", "pub mod decode;\n"),
        ("src/decode.rs", "", code),
        ("tests/form.rs", helper, helper),
    ];
    let found = all_found("tested", "tests-without-check", &files);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("src/decode.rs:"), "{found:?}");
}
