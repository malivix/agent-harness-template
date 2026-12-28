//! Finds tests that another tool runs: a script that starts the program, or tests in another language
//! that load it. The tests of the language itself cannot stand for them.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The endings of files that can be a test. Those of the language that is tried are left out.
const ENDINGS: [&str; 22] = [
    "sh", "bash", "zsh", "fish", "bats", "expect", "exp", "t", "ps1", "rb", "pl", "py", "js",
    "mjs", "cjs", "ts", "tsx", "go", "rs", "robot", "feature", "hurl",
];

/// Folders whose files are tests.
const FOLDERS: [&str; 8] = [
    "test",
    "tests",
    "spec",
    "specs",
    "e2e",
    "integration",
    "integration_tests",
    "acceptance",
];

/// Folders whose files a test only reads, or that are not of the project.
const DATA: [&str; 8] = [
    "fixtures",
    "fixture",
    "testdata",
    "snapshots",
    "node_modules",
    "vendor",
    "third_party",
    "target",
];

/// The parts of a name that make a file a test.
const MARKS: [&str; 4] = ["test", "tests", "spec", "specs"];

/// The endings of files whose lines are commands.
const SHELLS: [&str; 9] = [
    "sh", "bash", "zsh", "fish", "bats", "expect", "exp", "t", "ps1",
];

/// A script of tests is no larger.
const BYTES: u64 = 1 << 20;

/// The tests among `files` that name one of `names`, each with the reason why nobody asks them. `own`
/// are the endings of the language that is tried.
pub(super) fn strays(
    checkout: &Path,
    files: &BTreeSet<PathBuf>,
    own: &[&str],
    names: &BTreeSet<String>,
) -> Vec<String> {
    if names.is_empty() {
        return Vec::new();
    }
    let is_other = |file: &&PathBuf| {
        let ending = file.extension().and_then(|ending| ending.to_str());
        ending.is_some_and(|ending| ENDINGS.contains(&ending) && !own.contains(&ending))
    };
    let uses = |file: &&PathBuf| {
        let path = checkout.join(file);
        let is_small = path.metadata().is_ok_and(|meta| meta.len() <= BYTES);
        let text = is_small.then(|| std::fs::read(&path).ok()).flatten();
        let text = text.unwrap_or_default();
        let ending = file.extension().unwrap_or_default().to_string_lossy();
        names
            .iter()
            .any(|name| starts(&String::from_utf8_lossy(&text), name, &ending))
    };
    let all = files.iter().filter(is_other);
    let all = all.filter(|file| is_test(file)).filter(uses);
    all.map(|file| format!("{} (another tool runs it)", file.display()))
        .collect()
}

fn plain(text: &str) -> String {
    text.to_lowercase().replace('-', "_")
}

/// True when a folder around `file` has one of the `names`.
fn is_below(file: &Path, names: &[&str]) -> bool {
    let folder = file.parent().unwrap_or(file);
    let mut parts = folder.iter().map(|part| plain(&part.to_string_lossy()));
    parts.any(|own| names.contains(&&*own))
}

/// True for a file that a test only reads, or that is not of the project.
pub(super) fn is_data(file: &Path) -> bool {
    is_below(file, &DATA)
}

/// True for a file that looks like a test by its name or folder.
pub(super) fn is_test(file: &Path) -> bool {
    if is_data(file) {
        return false;
    }
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let name = plain(&name);
    let is_mark = |part: Option<&str>| part.is_some_and(|part| MARKS.contains(&part));
    let stem = name.rsplit_once('.').map_or(&*name, |(stem, _)| stem);
    let mut parts = stem.split(['.', '_']);
    // `test_a.py`, `a_test.go`, `a.spec.ts`
    is_below(file, &FOLDERS) || is_mark(parts.next()) || is_mark(parts.next_back())
}

/// True when a line of `text` that is no comment uses the program or module `name`. A script of a
/// shell names it as it is, and the others in quotes, in a path or where they load it.
pub(super) fn starts(text: &str, name: &str, ending: &str) -> bool {
    let is_script = SHELLS.contains(&ending);
    let mut lines = text.lines().map(str::trim_start);
    lines.any(|line| {
        let is_comment = line.starts_with('#') || line.starts_with("//");
        let loads = is_script || line.starts_with("import ") || line.starts_with("from ");
        let is_quoted = || {
            let ends = ['"', '\'', '/', '`', ' '];
            let mut places = line.match_indices(name);
            places.any(|(at, _)| {
                let before = line[..at].chars().next_back();
                let after = line[at + name.len()..].chars().next();
                before.is_some_and(|own| ends[..4].contains(&own))
                    && after.is_some_and(|own| ends.contains(&own))
            })
        };
        !is_comment && ((loads && has_word(line, name)) || is_quoted())
    })
}

/// True when `text` has `word` and no letter, digit, `_` or `-` beside it.
pub(super) fn has_word(text: &str, word: &str) -> bool {
    let is_inside = |char: char| char.is_alphanumeric() || char == '_' || char == '-';
    let mut places = text.match_indices(word);
    places.any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        !before.is_some_and(is_inside) && !after.is_some_and(is_inside)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    #[test]
    fn a_script_that_starts_the_program_is_a_test_that_nobody_asks() {
        let fixture = Fixture::new("mutants_strays");
        let all = [
            ("tests/cli.sh", "\"$BIN/tool\" --version\n"),
            ("tests/cli.rs", "tool"),
            ("tests/other.bats", "tool-box run; my_tool run\n"),
            ("tests/fixtures/x.sh", "tool"),
            ("scripts/build.sh", "tool"),
            ("ci/smoke-test.py", "run(['tool'])\n"),
            ("docs/a.md", "tool"),
            ("tools/run_test_of.py", "run(['tool'])\n"),
            (
                "tools/test_other.py",
                "# tool\nthe = 'words about a tool in a text'\n",
            ),
        ];
        for (path, text) in all {
            fixture.write(path, text);
        }
        let files: BTreeSet<PathBuf> = all.iter().map(|(path, _)| PathBuf::from(path)).collect();
        let of = |names: &[&str]| {
            let names = names.iter().map(|name| (*name).to_owned()).collect();
            strays(fixture.root(), &files, &["rs"], &names)
        };
        assert_eq!(
            of(&["tool"]),
            [
                "ci/smoke-test.py (another tool runs it)",
                "tests/cli.sh (another tool runs it)",
            ]
        );
        assert_eq!(of(&[]), [""; 0]);
    }
}
