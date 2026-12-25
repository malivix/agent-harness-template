//! What a change made worse, for the end of a local `harness verify`.
//!
//! Each measure stands alone, with its level and threshold in `change_view/measures.toml`. There
//! is no total: a good part would hide a bad one. Nothing here changes the result of a run.
//! The readers know words and brackets, not the grammar, in Rust, Python, TypeScript, JavaScript
//! and Go.

mod dependencies;
mod escapes;
mod fixes;
mod source;

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use serde::Deserialize;

use super::duplicates::code::{Language, PATTERNS};
use super::duplicates::{self, Sides, is_compared, read, sides};
use super::test_integrity::proofs::words;
use super::{CheckContext, HarnessError};
use crate::git;
use crate::record::{Finding, StepRecord};
use crate::walk::path_text;

/// The rows that every project starts with.
const RULES: &str = include_str!("change_view/measures.toml");

/// A project's own rows.
const OWN: &str = "harness/measures.toml";

/// How many findings the view prints, and how many of one measure.
const SHOWN: usize = 8;
const SHOWN_EACH: usize = 3;

/// The most characters of one finding.
const WIDTH: usize = 200;

/// Words of a path that holds tests or what tests read.
#[rustfmt::skip]
const TESTS: &[&str] = &[
    "test", "tests", "testing", "testdata", "spec", "specs", "e2e", "fixture", "fixtures", "snap",
    "snapshot", "snapshots", "golden", "conftest", "testutil", "testutils", "vitest", "cypress",
];

/// Words of a path that holds pages or tools around the product.
#[rustfmt::skip]
const ASIDE: &[&str] = &[
    "docs", "documentation", "playground", "script", "scripts", "example", "examples", "config",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Level {
    Medium,
    Weak,
    Off,
}

/// One row of `measures.toml`.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    level: Level,
    over: usize,
}

/// One finding with its number: 1, or the size of the change.
#[derive(Debug)]
struct Found {
    measure: &'static str,
    text: String,
    count: usize,
}

impl Found {
    fn one(measure: &'static str, place: &str) -> Self {
        Self {
            measure,
            text: format!("{measure}: {place}"),
            count: 1,
        }
    }
}

/// A changed file with both versions.
struct Changed {
    path: String,
    language: Option<Language>,
    /// False for tests, pages, tools and `[duplicates] skip`.
    is_product: bool,
    text: Sides,
}

/// The findings of a change, medium first.
#[derive(Debug, Default)]
pub(crate) struct View {
    rows: Vec<(Level, &'static str, String)>,
    /// The project's name for the trailer `Test-change`.
    trailer: String,
}

impl View {
    /// Reads the change from `base` to the working tree. `records` holds what the steps of this
    /// run found.
    ///
    /// # Errors
    ///
    /// Returns the error of git, and [`HarnessError::Config`] for a wrong row in [`OWN`].
    pub(crate) fn read(
        ctx: &CheckContext<'_>,
        base: &str,
        records: &[StepRecord],
    ) -> Result<Self, HarnessError> {
        let rules = rules(git::show(ctx.root, base, OWN)?.as_deref())?;
        let files = changed_files(ctx, base)?;
        let commits = git::commits(ctx.root, base)?;
        let mut found = fixes::found(ctx, &commits, &files);
        found.extend(dependencies::found(ctx.root, &commits, &files)?);
        found.extend(escapes::found(&files));
        let checks = records.iter().flat_map(|record| &record.findings);
        found.extend(checks.filter_map(copied));
        found.push(changed_lines(&files, rules["changed lines"].over));
        let trailer = ctx.policy.commits.test_change_trailer.clone();
        Ok(Self {
            trailer,
            ..Self::new(&rules, found)
        })
    }

    fn new(rules: &BTreeMap<String, Rule>, found: Vec<Found>) -> Self {
        let mut rows = Vec::new();
        for one in found {
            let rule = rules[one.measure];
            if one.count > rule.over && rule.level != Level::Off {
                rows.push((rule.level, one.measure, one.text));
            }
        }
        rows.sort_by_key(|(level, ..)| *level);
        Self {
            rows,
            ..Self::default()
        }
    }

    /// True when the view has every finding of `record`.
    pub(crate) fn holds(&self, record: &StepRecord) -> bool {
        let is_held = |finding: &Finding| {
            copied(finding).is_some_and(|one| self.rows.iter().any(|(.., row)| *row == one.text))
        };
        !record.findings.is_empty() && record.findings.iter().all(is_held)
    }

    /// At most ten lines, none without a finding. `log` gets every finding when some are left out.
    pub(crate) fn lines(&self, log: &Path) -> Vec<String> {
        let line = |(level, measure, text): &(Level, &str, String), width: usize| {
            let (name, end) = if *level == Level::Medium {
                let place = reason_place(measure);
                ("medium", place.replace("Test-change", &self.trailer))
            } else {
                ("weak", String::new())
            };
            let text = format!("  {name:<6} {}", clean(text));
            let width = width.saturating_sub(end.len());
            text.chars().take(width).chain(end.chars()).collect()
        };
        let mut seen: HashMap<&str, usize> = HashMap::new();
        let mut shown: Vec<String> = Vec::new();
        for row in &self.rows {
            let count = seen.entry(row.1).or_default();
            *count += 1;
            if *count <= SHOWN_EACH && shown.len() < SHOWN {
                shown.push(line(row, WIDTH));
            }
        }
        if shown.is_empty() {
            return shown;
        }
        let more = self.rows.len() - shown.len();
        if more > 0 {
            let all: Vec<String> = self.rows.iter().map(|row| line(row, usize::MAX)).collect();
            shown.push(match std::fs::write(log, all.join("\n") + "\n") {
                Ok(()) => format!("  and {more} more: {}", log.display()),
                Err(error) => format!("  and {more} more, not written: {error}"),
            });
        }
        let title = "What this change made worse. Repair a medium one or give the reason:";
        let mut lines = vec![title.to_owned()];
        lines.append(&mut shown);
        lines
    }
}

/// Where a reason clears a finding of `measure`. The size of a change takes none.
fn reason_place(measure: &str) -> &'static str {
    match measure {
        "fix without a test" => " (reason: `Test-change: <why in 8 words>` in a commit)",
        "new dependency" => " (reason: its full name in the body of a commit to a manifest)",
        "new copy" => " (reason: `Duplicate-code: <file> <why in 8 words>` in a commit)",
        "changed lines" => "",
        _ => " (reason: three words in a comment on its line)",
    }
}

/// A line break in a file name could start a line that a CI worker runs as a command.
fn clean(text: &str) -> String {
    text.replace(char::is_control, "?")
}

/// The first line of an error, without control characters.
pub(crate) fn one_line(text: &str) -> String {
    clean(text.lines().next().unwrap_or_default())
}

/// The built-in rows, with those of the project in `own`.
fn rules(own: Option<&str>) -> Result<BTreeMap<String, Rule>, HarnessError> {
    let wrong = |message: String| HarnessError::Config {
        path: OWN.into(),
        line: None,
        message: format!("{message} (at the merge base)"),
    };
    let parse = |text: &str| {
        toml::from_str::<BTreeMap<String, Rule>>(text)
            .map_err(|error| wrong(error.message().to_owned()))
    };
    let mut rules = parse(RULES)?;
    for (name, rule) in parse(own.unwrap_or_default())? {
        let Some(row) = rules.get_mut(&name) else {
            return Err(wrong(format!("no measure has the name `{name}`")));
        };
        *row = rule;
    }
    Ok(rules)
}

/// A finding of the check for copies.
fn copied(finding: &Finding) -> Option<Found> {
    let path = finding.path.as_deref().map_or_default(path_text);
    let line = finding.line.map_or_default(|line| format!(":{line}"));
    let place = format!("{path}{line} {}", finding.message);
    (finding.qm == duplicates::QM).then(|| Found::one("new copy", &place))
}

fn changed_files(ctx: &CheckContext<'_>, base: &str) -> Result<Vec<Changed>, HarnessError> {
    let patterns = [PATTERNS, dependencies::PATTERNS].concat();
    let mut found = sides(&git::whole_file_diff(ctx.root, base, &patterns)?);
    let tracked = git::tracked_files(ctx.root)?;
    let untracked = ctx
        .changed_files
        .iter()
        .filter(|path| !tracked.contains(*path));
    for path in untracked {
        let is_read = Language::of(path).is_some() || dependencies::is_manifest(path);
        if let Some(bytes) = is_read.then(|| read(&ctx.root.join(path))).flatten() {
            let new = String::from_utf8_lossy(&bytes).into_owned();
            let added = vec![true; new.lines().count()];
            let (path, old) = (path.clone(), String::new());
            found.push(Sides {
                path,
                old,
                new,
                added,
            });
        }
    }
    let changed = found.into_iter().map(|text| {
        let path = path_text(&text.path);
        let is_product = is_compared(&text.path, &ctx.policy.duplicates)
            && !has_word(&text.path, TESTS)
            && !has_word(&text.path, ASIDE)
            && !path.starts_with('.');
        Changed {
            language: Language::of(&text.path),
            path,
            is_product,
            text,
        }
    });
    Ok(changed.collect())
}

fn has_word(path: &Path, wanted: &[&str]) -> bool {
    let names = path.iter().filter_map(|name| name.to_str());
    let mut found = names.flat_map(words).map(str::to_ascii_lowercase);
    found.any(|word| wanted.contains(&word.as_str()))
}

/// The lines of product code that the change adds or takes away. One that only moves does not
/// count.
fn changed_lines(files: &[Changed], limit: usize) -> Found {
    let mut lines: HashMap<&str, isize> = HashMap::new();
    for file in files.iter().filter(|file| file.is_product) {
        for (text, step) in [(&file.text.old, -1), (&file.text.new, 1)] {
            for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
                *lines.entry(line).or_default() += step;
            }
        }
    }
    let count = lines.values().map(|count| count.unsigned_abs()).sum();
    Found {
        measure: "changed lines",
        text: format!("changed lines {count} (limit {limit})"),
        count,
    }
}

#[cfg(test)]
mod tests;
