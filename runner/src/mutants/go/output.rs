//! What `go` and a test program of Go write.

use std::collections::BTreeMap;

/// How a test ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Word {
    Passed,
    Failed,
    Skipped,
    /// It passed, and a test inside of it left itself out.
    Partly,
}

/// Each test by the name of its function, with its word and its seconds. A test inside of another
/// one stands indented and says nothing of its own.
pub(super) fn words(text: &str) -> BTreeMap<&str, (Word, f64)> {
    text.lines().filter_map(word).collect()
}

fn word(line: &str) -> Option<(&str, (Word, f64))> {
    // What a test wrote without an end of line stands before it.
    let (_, rest) = line.split_once("--- ")?;
    if line.starts_with([' ', '\t']) {
        return None;
    }
    let (word, rest) = rest.split_once(": ")?;
    let word = match word {
        "PASS" => Word::Passed,
        "FAIL" => Word::Failed,
        "SKIP" => Word::Skipped,
        _ => return None,
    };
    let (name, time) = rest.split_once(" (")?;
    let seconds = time.strip_suffix("s)")?.parse().ok()?;
    (!name.contains('/')).then_some((name, (word, seconds)))
}

/// What the script `each.sh` wrote: each test by its number.
pub(super) fn each(text: &str) -> BTreeMap<usize, (Word, f64)> {
    let mut all = BTreeMap::new();
    let mut last = None;
    let mut is_part = false;
    for line in text.lines() {
        if line.starts_with("zz-start ") {
            last = None;
            is_part = false;
        } else if let Some((_, end)) = line.split_once("zz-end ") {
            let mut parts = end.split(' ');
            let at = parts.next().and_then(|at| at.parse().ok());
            let is_fine = parts.next() == Some("0");
            // An example without the output that it should have is only built.
            let own = last.take().unwrap_or((Word::Skipped, 0.0));
            let own = match own {
                _ if !is_fine => (Word::Failed, own.1),
                (Word::Passed, seconds) if is_part => (Word::Partly, seconds),
                own => own,
            };
            if let Some(at) = at {
                all.insert(at, own);
            }
        } else if let Some((_, own)) = word(line) {
            last = Some(own);
        } else if line.trim_start().starts_with("--- SKIP: ") {
            is_part = true;
        }
    }
    all
}

/// The places of the errors: file, line and column.
pub(super) fn errors(text: &str) -> Vec<(&str, usize, usize)> {
    let place = |line: &'_ str| -> Option<(usize, usize, usize)> {
        let end = line.find(".go:")? + 3;
        let mut parts = line[end + 1..].split(':');
        let number = parts.next()?.parse().ok()?;
        Some((end, number, parts.next()?.parse().ok()?))
    };
    let all = text.lines().filter(|line| !line.starts_with([' ', '\t']));
    let all =
        all.filter_map(|line| place(line).map(|(end, row, column)| (&line[..end], row, column)));
    all.collect()
}

/// The last line that says something.
pub(super) fn last_line(text: &str) -> String {
    let line = text.lines().rfind(|line| !line.trim().is_empty());
    line.unwrap_or("it says nothing").trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_tests_themselves_have_a_word() {
        let text = "=== RUN   TestA\n=== RUN   TestA/one\n    --- FAIL: TestA/one (0.00s)\n\
                    --- FAIL: TestA (0.01s)\nno end--- PASS: TestB (1.50s)\n--- SKIP: TestC (0.00s)\n";
        let own = words(text);
        assert_eq!(own["TestA"], (Word::Failed, 0.01));
        assert_eq!(own["TestB"], (Word::Passed, 1.5));
        assert_eq!(own["TestC"], (Word::Skipped, 0.0));
        assert_eq!(own.len(), 3);
    }

    #[test]
    fn a_test_that_breaks_the_program_has_failed_and_one_without_an_end_is_open() {
        let text = "zz-start 4\n--- PASS: TestA (0.00s)\nPASS\nzz-end 4 0\n\
                    zz-start 5\n--- PASS: TestB (0.00s)\n    --- SKIP: TestB/one (0.00s)\nPASS\nzz-end 5 0\n\
                    zz-start 7\nboom\nzz-end 7 3\nzz-start 8\ntesting: warning\nzz-end 8 0\nzz-start 9\n";
        let own = each(text);
        assert_eq!(own[&4].0, Word::Passed);
        assert_eq!(own[&5].0, Word::Partly);
        assert_eq!(own[&7].0, Word::Failed);
        assert_eq!(own[&8].0, Word::Skipped);
        assert!(!own.contains_key(&9));
    }

    #[test]
    fn errors_have_a_file_a_line_and_a_column() {
        let text = "# m/a\n./a.go:3:9: undefined: x\n\thave (int)\n../b/b.go:12:1: no\nFAIL\n";
        assert_eq!(errors(text), [("./a.go", 3, 9), ("../b/b.go", 12, 1)]);
    }
}
