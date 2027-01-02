//! Each text in `tests/data/tests` is the real output of a small project with failing tests. Only
//! its folder has another name, and `ci-*` has fewer lines of passing tests. Those of vitest are
//! written after the snapshots of its own tests.

use std::path::Path;

use super::*;
use crate::fixture::Fixture;
use crate::parsers::sample;

/// A repository with the files that the outputs name, so that places are found in it.
fn repository(output: &str) -> Fixture {
    let test = std::thread::current();
    let test = test.name().unwrap_or("main").rsplit("::").next().unwrap();
    let fixture = Fixture::new(&format!("evidence-{test}-{output}"));
    for file in [
        "src/lib.rs",
        "tests/test_calc.py",
        "test_crash.py",
        "test_slow.py",
        "calc/calc_test.go",
        "panics/p_test.go",
        "slow/s_test.go",
        "bad/bad_test.go",
        "src/calc.test.ts",
        "src/help.ts",
        "test/calc.test.js",
        "test/load.test.js",
        "help.js",
        "app/test_i.py",
    ] {
        fixture.write(file, "");
    }
    fixture.write("go.mod", "module example.com/demo\n");
    fixture
}

fn text_of(name: &str, root: &Path) -> String {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/tests");
    let text = std::fs::read_to_string(file.join(name)).unwrap();
    text.replace("<root>", &root.display().to_string())
}

/// What the readers find in the output `name`.
fn seen(name: &str) -> TestsSeen {
    let fixture = repository(name);
    let root = fixture.root();
    let text = text_of(name, root);
    read(
        &sample::output(1, text.as_bytes(), b""),
        &sample::context(root),
    )
}

/// The failed tests in the output `name`, one line each and sorted: tests run beside each other.
fn failed(name: &str) -> Vec<String> {
    let mut lines: Vec<String> = seen(name).failed.iter().map(FailedTest::line).collect();
    lines.sort();
    lines
}

const RUST: [&str; 7] = [
    "tests::adds (src/lib.rs:10): assertion `left == right` failed (left: -1, right: 3)",
    "tests::adds_with_words (src/lib.rs:11): assertion `left == right` failed \
     (left: -1, right: 3): one and two",
    "tests::is_positive (src/lib.rs:12): assertion failed: add(1, 2) > 0",
    "tests::multi (src/lib.rs:13): first line; second line",
    "tests::must_panic (src/lib.rs:15): it did not panic, but it should",
    "tests::must_say (src/lib.rs:16): it panicked with \"bang\", but should say \"boom\"",
    "tests::returns: Error: \"no such file\"",
];

#[test]
fn cargo_test_names_each_failed_test_with_its_place_and_reason() {
    assert_eq!(failed("cargo-test.txt"), RUST);
    let seen = seen("cargo-test.txt");
    assert_eq!((seen.total, seen.passed), (Some(8), 1));
    assert_eq!(seen.open, [""; 0]);
}

#[test]
fn nextest_names_each_failed_test_with_its_program() {
    let mut all: Vec<String> = RUST.iter().map(|line| format!("demo {line}")).collect();
    all.push("demo tests::aborts: signal 6 (SIGABRT) stopped it".to_owned());
    all.sort();
    assert_eq!(failed("nextest.txt"), all);
    // The output of a test that passed is not taken for a failure.
    assert_eq!(seen("nextest.txt").passed, 1);
}

#[test]
fn a_failed_doc_example_is_placed_in_its_source() {
    assert_eq!(
        failed("cargo-test-doc.txt"),
        [
            "src/lib.rs - add (line 3) (src/lib.rs:3): assertion `left == right` failed \
          (left: -1, right: 4)"
        ]
    );
}

#[test]
fn a_crash_of_a_rust_test_names_the_signal_and_the_test_when_the_output_does() {
    assert_eq!(
        failed("cargo-test-abort.txt"),
        [
            "signal 6 (SIGABRT) stopped a test program before 9 tests had a result; with \
          RUST_TEST_THREADS=1 the output names the test"
        ]
    );
    assert_eq!(
        failed("cargo-test-abort-one-thread.txt"),
        ["tests::aborts: signal 6 (SIGABRT) stopped its test program"]
    );
    let overflow = seen("cargo-test-overflow.txt");
    assert_eq!(
        overflow.failed.first().map(FailedTest::line).as_deref(),
        Some(
            "tests::overflows: it overflowed its stack, and signal 6 (SIGABRT) stopped its test \
             program"
        )
    );
}

#[test]
fn a_stopped_run_names_the_tests_that_never_ended_and_not_the_passed_ones() {
    for (name, open, failed) in [
        ("cargo-test-stopped.txt", "tests::never_ends", 7),
        ("cargo-test-stopped-one-thread.txt", "tests::never_ends", 6),
        ("nextest-stopped.txt", "demo tests::never_ends", 7),
        ("pytest-stopped.txt", "test_slow.py::test_slow", 1),
        ("unittest-stopped.txt", "test_slow.U.test_b_slow", 0),
        ("go-test-stopped.txt", "TestSlow", 1),
        (
            "ci-stopped.txt",
            "adapters::overlay::guarded::tests::\
             without_the_adapter_the_guard_removes_program_and_folder",
            9,
        ),
    ] {
        let seen = seen(name);
        assert_eq!(seen.open, [open], "{name}");
        assert_eq!(seen.failed.len(), failed, "{name}");
        assert!(!seen.failed.iter().any(|test| test.name == open), "{name}");
    }
}

#[test]
fn a_run_on_ci_has_its_reasons() {
    let all = failed("ci-failed.txt");
    assert_eq!(all.len(), 6);
    assert_eq!(
        all[2],
        "adapters::overlay::tests::a_fix_needs_a_test_that_fails_without_it \
         (src/adapters/overlay/tests.rs:118): assertion `left == right` failed \
         (left: [\"unknown: a part was not read\", \"unknown: a part was not read\"], \
         right: [\"clear\", \"clear\"])"
    );
    assert_eq!(
        seen("ci-failed.txt").build,
        BuildTime::Took(std::time::Duration::from_secs(87))
    );
}

const PYTEST: [&str; 7] = [
    "tests/test_calc.py::TestGroup::test_in_class (tests/test_calc.py:18): assert 'abc' in 'xyz'",
    "tests/test_calc.py::Unit::test_equal (tests/test_calc.py:25): -1 != 3",
    "tests/test_calc.py::Unit::test_error (tests/test_calc.py:27): ValueError: bad value",
    "tests/test_calc.py::test_add (tests/test_calc.py:5): assert -1 == 3, where -1 = add(1, 2)",
    "tests/test_calc.py::test_dict (tests/test_calc.py:14): assert {'age': 36, 'name': 'a'} == \
     {'age': 37, 'name': 'a'}, differs: {'age': 36} != {'age': 37}",
    "tests/test_calc.py::test_raises (tests/test_calc.py:11): KeyError: 'key'",
    "tests/test_calc.py::test_words (tests/test_calc.py:8): one and two: assert -1 == 3, where \
     -1 = add(1, 2)",
];

#[test]
fn pytest_gives_the_same_with_and_without_v() {
    for name in ["pytest.txt", "pytest-quiet.txt"] {
        assert_eq!(failed(name), PYTEST, "{name}");
        assert_eq!(
            (seen(name).total, seen(name).passed),
            (Some(9), 2),
            "{name}"
        );
    }
}

#[test]
fn a_crash_in_python_names_its_test() {
    assert_eq!(
        failed("pytest-crash.txt"),
        [
            "test_crash.py::test_bad",
            "test_crash.py::test_crash (test_crash.py:5): it stopped Python: Segmentation fault",
        ]
    );
}

#[test]
fn unittest_names_the_module_so_that_the_name_runs_the_test() {
    assert_eq!(
        failed("unittest.txt"),
        [
            "tests.test_calc.Unit.test_equal (tests/test_calc.py:25): -1 != 3",
            "tests.test_calc.Unit.test_error (tests/test_calc.py:27): ValueError: bad value",
        ]
    );
    assert_eq!(seen("unittest.txt").total, Some(3));
}

#[test]
fn go_leaves_out_a_test_that_failed_only_through_its_parts() {
    let tests = [
        "TestAdd (calc/calc_test.go:7): Add(1, 2) = -1, want 3",
        "TestNil (panics/p_test.go:7): panic: runtime error: invalid memory address or nil \
         pointer dereference (signal SIGSEGV)",
        "TestTable/one (calc/calc_test.go:14): got:  \"one\"; want: \"x\"",
        "TestTable/two_words (calc/calc_test.go:14): got:  \"two words\"; want: \"x\"",
    ];
    assert_eq!(failed("go-test-verbose.txt"), tests);
    let all = failed("go-test.txt");
    assert_eq!(
        all[0],
        "(bad/bad_test.go:5): package example.com/demo/bad does not build: undefined: \
         undefinedName"
    );
    assert_eq!(all[1..], tests);
}

#[test]
fn the_limit_of_go_itself_puts_the_endless_test_first() {
    let lines: Vec<String> = seen("go-test-limit.txt")
        .failed
        .iter()
        .map(FailedTest::line)
        .collect();
    assert_eq!(
        lines,
        [
            "TestSlow: it had not ended at the limit of 1s of `go test`",
            "TestBad (slow/s_test.go:8): bad",
        ]
    );
}

#[test]
fn vitest_keeps_the_progress_reason_when_a_summary_stops_at_the_name() {
    let text = " ❯ sum.test.ts (1 test | 1 failed) 4ms\n   × adds 3ms\n   → expected 5 to be 6\n\n FAIL  sum.test.ts > adds\n";
    let output = sample::output(1, text.as_bytes(), b"");
    let seen = read(&output, &sample::context(Path::new("/nonexistent")));
    assert_eq!(seen.failed.len(), 1);
    assert_eq!(seen.failed[0].cause.reason, "expected 5 to be 6");
}

#[test]
fn vitest_matches_each_summary_only_to_its_own_workspace_project() {
    let text = " ❯ |ui| sum.test.ts (1 test | 1 failed) 4ms\n   × adds 3ms\n   → ui error\n\
                ❯ |api| sum.test.ts (1 test | 1 failed) 4ms\n   × adds 2ms\n   → api error\n\n FAIL  |api| sum.test.ts > adds\nAssertionError: api detail\n";
    let output = sample::output(1, text.as_bytes(), b"");
    let seen = read(&output, &sample::context(Path::new("/nonexistent")));
    assert_eq!(seen.failed.len(), 2, "{seen:?}");
    assert_eq!(seen.failed[0].cause.reason, "api detail");
    assert_eq!(seen.failed[1].cause.reason, "ui error");
    assert_ne!(seen.failed[0].name, seen.failed[1].name);
}

#[test]
fn vitest_gives_tests_with_one_error_the_same_reason() {
    assert_eq!(
        failed("vitest.txt"),
        [
            "src/calc.test.ts > adds (src/calc.test.ts:5): expected 1 to be +0 // Object.is \
             equality",
            "src/calc.test.ts > also adds (src/calc.test.ts:5): expected 1 to be +0 // Object.is \
             equality",
            "src/calc.test.ts > group > has a name (src/calc.test.ts:12): expected { name: 'a' } \
             to deeply equal { name: 'b' }",
        ]
    );
    assert_eq!(seen("vitest.txt").total, Some(4));
    let stopped = failed("vitest-stopped.txt");
    assert_eq!(
        stopped[0],
        "src/calc.test.ts > adds: expected 1 to be +0 // Object.is equality"
    );
    assert_eq!(stopped.len(), 3);
}

#[test]
fn an_output_cut_at_any_place_is_read_and_a_passed_test_never_fails() {
    let files = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/tests");
    let root = Path::new("/nonexistent");
    for file in std::fs::read_dir(files).unwrap() {
        let name = file.unwrap().file_name().into_string().unwrap();
        let text = text_of(&name, root);
        for (end, _) in text.char_indices().step_by(97) {
            let cut = &text.as_bytes()[..end];
            let seen = read(&sample::output(1, cut, b""), &sample::context(root));
            let is_passed = |test: &String| test.ends_with("passes") || test.ends_with("test_ok");
            let mut failed = seen.failed.iter().map(|test| &test.name);
            assert!(!failed.any(is_passed), "{name} cut at {end}");
        }
    }
}

#[test]
fn text_of_other_programs_gives_nothing() {
    for text in [
        "",
        "error: no such file\nmake: *** [all] Error 1\n",
        "checked 3 files in 0.2s\n2 problems (1 error, 1 warning)\n",
        "src/a.ts:3:1: error TS1005: ';' expected.\n",
        "FAIL src/a.test.js\n  ● adds\n",
        "ok\n",
    ] {
        let context = sample::context(Path::new("/nonexistent"));
        let output = sample::output(1, text.as_bytes(), b"");
        assert!(findings(&output, &context, "QM-1").is_none(), "{text}");
    }
}

#[test]
fn a_passed_run_has_no_findings_even_when_it_prints_a_failure() {
    let context = sample::context(Path::new("/nonexistent"));
    let text = text_of("cargo-test.txt", context.root);
    let output = sample::output(0, text.as_bytes(), b"");
    assert!(findings(&output, &context, "QM-1").is_none());
}

#[test]
fn a_test_that_prints_the_output_of_another_runner_counts_once() {
    let inner = text_of("pytest.txt", Path::new("/nonexistent"));
    let text = format!(
        "running 1 test\ntest runs_python ... FAILED\n\nfailures:\n\n---- runs_python stdout \
         ----\n{inner}\nthread 'runs_python' (7) panicked at tests/a.rs:3:5:\nit failed\n\n\n\
         failures:\n    runs_python\n\ntest result: FAILED. 0 passed; 1 failed\n"
    );
    let context = sample::context(Path::new("/nonexistent"));
    let seen = read(&sample::output(101, text.as_bytes(), b""), &context);
    let lines: Vec<String> = seen.failed.iter().map(FailedTest::line).collect();
    assert_eq!(lines, ["runs_python (tests/a.rs:3): it failed"]);
}

#[test]
fn a_long_value_starts_at_its_difference() {
    let same = "x".repeat(500);
    let (one, other) = cause::values(&format!("{same}1"), &format!("{same}2"));
    assert!(one.starts_with("...x") && one.ends_with("x1"), "{one}");
    assert!(other.ends_with("x2") && other.len() < 60, "{other}");
}

/// The findings of the `JUnit` report `name`.
fn reported(name: &str, xml: &str) -> Vec<String> {
    let fixture = repository(name);
    fixture.write(
        "junit.xml",
        &xml.replace("<root>", &fixture.root().display().to_string()),
    );
    let spec = crate::config::gates::ParseSpec {
        report: Some("junit.xml".to_owned()),
        measure: Some("QM-38".to_owned()),
        ..crate::config::gates::ParseSpec::NONE
    };
    let context = ParseContext {
        spec: &spec,
        started: std::time::SystemTime::UNIX_EPOCH,
        ..sample::context(fixture.root())
    };
    let made = crate::parsers::generic::junit(&sample::output(1, b"", b""), &context).unwrap();
    let line = |one: &Finding| {
        let place = one.path.as_deref().map(|path| path.display().to_string());
        let line = one.line.unwrap_or(0);
        format!("{}:{line} {}", place.unwrap_or_default(), one.message)
    };
    made.findings.iter().map(line).collect()
}

#[test]
fn the_report_of_pytest_has_the_reasons_of_its_text() {
    let found = reported("pytest", &text_of("pytest.xml", Path::new("<root>")));
    assert_eq!(found.len(), 7);
    assert_eq!(
        found[0],
        "tests/test_calc.py:5 test tests.test_calc test_add failed: assert -1 == 3, where -1 = \
         add(1, 2)"
    );
    assert_eq!(
        found[6],
        "tests/test_calc.py:27 test tests.test_calc.Unit test_error failed: ValueError: bad value"
    );
}

#[test]
fn the_report_of_nextest_has_the_words_that_only_the_output_has() {
    let mut found = reported("nextest", &text_of("nextest.xml", Path::new("<root>")));
    found.sort();
    assert_eq!(
        found,
        [
            ":0 test demo tests::aborts failed: process aborted with signal 6 (SIGABRT)",
            ":0 test demo tests::returns failed: Error: \"no such file\"",
            "src/lib.rs:10 test demo tests::adds failed: assertion `left == right` failed \
             (left: -1, right: 3)",
            "src/lib.rs:11 test demo tests::adds_with_words failed: assertion `left == right` \
             failed (left: -1, right: 3): one and two",
            "src/lib.rs:12 test demo tests::is_positive failed: assertion failed: add(1, 2) > 0",
            "src/lib.rs:13 test demo tests::multi failed: first line; second line",
            "src/lib.rs:15 test demo tests::must_panic failed: it did not panic, but it should",
            "src/lib.rs:16 test demo tests::must_say failed: it panicked with \"bang\", but \
             should say \"boom\"",
        ]
    );
}

/// Written after the source of gotestsum, which puts the text of `go test -v` into a failure.
#[test]
fn the_report_of_gotestsum_has_the_log_and_the_panic() {
    let case = |package: &str, name: &str, text: &str| {
        format!(
            "<testcase classname=\"{package}\" name=\"{name}\" time=\"0.0\"><failure \
             message=\"Failed\" type=\"\">=== RUN   {name}\n{text}</failure></testcase>"
        )
    };
    let cases = [
        case(
            "example.com/demo/calc",
            "TestAdd",
            "    calc_test.go:7: got 3, want 4\n--- FAIL: TestAdd (0.00s)\n",
        ),
        case(
            "example.com/demo/calc",
            "TestTable",
            "--- FAIL: TestTable (0.00s)\n",
        ),
        case(
            "example.com/demo/panics",
            "TestNil",
            "--- FAIL: TestNil (0.00s)\npanic: no value [recovered]\n\tpanic: no value\n\n\
             goroutine 7 [running]:\nexample.com/demo/panics.TestNil(0x1)\n\t\
             <root>/panics/p_test.go:7 +0x10\n",
        ),
    ];
    let xml = format!(
        "<testsuites><testsuite>{}</testsuite></testsuites>",
        cases.concat()
    );
    let xml = xml.replace("<root>/panics", "panics");
    assert_eq!(
        reported("gotestsum", &xml),
        [
            "calc/calc_test.go:7 test example.com/demo/calc TestAdd failed: got 3, want 4",
            ":0 test example.com/demo/calc TestTable failed",
            "panics/p_test.go:7 test example.com/demo/panics TestNil failed: panic: no value",
        ]
    );
}

#[test]
fn the_report_of_vitest_has_the_place_in_the_test() {
    let xml = "<testsuites><testsuite><testcase classname=\"src/calc.test.ts\" name=\"adds\">\
               <failure message=\"expected 1 to be 2 // Object.is equality\" \
               type=\"AssertionError\">\nAssertionError: expected 1 to be 2 // Object.is equality\n\n\
               - Expected\n+ Received\n\n- 2\n+ 1\n\n ❯ src/calc.test.ts:5:13\n</failure>\
               </testcase></testsuite></testsuites>";
    assert_eq!(
        reported("vitest", xml),
        [
            "src/calc.test.ts:5 test src/calc.test.ts adds failed: expected 1 to be 2 // Object.is \
          equality"
        ]
    );
}

#[test]
fn a_crash_of_one_of_two_programs_names_its_own_test() {
    let text = "running 2 tests\ntest a ... ok\ntest b ... \nrunning 1 test\ntest c ... ok\n\n\
                test result: ok. 1 passed; 0 failed\nfailed: demo (signal: 11, SIGSEGV)\n";
    let context = sample::context(Path::new("/nonexistent"));
    let seen = read(&sample::output(1, text.as_bytes(), b""), &context);
    let lines: Vec<String> = seen.failed.iter().map(FailedTest::line).collect();
    assert_eq!(lines, ["b: signal 11 (SIGSEGV) stopped its test program"]);
    assert_eq!((seen.open, seen.passed), (Vec::new(), 2));
}

/// A step that only reports has no result when a signal ended its program, and that decides the
/// exit code of the run.
#[test]
fn a_program_that_a_signal_ended_has_failed_tests_and_no_result() {
    let context = sample::context(Path::new("/nonexistent"));
    let text = text_of("pytest-crash.txt", context.root);
    let output = ProgramOutput {
        status: None,
        signal: Some(11),
        ..sample::output(1, text.as_bytes(), b"")
    };
    let (found, _) = findings(&output, &context, "QM-1").unwrap();
    assert_eq!((found.examined, found.findings.len()), (0, 2));
}

/// The failed tests in `text`, one line each.
fn lines_of(fixture: &Fixture, text: &str) -> Vec<String> {
    let output = sample::output(1, text.as_bytes(), b"");
    let seen = read(&output, &sample::context(fixture.root()));
    seen.failed.iter().map(FailedTest::line).collect()
}

/// A test that starts another test runner prints what that one says.
#[test]
fn the_output_of_a_failed_rust_test_is_no_test_of_its_own() {
    let fixture = repository("inner");
    let text = "running 2 tests\ntest tests::outer ... FAILED\ntest tests::other ... FAILED\n\n\
                failures:\n\n---- tests::outer stdout ----\nrunning 5 tests\n\
                test liar ... FAILED\n\nfailures:\n\n---- fake::one stdout ----\n\nfailures:\n    \
                fake::one\n\ntest result: FAILED. 0 passed; 9 failed\n\n\
                thread 'tests::outer' (7) panicked at src/lib.rs:3:5:\nthe real reason\n\n\
                ---- tests::other stdout ----\n\nthread 'tests::other' (8) panicked at \
                src/lib.rs:9:5:\nother\n\n\nfailures:\n    tests::other\n    tests::outer\n\n\
                test result: FAILED. 0 passed; 2 failed; 0 ignored\n\n\
                running 1 test\ntest tests::next ... FAILED\n\nfailures:\n\n\
                ---- tests::next stdout ----\nError: \"last\"\n\nfailures:\n    tests::next\n\n\
                test result: FAILED. 0 passed; 1 failed\n";
    let wanted = [
        "tests::outer (src/lib.rs:3): the real reason",
        "tests::other (src/lib.rs:9): other",
        "tests::next: Error: \"last\"",
    ];
    assert_eq!(lines_of(&fixture, text), wanted);
    let output = sample::output(1, text.as_bytes(), b"");
    let seen = read(&output, &sample::context(fixture.root()));
    assert_eq!(seen.total, Some(3));
    // With `-q` no line names a test before its reason.
    let quiet = text
        .replace(
            "test tests::outer ... FAILED\ntest tests::other ... FAILED",
            "FF",
        )
        .replace("test tests::next ... FAILED", "F");
    let quiet = lines_of(&fixture, &quiet);
    assert!(quiet.iter().any(|line| line == wanted[1]), "{quiet:?}");
}

const NODE: [&str; 7] = [
    "adds (test/calc.test.js:4): Expected values to be strictly equal: 2 !== 3",
    "has the same shape (test/calc.test.js:7): Expected values to be strictly deep-equal \
     (actual: age: 36, expected: age: 37)",
    "rejects (test/calc.test.js:12): TypeError: no such user",
    "says why (test/calc.test.js:11): the sum is wrong",
    "test/load.test.js (test/load.test.js:1): Error: Cannot find module '<root>/test/gone.js'",
    "throws in a helper (test/calc.test.js:8): Error: not built yet",
    "too slow (test/calc.test.js:13): test timed out after 50ms",
];

#[test]
fn node_names_each_failed_test_with_its_place_and_reason() {
    for name in ["node-test.txt", "node-test-tap.txt"] {
        let fixture = repository(name);
        let root = fixture.root().display().to_string();
        let mut found = lines_of(&fixture, &text_of(name, fixture.root()));
        for line in &mut found {
            *line = line.replace(&root, "<root>");
            // The folder of this test decides how much of the rest is cut.
            line.truncate(line.find(" imported from ").unwrap_or(line.len()));
        }
        found.sort();
        let wanted = NODE.map(|line| match name {
            // TAP has the class of an error only for some of them.
            "node-test-tap.txt" => line.replace("): Error: not", "): not"),
            _ => line.to_owned(),
        });
        assert_eq!(found, wanted, "{name}");
        let text = text_of(name, fixture.root());
        let output = sample::output(1, text.as_bytes(), b"");
        let seen = read(&output, &sample::context(fixture.root()));
        assert_eq!((seen.total, seen.passed), (Some(9), 2), "{name}");
    }
}

#[test]
fn a_stopped_run_of_node_names_its_failed_tests_without_the_groups() {
    let names = [
        "adds",
        "has the same shape",
        "rejects",
        "says why",
        "throws in a helper",
        "too slow",
    ];
    assert_eq!(failed("node-test-stopped.txt"), names);
}

/// pytest imports a test file through other files. Those are not where the fault is.
#[test]
fn a_test_file_that_python_cannot_load_is_placed_in_itself() {
    let fixture = repository("load");
    let context = ParseContext {
        folder: &fixture.root().join("app"),
        ..sample::context(fixture.root())
    };
    let import = "Traceback:\n/usr/lib/python3.13/importlib/__init__.py:88: in import_module\n    \
                  return x\ntest_i.py:1: in <module>\n    import gone\n\
                  E   ModuleNotFoundError: No module named 'gone'";
    let cause = cause_in(&context, "", ("collection failure", import));
    let line = |found: Cause| {
        FailedTest {
            name: "test_i".to_owned(),
            cause: found,
        }
        .line()
    };
    assert_eq!(
        line(cause),
        "test_i (app/test_i.py:1): ModuleNotFoundError: No module named 'gone'"
    );
    let file = fixture.root().join("app/test_i.py");
    let syntax = format!(
        "../../lib/_pytest/python.py:507: in importtestmodule\n    x\n\
         E     File \"{}\", line 3\nE       def test_x(:\nE                  ^\n\
         E   SyntaxError: invalid syntax",
        file.display()
    );
    let unread = cause_in(&context, "", ("collection failure", &syntax));
    assert_eq!(
        line(unread),
        "test_i (app/test_i.py:3): SyntaxError: invalid syntax"
    );
}

/// A file can end without a word. The error of the file before it is not its reason.
#[test]
fn a_silent_file_of_node_does_not_get_the_error_of_another() {
    let fixture = repository("silent");
    let text = "Error: cannot load\n✖ test/load.test.js (30.5ms)\n✖ test/calc.test.js (31.5ms)\n\
                ℹ tests 2\nℹ pass 0\nℹ fail 2\n\n✖ failing tests:\n\n\
                test at test/load.test.js:1:1\n✖ test/load.test.js (30.5ms)\n  'test failed'\n\n\
                test at test/calc.test.js:1:1\n✖ test/calc.test.js (31.5ms)\n  'test failed'\n";
    let wanted = [
        "test/load.test.js (test/load.test.js:1): Error: cannot load",
        "test/calc.test.js (test/calc.test.js:1): test failed",
    ];
    assert_eq!(lines_of(&fixture, text), wanted);
}
