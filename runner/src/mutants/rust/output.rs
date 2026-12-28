//! What Cargo and the test programs of Rust print.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize;

/// One line of Cargo.
#[derive(Debug, Deserialize)]
struct Line {
    reason: String,
    package_id: Option<String>,
    executable: Option<PathBuf>,
    profile: Option<Profile>,
    target: Option<Goal>,
    message: Option<Message>,
}

#[derive(Debug, Deserialize)]
struct Profile {
    test: bool,
}

#[derive(Debug, Deserialize)]
struct Goal {
    src_path: PathBuf,
}

#[derive(Debug, Deserialize)]
struct Message {
    level: String,
    spans: Vec<Span>,
}

#[derive(Debug, Deserialize)]
struct Span {
    file_name: PathBuf,
    byte_start: usize,
    is_primary: bool,
}

/// What a build said.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Messages {
    /// Each program with tests: its package, its path and its first file.
    pub(super) programs: Vec<(String, PathBuf, PathBuf)>,
    /// Where the errors are: the file as the compiler names it, and the byte.
    pub(super) errors: Vec<(PathBuf, usize)>,
}

/// Reads the lines of `cargo --message-format=json`.
pub(super) fn messages(text: &str) -> Messages {
    let mut all = Messages::default();
    let lines = text.lines().filter(|line| line.starts_with('{'));
    for line in lines.filter_map(|line| serde_json::from_str::<Line>(line).ok()) {
        match line.reason.as_str() {
            "compiler-artifact" if line.profile.is_some_and(|own| own.test) => {
                let program = line.package_id.zip(line.executable).zip(line.target);
                all.programs
                    .extend(program.map(|((id, path), goal)| (id, path, goal.src_path)));
            }
            "compiler-message" => {
                let message = line.message.filter(|own| own.level == "error");
                let spans = message.into_iter().flat_map(|own| own.spans);
                let first = spans.filter(|own| own.is_primary);
                all.errors
                    .extend(first.map(|own| (own.file_name, own.byte_start)));
            }
            _ => {}
        }
    }
    all
}

/// The first error of an output in words.
pub(super) fn last_error(text: &str) -> String {
    let is_error = |line: &&str| line.starts_with("error");
    let mut lines = text.lines().filter(|line| !line.starts_with('{'));
    let first = lines.clone().find(is_error);
    let line = first.or_else(|| lines.rfind(|line| !line.trim().is_empty()));
    line.unwrap_or("it says nothing").trim().to_owned()
}

/// Each test that said something: its name, whether it passed, and its seconds. A test that is left
/// out has neither passed nor failed.
pub(super) fn results(text: &str) -> impl Iterator<Item = (&str, Option<bool>, f64)> {
    #[expect(
        clippy::unwrap_used,
        reason = "the pattern is fixed, and a test uses it"
    )]
    static LINE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"test (\S+)(?: - should panic)? \.\.\. (ok|FAILED|ignored)(?:[^<\n]*<([0-9.]+)s>)?",
        )
        .unwrap()
    });
    LINE.captures_iter(text).map(|own| {
        let part = |at: usize| own.get(at).map_or("", |own| own.as_str());
        let passed = match part(2) {
            "ok" => Some(true),
            "FAILED" => Some(false),
            _ => None,
        };
        (part(1), passed, part(3).parse().unwrap_or(0.0))
    })
}

/// True when the output at `path` names a test that failed.
pub(super) fn has_failed(path: &Path) -> bool {
    std::fs::read(path).is_ok_and(|text| {
        let text = String::from_utf8_lossy(&text);
        results(&text).any(|(_, passed, _)| passed == Some(false))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lines_of_tests_are_read() {
        let text = "\nrunning 4 tests\ntest a::b ... ok <0.012s>\n\
                    child said test a::c ... FAILED <1.500s>\n\
                    test a::d - should panic ... ok <0.001s>\ntest a::e ... ignored, slow\n";
        let own: Vec<_> = results(text).collect();
        assert_eq!(
            own,
            [
                ("a::b", Some(true), 0.012),
                ("a::c", Some(false), 1.5),
                ("a::d", Some(true), 0.001),
                ("a::e", None, 0.0)
            ]
        );
    }

    #[test]
    fn programs_and_places_of_errors_are_read() {
        let text = r#"{"reason":"compiler-artifact","package_id":"p#a@1","executable":"/x/a","target":{"src_path":"/s/a.rs"},"profile":{"test":true}}
{"reason":"compiler-artifact","package_id":"p#a@1","executable":"/x/b","profile":{"test":false}}
{"reason":"compiler-message","message":{"level":"warning","spans":[{"file_name":"w.rs","byte_start":1,"is_primary":true}]}}
{"reason":"compiler-message","message":{"level":"error","spans":[{"file_name":"a.rs","byte_start":7,"is_primary":true},{"file_name":"b.rs","byte_start":9,"is_primary":false}]}}
error: could not compile"#;
        let own = messages(text);
        let paths = ["/x/a", "/s/a.rs"].map(PathBuf::from);
        let [path, first] = paths;
        assert_eq!(own.programs, [("p#a@1".to_owned(), path, first)]);
        assert_eq!(own.errors, [(PathBuf::from("a.rs"), 7)]);
        assert_eq!(last_error(text), "error: could not compile");
    }
}
