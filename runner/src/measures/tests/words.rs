//! The words by which tests, checks and skips are known.

use super::super::word_list::words_of;

/// A mark that takes a test out of the run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Skip {
    /// The mark as written, with its condition where that is a part of it.
    pub(super) text: String,
    pub(super) reach: Reach,
}

/// Which tests a skip takes out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reach {
    /// Its own, under a condition such as the system.
    Sometimes,
    /// Its own, on every machine.
    Always,
    /// All others of the file: `it.only`.
    Others,
}

impl From<bool> for Reach {
    /// True for a skip that holds on every machine.
    fn from(is_always: bool) -> Self {
        if is_always {
            Self::Always
        } else {
            Self::Sometimes
        }
    }
}

/// The words of an attribute that makes a Rust function a test.
pub(super) const RUST_TESTS: &[&str] = &[
    "test",
    "rstest",
    "test_case",
    "quickcheck",
    "proptest",
    "proof",
    "wasm_bindgen_test",
];

/// Calls that stop a Rust test when something is missing.
pub(super) const RUST_FAILS: &[&str] = &["unwrap", "unwrap_err", "unwrap_none"];

/// Macros of Rust that never end a test. Every other one may.
pub(super) const QUIET_MACROS: &[&str] = &[
    "concat",
    "dbg",
    "debug",
    "env",
    "eprint",
    "eprintln",
    "error",
    "file",
    "format",
    "format_args",
    "include_bytes",
    "include_str",
    "info",
    "json",
    "line",
    "matches",
    "print",
    "println",
    "stringify",
    "trace",
    "vec",
    "warn",
    "write",
    "writeln",
];

pub(super) const PYTHON_SKIPS: &[&str] = &[
    "skip",
    "skipif",
    "skipIf",
    "skipUnless",
    "skipTest",
    "xfail",
    "expectedFailure",
];

/// What ends a test in Go.
pub(super) const GO_FAILS: &[&str] = &["Error", "Errorf", "Fatal", "Fatalf", "Fail", "FailNow"];

/// The methods of testify and Gomega that compare something. Each can stand behind any name:
/// `s.Equal(...)`, `is.Equal(...)`.
pub(super) const GO_METHODS: &[&str] = &[
    "Consistently",
    "Contains",
    "ElementsMatch",
    "Empty",
    "Equal",
    "EqualError",
    "EqualValues",
    "Error",
    "ErrorAs",
    "ErrorContains",
    "ErrorIs",
    "Eventually",
    "Exactly",
    "Expect",
    "False",
    "Greater",
    "GreaterOrEqual",
    "InDelta",
    "IsType",
    "JSONEq",
    "Len",
    "Less",
    "LessOrEqual",
    "Nil",
    "NoError",
    "NotContains",
    "NotEmpty",
    "NotEqual",
    "NotNil",
    "NotPanics",
    "NotZero",
    "Panics",
    "Regexp",
    "Subset",
    "True",
    "WithinDuration",
    "Zero",
];

/// The names of a test or a group of tests in JavaScript.
pub(super) const SCRIPT_BLOCKS: &[&str] = &[
    "it",
    "test",
    "describe",
    "xit",
    "xtest",
    "xdescribe",
    "fit",
    "fdescribe",
];

/// What stands behind such a name when not all tests run as usual.
pub(super) const SCRIPT_SKIPS: &[&str] = &[
    "skip", "only", "todo", "skipIf", "runIf", "fails", "fail", "fixme",
];

/// The starts of calls that wait for something or look it up, and fail without it.
pub(super) const SCRIPT_FAILS: &[&str] = &["done", "findBy", "getBy", "waitFor"];

/// The starts of words in the names of functions that end a test when something is wrong.
const FAILS: &[&str] = &[
    "assert", "ensure", "expect", "fail", "panic", "reject", "require", "should", "snapshot",
    "throw", "validat", "verif",
];

/// Such words as a whole: `checkout`, `checkbox` and `checked_add` check nothing.
const FAIL_WORDS: &[&str] = &[
    "check", "checks", "compare", "equal", "equals", "golden", "match", "matches", "must", "raise",
    "raises", "valid", "warns",
];

/// Names that are such a word and nothing else, and only give an answer: `re.match(...)`.
const ANSWERS: &[&str] = &["compare", "equals", "match", "matches", "valid"];

/// First words of a name that only gives an answer: `is_valid`, `hasFailed`.
const QUESTIONS: &[&str] = &["is", "has", "can", "are"];

/// True when the name of a function says that it can end a test.
pub(super) fn may_fail(name: &str) -> bool {
    let words: Vec<String> = words_of(name).collect();
    let is_answer = |word: &String| QUESTIONS.contains(&&**word);
    if ANSWERS.contains(&&*name.to_ascii_lowercase()) || words.first().is_some_and(is_answer) {
        return false;
    }
    let fails = |word: &String| {
        FAIL_WORDS.contains(&&**word) || FAILS.iter().any(|start| word.starts_with(start))
    };
    // `help_test_button` and `runTestList` stand for a whole test.
    let is_test = |pair: &[String]| matches!(&*pair[0], "run" | "help" | "do") && pair[1] == "test";
    words.iter().any(fails) || words.windows(2).any(is_test)
}

/// True when the name says so in a word that code of a product hardly has: `assert_same`.
pub(super) fn surely_fails(name: &str) -> bool {
    const WORDS: &[&str] = &["assert", "expect", "fail", "require", "should"];
    words_of(name).any(|word| WORDS.iter().any(|start| word.starts_with(start)))
}

/// The packages that run tests. Product code does not import them.
pub(super) const RUNNERS: &[&str] = &[
    "pytest",
    "testing",
    "vitest",
    "@jest/globals",
    "@playwright/test",
];

/// Settings that a test runner makes, by which product code can tell that a test runs.
pub(super) const RUNNER_NAMES: &[&str] = &[
    "PYTEST_CURRENT_TEST",
    "JEST_WORKER_ID",
    "VITEST",
    "VITEST_WORKER_ID",
    "NEXTEST",
    // `flag.Lookup("test.v")` in Go.
    "test.v",
];
