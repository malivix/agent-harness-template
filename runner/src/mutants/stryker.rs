//! TypeScript and JavaScript: Stryker, when the project has it. It has a switch of its own and knows
//! which test runs what, so there is nothing to build here.
//!
//! It gets the lines of our places and settings of our own, and its report is read back by line, kind
//! and text. What it changes beyond that is not told. It asks only the tests of one package, so the test
//! files that its report does not name are named here.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::Deserialize;
use serde_json::{Value, json};

use super::list::Numbered;
use super::sandbox::Localhost;
use super::shop::Shop;
use super::suite::{Stop, Test};
use super::trying::{Answer, SKIPPED, TOO_LONG, Tried, UNASKED};
use super::{MutantKind, MutantState, Refusal, Room, strays};
use crate::engine::answer::Reason;

mod others;

/// The endings of files that it tries and of tests that it asks.
pub(super) const ENDINGS: &[&str] = &["ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs"];

/// The adapters of Stryker that say which test runs what.
const RUNNERS: [&str; 4] = ["vitest", "jest", "mocha", "jasmine"];

/// Kinds of changes that are not ours. Without them the run is shorter.
const OTHERS: [&str; 11] = [
    "ArithmeticOperator",
    "ArrayDeclaration",
    "ArrowFunction",
    "AssignmentOperator",
    "MethodExpression",
    "ObjectLiteral",
    "OptionalChaining",
    "Regex",
    "StringLiteral",
    "UnaryOperator",
    "UpdateOperator",
];

/// What Stryker says when a test fails without a change. It ends then.
const RED: &str = "tests failed in the initial test run";

/// Which test files are asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Which {
    All,
    /// Those that load a changed file by its name.
    Near,
}

/// What tools keep in `node_modules` for themselves. The copy starts without it.
const WRITTEN: [&str; 4] = [".vite", ".vite-temp", ".cache", ".vitest-cache"];

/// The report in the form of `mutation-testing-elements`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Report {
    files: BTreeMap<String, File>,
    #[serde(default)]
    test_files: BTreeMap<String, TestFile>,
}

#[derive(Debug, Deserialize)]
struct File {
    mutants: Vec<Change>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Change {
    mutator_name: String,
    #[serde(default)]
    replacement: String,
    location: Location,
    status: String,
    #[serde(default)]
    killed_by: Vec<String>,
    #[serde(default)]
    covered_by: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct Location {
    start: Position,
}

#[derive(Debug, Deserialize)]
struct Position {
    line: u32,
}

#[derive(Debug, Deserialize)]
struct TestFile {
    tests: Vec<NamedTest>,
}

#[derive(Debug, Deserialize)]
struct NamedTest {
    id: String,
    name: String,
}

/// Runs Stryker for `places` in the copy with the `files` of the checkout.
///
/// # Errors
///
/// When it is not installed, does not end in time or writes no report.
pub(super) fn run(
    shop: &Shop<'_>,
    files: &BTreeSet<PathBuf>,
    places: &[&Numbered],
    (stop, until): (Stop, Instant),
) -> Result<Tried, Refusal> {
    let missing = || {
        Refusal::new(
            "Stryker is not installed",
            "add `@stryker-mutator/core` and its adapter for your test runner",
        )
    };
    let first = places.first().ok_or_else(missing)?;
    let mut above = first.path.ancestors().skip(1);
    let program = |folder: &Path| folder.join("node_modules/.bin/stryker");
    let folder = above.find(|own| program(&shop.tools.join(own)).exists());
    let folder = folder.ok_or_else(missing)?;
    let modules = shop.tools.join(folder).join("node_modules");
    let is_there = |name: &&&str| {
        let name = format!("@stryker-mutator/{name}-runner");
        modules.join(name).exists()
    };
    let runner = RUNNERS.iter().find(is_there).ok_or_else(missing)?;
    shop.room.copy(shop.checkout, files, &BTreeMap::new())?;
    let own = shop.room.tree().join(folder);
    let failed = |error: std::io::Error| Refusal::new(format!("Stryker cannot run: {error}"), "");
    for parent in folder.ancestors() {
        let packages = shop.tools.join(parent).join("node_modules");
        if packages.is_dir() {
            let copied = shop.room.tree().join(parent).join("node_modules");
            link_each(shop.room, &packages, &copied).map_err(failed)?;
        }
    }
    let output = shop.room.run().join("stryker.json");
    let config = shop.room.run().join("stryker.config.json");
    let mut command = shop.tool(program(&own));
    command.current_dir(&own).arg("run").arg(&config);
    let ask = |which: Which| {
        let settings = settings(&own, folder, places, (runner, stop, &output), which);
        let written = shop.room.put(&config, settings.to_string().as_bytes());
        written.map_err(failed)?;
        // Its parts and some runners talk over this computer. It writes its own copy of the copy.
        shop.set_localhost(Localhost::Open);
        let said = shop.test(&command, &[shop.room.tree()], until, |_| false);
        shop.set_localhost(Localhost::Closed);
        Ok(said)
    };
    let (mut text, mut status) = ask(Which::All)?;
    if text.contains(RED) {
        // One that does not load the changed files cannot stop the others. It is named below.
        (text, status) = ask(Which::Near)?;
    }
    if status == Err(Reason::Deadline) {
        let help = "`cargo xtask verify mutants --no-limit` waits for it";
        return Err(Refusal::new("Stryker took all the time", help));
    }
    let report = std::fs::read(&output).ok();
    let report = report.and_then(|bytes| serde_json::from_slice::<Report>(&bytes).ok());
    let report =
        report.ok_or_else(|| Refusal::new(why(&text), "make `npx stryker run` pass first"))?;
    let asked = report.test_files.keys().map(|file| folder.join(file));
    let others = others::of(shop.checkout, files, folder, &asked.collect());
    let names = others::names(shop.checkout, folder);
    let mut tried = read(&report, folder, places);
    tried.unasked = others.unasked;
    tried
        .unasked
        .extend(strays::strays(shop.checkout, files, ENDINGS, &names));
    tried.skipped = others.skipped;
    doubt(&mut tried);
    Ok(tried)
}

/// Takes the answers back that only all tests can give.
fn doubt(tried: &mut Tried) {
    let why = if !tried.unasked.is_empty() {
        UNASKED
    } else if !tried.skipped.is_empty() {
        SKIPPED
    } else {
        return;
    };
    for own in tried.answers.values_mut() {
        if [MutantState::Survived, MutantState::Unreached].contains(&own.state) {
            (own.state, own.why) = (MutantState::NotTried, Some(why));
        }
    }
}

/// Why Stryker wrote no report, from what it printed. It ends at the first failing test, and its last
/// line is only the version of Node.
fn why(text: &str) -> String {
    let mut lines = text.lines();
    let error = lines.find_map(|line| Some(line.split_once(" ERROR ")?.1));
    // The part of Stryker that speaks stands in color before the message.
    let error = error.map(|line| line.split_once("\u{1b}[39m").map_or(line, |(_, own)| own));
    if error.is_some_and(|own| own.contains(RED)) {
        // A name has one tab before it, and its message two.
        let names = lines
            .take_while(|line| line.is_empty() || line.starts_with('\t'))
            .filter_map(|line| line.strip_prefix('\t'))
            .filter(|line| !line.starts_with('\t'));
        let names: Vec<&str> = names.take(3).collect();
        return format!("these tests fail without a change: {}", names.join(", "));
    }
    let last = || text.lines().rfind(|line| !line.trim().is_empty());
    let line = error.or_else(last).unwrap_or("it says nothing");
    format!("Stryker wrote no report: {}", line.trim())
}

/// Makes the folder `own` with a link to each entry of `packages`. The folder itself is no link: tools
/// such as Vite write into it, and must not reach the checkout.
fn link_each(room: &Room, packages: &Path, own: &Path) -> std::io::Result<()> {
    room.folder_at(own)?;
    for entry in std::fs::read_dir(packages)? {
        let entry = entry?;
        let name = entry.file_name();
        if !WRITTEN.iter().any(|written| name == *written) {
            std::os::unix::fs::symlink(entry.path(), own.join(name))?;
        }
    }
    Ok(())
}

/// The settings of the project, as far as they are JSON, with ours in place of theirs.
fn settings(
    own: &Path,
    folder: &Path,
    places: &[&Numbered],
    (runner, stop, output): (&str, Stop, &Path),
    which: Which,
) -> Value {
    let names = ["stryker.config.json", "stryker.conf.json"];
    let mut texts = names
        .iter()
        .filter_map(|name| std::fs::read(own.join(name)).ok());
    let old = texts.find_map(|text| serde_json::from_slice::<Value>(&text).ok());
    let mut all = old.filter(Value::is_object).unwrap_or_else(|| json!({}));
    let lines: BTreeSet<(&Path, u32)> = places
        .iter()
        .filter_map(|place| Some((place.path.strip_prefix(folder).ok()?, place.place.line)))
        .collect();
    let lines = lines
        .iter()
        .map(|(path, line)| format!("{}:{line}-{line}", path.display()));
    let ours = json!({
        "mutate": lines.collect::<Vec<_>>(),
        "testRunner": runner,
        "coverageAnalysis": "perTest",
        "reporters": ["json"],
        "jsonReporter": { "fileName": output },
        "mutator": { "excludedMutations": OTHERS },
        "disableBail": stop == Stop::AtEnd,
        "checkers": [],
        "incremental": false,
        "thresholds": { "high": 80, "low": 60, "break": null },
    });
    let related = [("vitest", "related"), ("jest", "enableFindRelatedTests")];
    if let (Some(all), Some(ours)) = (all.as_object_mut(), ours.as_object()) {
        all.extend(ours.clone());
        for (name, setting) in related {
            let part = all.entry(name).or_insert_with(|| json!({}));
            if let Some(part) = part.as_object_mut() {
                part.insert(setting.to_owned(), Value::Bool(which == Which::Near));
            }
        }
    }
    all
}

/// The answers for our places.
fn read(report: &Report, folder: &Path, places: &[&Numbered]) -> Tried {
    let mut tried = Tried::default();
    let mut positions = BTreeMap::new();
    for (file, own) in &report.test_files {
        for test in &own.tests {
            positions.insert(&*test.id, tried.tests.len());
            tried.tests.push(Test {
                program: 0,
                name: if file.is_empty() {
                    test.name.clone()
                } else {
                    format!("{file}: {}", test.name)
                },
            });
        }
    }
    tried.asked = tried.tests.len();
    let at = |ids: &BTreeSet<&String>| -> Vec<usize> {
        let all = ids.iter().filter_map(|id| positions.get(id.as_str()));
        all.copied().collect()
    };
    for place in places {
        let path = place.path.strip_prefix(folder).unwrap_or(&place.path);
        let file = report.files.get(&*path.to_string_lossy());
        let changes = file.into_iter().flat_map(|file| &file.mutants);
        let own: Vec<&Change> = changes.filter(|own| own.is_at(place)).collect();
        let state = state_of(&own);
        let covered = own.iter().flat_map(|own| &own.covered_by).collect();
        let killed = own.iter().flat_map(|own| &own.killed_by).collect();
        tried.answers.insert(
            place.id,
            Answer {
                state,
                reached_by: at(&covered),
                noticed_by: at(&killed),
                why: match state {
                    MutantState::NotTried => Some("Stryker has no such change"),
                    MutantState::Slow => Some(TOO_LONG),
                    MutantState::Noticed
                    | MutantState::Survived
                    | MutantState::Unreached
                    | MutantState::Equal => None,
                },
                is_outside: false,
                infected: None,
            },
        );
    }
    tried
}

impl Change {
    /// True when it is the change that `place` means.
    fn is_at(&self, place: &Numbered) -> bool {
        let is_kind = match place.place.kind {
            MutantKind::Emptied => self.mutator_name == "BlockStatement",
            // It has no such change.
            MutantKind::LeftOutCall => false,
            // `true` and `false` together say the same as the opposite.
            MutantKind::TurnedCondition => {
                self.mutator_name == "ConditionalExpression"
                    && ["true", "false"].contains(&&*self.replacement)
            }
            MutantKind::AndOr => {
                self.mutator_name == "LogicalOperator" && is_same(&self.replacement, place)
            }
            MutantKind::Edge => {
                self.mutator_name == "EqualityOperator" && is_same(&self.replacement, place)
            }
        };
        is_kind && self.location.start.line == place.place.line
    }
}

fn is_same(text: &str, place: &Numbered) -> bool {
    let bare = |own: &str| own.replace(char::is_whitespace, "");
    bare(text) == bare(&place.place.now)
}

/// The answer of the `changes` that stand for one place.
fn state_of(changes: &[&Change]) -> MutantState {
    let has = |words: &[&str]| changes.iter().any(|own| words.contains(&&*own.status));
    if has(&["Killed", "RuntimeError"]) {
        MutantState::Noticed
    } else if has(&["Timeout"]) {
        MutantState::Slow
    } else if changes.is_empty() || has(&["CompileError", "Ignored", "Pending"]) {
        MutantState::NotTried
    } else if has(&["Survived"]) {
        MutantState::Survived
    } else if has(&["NoCoverage"]) {
        MutantState::Unreached
    } else {
        MutantState::NotTried
    }
}

#[cfg(test)]
mod tests;
