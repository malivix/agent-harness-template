//! The test files of TypeScript that Stryker does not ask: those of other packages, those that its
//! runner does not load, and scripts that check something without a runner. And those with tests that are
//! marked as skipped.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use super::ENDINGS;
use crate::mutants::strays::{has_word, is_data, is_test};

/// What the report of Stryker does not tell.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Others {
    /// Each with the reason.
    pub(super) unasked: Vec<String>,
    /// The files with a test that is skipped.
    pub(super) skipped: Vec<String>,
}

/// The tests among `files` that can run the package in `folder`, beside the files `asked`.
pub(super) fn of(
    checkout: &Path,
    files: &BTreeSet<PathBuf>,
    folder: &Path,
    asked: &BTreeSet<PathBuf>,
) -> Others {
    let read = |file: &Path| std::fs::read_to_string(checkout.join(file)).unwrap_or_default();
    let users = users(checkout, files, folder);
    let mut own = Others::default();
    let is_code = |file: &&PathBuf| {
        let ending = file.extension().and_then(|ending| ending.to_str());
        ending.is_some_and(|ending| ENDINGS.contains(&ending))
    };
    let code = files.iter().filter(is_code).filter(|file| !is_data(file));
    let code: BTreeMap<&PathBuf, String> = code.map(|file| (file, read(file))).collect();
    let scripts = scripts(checkout, files);
    // A script of its own, and no help for the tests that load it.
    let is_script = |file: &Path, text: &str| {
        let stem = file.file_stem().unwrap_or_default().to_string_lossy();
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let is_started = is_test(file) || has_word(&scripts, &name);
        let is_loaded = |other: &String| {
            let ends = ["'", "\"", ".js", ".ts", ".mjs"];
            ends.iter()
                .any(|end| other.contains(&format!("/{stem}{end}")))
        };
        is_started && text.contains("assert") && !code.values().any(is_loaded)
    };
    for (&file, text) in &code {
        if asked.contains(file) {
            if is_skipping(text) {
                own.skipped.push(file.display().to_string());
            }
            continue;
        }
        // Another configuration of the runner can ask a file with any name.
        let is_one = if is_test(file) {
            has_test(text)
        } else {
            has_named_test(text)
        };
        if !is_one && !is_script(file, text) {
            continue;
        }
        let package = package_of(checkout, file);
        if uses(&package, text, folder, &users) {
            let why = if package == folder {
                "Stryker does not ask it"
            } else {
                "Stryker asks one package"
            };
            own.unasked.push(format!("{} ({why})", file.display()));
        }
    }
    // Some runners do not tell the files, so it is not known which of them were asked.
    let has_none = asked.iter().all(|file| file == folder);
    if has_none && own.unasked.is_empty() {
        own.unasked
            .push("the test files (Stryker does not name them)".to_owned());
    }
    own
}

/// All commands in the manifests.
fn scripts(checkout: &Path, files: &BTreeSet<PathBuf>) -> String {
    let manifests = files.iter().filter(|file| file.ends_with("package.json"));
    let mut all = String::new();
    for file in manifests {
        let own = manifest(checkout, file.parent().unwrap_or(Path::new("")));
        let own = own.get("scripts").and_then(Value::as_object);
        for command in own.into_iter().flat_map(serde_json::Map::values) {
            all.push_str(command.as_str().unwrap_or_default());
            all.push('\n');
        }
    }
    all
}

/// The names of the package in `folder`, and of the programs that it installs.
pub(super) fn names(checkout: &Path, folder: &Path) -> BTreeSet<String> {
    let manifest = manifest(checkout, folder);
    let programs = manifest.get("bin").and_then(Value::as_object);
    let programs = programs.into_iter().flat_map(|own| own.keys().cloned());
    let name = manifest.get("name").and_then(Value::as_str);
    programs.chain(name.map(str::to_owned)).collect()
}

fn manifest(checkout: &Path, folder: &Path) -> Value {
    let text = std::fs::read(checkout.join(folder).join("package.json"));
    let text = text.unwrap_or_default();
    serde_json::from_slice(&text).unwrap_or(Value::Null)
}

/// The packages that name the one in `folder` or another user as something they load, each with its
/// name. The one in `folder` is among them.
fn users(
    checkout: &Path,
    files: &BTreeSet<PathBuf>,
    folder: &Path,
) -> BTreeMap<PathBuf, Option<String>> {
    let manifests = files.iter().filter(|file| file.ends_with("package.json"));
    let manifests: BTreeMap<PathBuf, Value> = manifests
        .map(|file| {
            let own = file.parent().unwrap_or(Path::new(""));
            (own.to_path_buf(), manifest(checkout, own))
        })
        .collect();
    let name = |own: &Value| own.get("name").and_then(Value::as_str).map(str::to_owned);
    let mut users = BTreeMap::new();
    let first = manifests.get(folder).and_then(name);
    users.insert(folder.to_path_buf(), first);
    loop {
        let names: BTreeSet<String> = users.values().flatten().cloned().collect();
        let is_user = |own: &Value| {
            let kinds = [
                "dependencies",
                "devDependencies",
                "peerDependencies",
                "optionalDependencies",
            ];
            let all = kinds.iter().filter_map(|kind| own.get(kind)?.as_object());
            all.flat_map(serde_json::Map::keys)
                .any(|key| names.contains(key))
        };
        let new = manifests.iter();
        let new = new.filter(|(at, own)| !users.contains_key(*at) && is_user(own));
        let new: Vec<_> = new.map(|(at, own)| (at.clone(), name(own))).collect();
        if new.is_empty() {
            return users;
        }
        users.extend(new);
    }
}

/// True for a test in a `package` that is one of the `users`, or whose text names one or a path into it.
fn uses(
    package: &Path,
    text: &str,
    folder: &Path,
    users: &BTreeMap<PathBuf, Option<String>>,
) -> bool {
    let part = folder.file_name().map(|own| own.to_string_lossy());
    users.contains_key(package)
        || users.values().flatten().any(|name| has_word(text, name))
        || part.is_some_and(|part| text.contains(&format!("/{part}/")))
}

fn package_of(checkout: &Path, file: &Path) -> PathBuf {
    let mut above = file.ancestors().skip(1);
    let own = above.find(|own| checkout.join(own).join("package.json").is_file());
    own.unwrap_or(Path::new("")).to_path_buf()
}

fn has_test(text: &str) -> bool {
    #[expect(
        clippy::unwrap_used,
        reason = "the pattern is fixed, and a test uses it"
    )]
    static TEST: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?m)(?:^|[\s;{(])(?:it|test|describe|suite|specify)(?:\.\w+)*\s*[(`]").unwrap()
    });
    TEST.is_match(text)
}

/// True for a test with its name behind the bracket. Other code can have a function `test` or `it`.
fn has_named_test(text: &str) -> bool {
    #[expect(
        clippy::unwrap_used,
        reason = "the pattern is fixed, and a test uses it"
    )]
    static TEST: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?m)^\s*(?:it|test|describe|suite|specify)(?:\.\w+)*\s*\(\s*['"`]"#).unwrap()
    });
    TEST.is_match(text)
}

/// True when a test is marked so that the runner leaves it or the others out.
fn is_skipping(text: &str) -> bool {
    #[expect(
        clippy::unwrap_used,
        reason = "the pattern is fixed, and a test uses it"
    )]
    static SKIP: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"\b(?:x(?:it|test|describe|specify)\s*\(|(?:it|test|describe|suite|specify|context|ctx|this|t)(?:\.\w+)*\.(?:skip|only|skipIf|runIf)\b)",
        )
        .unwrap()
    });
    let is_code = |line: &str| !line.trim_start().starts_with("//");
    text.lines()
        .any(|line| is_code(line) && SKIP.is_match(line))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    #[test]
    fn a_test_that_can_run_the_package_and_was_not_asked_is_named() {
        let fixture = Fixture::new("mutants_stryker_others");
        let all = [
            ("package.json", "{\"private\":true}"),
            (
                "a/package.json",
                "{\"name\":\"@x/a\",\"bin\":{\"tool\":\"a.js\"}}",
            ),
            ("a/a.test.ts", "it('one', () => {});\n"),
            ("a/b.test.ts", "it.skip('one', () => {});\n"),
            ("a/late.spec.ts", "test('late', () => {});\n"),
            ("a/test/help.ts", "export const x = 1;\n"),
            (
                "b/package.json",
                "{\"name\":\"@x/b\",\"dependencies\":{\"@x/a\":\"*\"}}",
            ),
            ("b/b.test.ts", "describe('b', () => {});\n"),
            (
                "c/package.json",
                "{\"name\":\"@x/c\",\"devDependencies\":{\"@x/b\":\"*\"}}",
            ),
            ("c/c.test.ts", "test('c', () => {});\n"),
            ("d/package.json", "{\"name\":\"@x/d\"}"),
            ("d/d.test.ts", "test('d', () => {});\n"),
            (
                "e2e/all.test.ts",
                "import a from '../a/index';\ntest('all', () => {});\n",
            ),
        ];
        for (path, text) in all {
            fixture.write(path, text);
        }
        let files: BTreeSet<PathBuf> = all.iter().map(|(path, _)| PathBuf::from(path)).collect();
        let asked = BTreeSet::from(["a/a.test.ts".into(), "a/b.test.ts".into()]);
        let own = of(fixture.root(), &files, Path::new("a"), &asked);
        assert_eq!(
            own.unasked,
            [
                "a/late.spec.ts (Stryker does not ask it)",
                "b/b.test.ts (Stryker asks one package)",
                "c/c.test.ts (Stryker asks one package)",
                "e2e/all.test.ts (Stryker asks one package)",
            ]
        );
        assert_eq!(own.skipped, ["a/b.test.ts"]);
        let names = names(fixture.root(), Path::new("a"));
        assert_eq!(
            names,
            BTreeSet::from(["@x/a".to_owned(), "tool".to_owned()])
        );
        let none = of(
            fixture.root(),
            &files,
            Path::new("d"),
            &BTreeSet::from(["d".into()]),
        );
        assert_eq!(none.unasked.len(), 1);
    }

    #[test]
    fn a_test_that_only_another_command_runs_is_named() {
        let fixture = Fixture::new("mutants_stryker_scripts");
        let check = "import assert from 'node:assert';\nassert(1);\n";
        let all = [
            (
                "package.json",
                "{\"name\":\"a\",\"scripts\":{\"test\":\"node checks/start.ts\"}}",
            ),
            (
                "a.test.ts",
                "import { same } from './test/tool';\nit('one', () => {});\n",
            ),
            (
                "checks/deep.ts",
                "import { test } from 'vitest';\ntest('deep', () => {});\n",
            ),
            ("checks/start.ts", check),
            ("checks/idle.ts", check),
            ("test/plain.ts", check),
            ("test/tool.ts", "export const same = assert.equal;\n"),
            ("test/fixtures/x.ts", "test('data', () => {});\n"),
            (
                "src/word.ts",
                "export const is = own.test('a') || it(own);\n",
            ),
        ];
        for (path, text) in all {
            fixture.write(path, text);
        }
        let files: BTreeSet<PathBuf> = all.iter().map(|(path, _)| PathBuf::from(path)).collect();
        let asked = BTreeSet::from(["a.test.ts".into()]);
        let own = of(fixture.root(), &files, Path::new(""), &asked);
        let named = ["checks/deep.ts", "checks/start.ts", "test/plain.ts"];
        assert_eq!(
            own.unasked,
            named.map(|file| format!("{file} (Stryker does not ask it)"))
        );
    }

    #[test]
    fn marks_that_leave_a_test_out_are_known() {
        for text in [
            "xit('a', f)",
            "  describe.skip('a', f)",
            "test.only('a', f)",
            "it.concurrent.skipIf(x)('a', f)",
            "this.skip()",
        ] {
            assert!(is_skipping(text), "{text}");
        }
        for text in [
            "it('skip', f)",
            "list.skip(3)",
            "// it.skip('a')",
            "exit(1)",
        ] {
            assert!(!is_skipping(text), "{text}");
        }
    }
}
