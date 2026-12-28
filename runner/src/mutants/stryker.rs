//! TypeScript and JavaScript: Stryker, when the project has it. It has a switch of its own and knows
//! which test runs what, so there is nothing to build here.
//!
//! It gets the lines of our places and settings of our own, and its report is read back by line, kind
//! and text. What it changes beyond that is not told.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::Deserialize;
use serde_json::{Value, json};

use super::list::Numbered;
use super::shop::Shop;
use super::suite::{Stop, Test};
use super::trying::{Answer, Tried};
use super::{MutantKind, MutantState, Refusal};
use crate::engine::answer::Reason;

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
            let link = shop.room.tree().join(parent).join("node_modules");
            std::os::unix::fs::symlink(packages, link).map_err(failed)?;
        }
    }
    let output = shop.room.run().join("stryker.json");
    let config = shop.room.run().join("stryker.config.json");
    let settings = settings(&own, folder, places, (runner, stop, &output));
    std::fs::write(&config, settings.to_string()).map_err(failed)?;
    let mut command = shop.tool(program(&own));
    command.current_dir(&own).arg("run").arg(&config);
    // It writes its own copy of the copy.
    let (text, status) = shop.test(&command, &[shop.room.tree()], until, |_| false);
    if status == Err(Reason::Deadline) {
        let help = "`cargo xtask verify mutants --no-limit` waits for it";
        return Err(Refusal::new("Stryker took all the time", help));
    }
    let report = std::fs::read(&output).ok();
    let report = report.and_then(|bytes| serde_json::from_slice::<Report>(&bytes).ok());
    let report = report.ok_or_else(|| {
        let line = text.lines().rfind(|line| !line.trim().is_empty());
        let why = line.unwrap_or("it says nothing").trim();
        Refusal::new(
            format!("Stryker wrote no report: {why}"),
            "make `npx stryker run` pass first",
        )
    })?;
    Ok(read(&report, folder, places))
}

/// The settings of the project, as far as they are JSON, with ours in place of theirs.
fn settings(
    own: &Path,
    folder: &Path,
    places: &[&Numbered],
    (runner, stop, output): (&str, Stop, &Path),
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
    if let (Some(all), Some(ours)) = (all.as_object_mut(), ours.as_object()) {
        all.extend(ours.clone());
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
                why: (state == MutantState::NotTried).then_some("Stryker has no such change"),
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
