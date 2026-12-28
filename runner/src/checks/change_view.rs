//! What a change made worse, for the end of a local `harness verify`.
//!
//! Each measure stands alone, with its level and threshold in `change_view/measures.toml`. There
//! is no total: a good part would hide a bad one. Nothing here changes the result of a run.
//! The readers know words and brackets, not the grammar, in Rust, Python, TypeScript, JavaScript
//! and Go.

mod dependencies;
pub(crate) mod escapes;
mod fixes;
mod source;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::duplicates::code::{Language, PATTERNS};
use super::duplicates::{self, Sides, is_compared, read, sides};
use super::test_integrity::proofs::words;
use super::{CheckContext, HarnessError, ReadingCell};
use crate::config::measures::OLD_NAMES;
use crate::config::project::{DEFAULTS, Project};
use crate::git::{self, Commit};
use crate::measures::{self, Catalog};
use crate::profile::{self, Line};
use crate::record::{Finding, StepRecord};
use crate::together;
use crate::walk::path_text;

/// The rows that every project starts with.
const RULES: &str = include_str!("change_view/measures.toml");

/// A project's own rows.
const OWN: &str = "harness/measures.toml";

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
    /// The source file with the finding, when a reader of its language would see the same.
    source: Option<PathBuf>,
}

impl Found {
    fn one(measure: &'static str, place: &str) -> Self {
        Self {
            measure,
            text: format!("{measure}: {place}"),
            count: 1,
            source: None,
        }
    }

    fn in_source(self, path: &Path) -> Self {
        Self {
            source: Some(path.to_path_buf()),
            ..self
        }
    }
}

/// A changed file with both versions.
#[derive(Debug)]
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
    rows: Vec<(Level, Found)>,
    /// The project's name for the trailer `Test-change`.
    trailer: String,
}

/// What Git says about the change from `base` to the working tree. The view and the row about fixes
/// use one reading.
#[derive(Debug)]
pub(crate) struct ChangeFacts {
    base: String,
    tracked: BTreeSet<PathBuf>,
    commits: Vec<Commit>,
    files: Vec<Changed>,
    /// The `fix` commits without a test, each with the start of its ID and its header.
    fixes: Vec<String>,
}

impl ChangeFacts {
    /// Asks Git.
    ///
    /// # Errors
    ///
    /// Returns the error of Git.
    pub(crate) fn read(ctx: &CheckContext<'_>, base: &str) -> Result<Self, HarnessError> {
        // Three questions to Git that do not depend on each other.
        let patterns = [PATTERNS, dependencies::PATTERNS].concat();
        let others = || {
            together::both(
                || git::tracked_files(ctx.root),
                || git::commits(ctx.root, base),
            )
        };
        let diff = || git::whole_file_diff(ctx.root, base, &patterns);
        let (diff, (tracked, commits)) = together::both(diff, others);
        let (diff, tracked, commits) = (diff?, tracked?, commits?);
        let files = changed_files(ctx, &diff, &tracked);
        let fixes = fixes::found((&ctx.policy.commits, ctx.changed_files), &commits, &files);
        Ok(Self {
            base: base.to_owned(),
            tracked,
            commits,
            files,
            fixes,
        })
    }

    pub(crate) fn fixes(&self) -> &[String] {
        &self.fixes
    }
}

/// The `fix` commits without a test in a change that stands in memory: `commits`, oldest first, and
/// the path of each changed file with its text before and now.
pub(crate) fn fixes_of(commits: &[Commit], files: Vec<(PathBuf, String, String)>) -> Vec<String> {
    let policy: &Project = &DEFAULTS;
    let paths: Vec<PathBuf> = files.iter().map(|(path, ..)| path.clone()).collect();
    let files = files.into_iter().map(|(path, old, new)| {
        let added = Vec::new();
        let text = Sides {
            path,
            old,
            new,
            added,
        };
        Changed::of(text, policy)
    });
    let files: Vec<Changed> = files.collect();
    fixes::found((&policy.commits, &paths), commits, &files)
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
        let known = ctx.reading.and_then(ReadingCell::change);
        let own;
        let facts = if let Some(known) = known.filter(|known| known.base == base) {
            known
        } else {
            own = ChangeFacts::read(ctx, base)?;
            &own
        };
        let files = &facts.files;
        let fixes = facts.fixes.iter();
        let mut found: Vec<Found> = fixes
            .map(|place| Found::one("fix without a test", place))
            .collect();
        let tracked = (ctx.root, &facts.tracked);
        found.extend(dependencies::found(tracked, &facts.commits, files));
        found.extend(escapes::found(files));
        let checks = records.iter().flat_map(|record| &record.findings);
        found.extend(checks.filter_map(copied));
        found.push(changed_lines(files, rules["changed lines"].over));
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
                rows.push((rule.level, one));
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
            copied(finding).is_some_and(|one| self.rows.iter().any(|(_, row)| row.text == one.text))
        };
        !record.findings.is_empty() && record.findings.iter().all(is_held)
    }

    /// The findings for the end of the run, medium first. A medium one says where its reason goes.
    pub(crate) fn findings(&self) -> Vec<Line> {
        let line = |(level, found): &(Level, Found)| {
            let (level, hint) = match level {
                Level::Medium => (measures::Level::Medium, reason_place(found.measure)),
                Level::Weak | Level::Off => (measures::Level::Weak, ""),
            };
            Line {
                level,
                row: row_of(found.measure).to_owned(),
                text: found.text.clone(),
                source: found.source.clone(),
                hint: hint.replace("Test-change", &self.trailer),
            }
        };
        self.rows.iter().map(line).collect()
    }
}

/// The row of the catalog that will take over `measure`, or its own name. When that row has an
/// answer, the finding of the view is not shown.
fn row_of(measure: &'static str) -> &'static str {
    let mut known = OLD_NAMES.iter().filter(|(name, _)| *name == measure);
    known.next().and_then(|(_, row)| *row).unwrap_or(measure)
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

/// The first line of an error, without control characters.
pub(crate) fn one_line(text: &str) -> String {
    profile::clean(text.lines().next().unwrap_or_default())
}

fn parse<T: DeserializeOwned>(text: &str) -> Result<T, HarnessError> {
    toml::from_str(text).map_err(|error| wrong(error.message()))
}

fn wrong(message: &str) -> HarnessError {
    HarnessError::Config {
        path: OWN.into(),
        line: None,
        message: format!("{message} (at the merge base)"),
    }
}

/// The built-in rows, with those of the project in `own`.
fn rules(own: Option<&str>) -> Result<BTreeMap<String, Rule>, HarnessError> {
    let mut rules: BTreeMap<String, Rule> = parse(RULES)?;
    let own: BTreeMap<String, toml::Value> = parse(own.unwrap_or_default())?;
    for (name, value) in own {
        if let Some(rule) = rules.get_mut(&name) {
            let read = value.try_into::<Rule>();
            *rule = read.map_err(|error| wrong(error.message()))?;
        } else if Catalog::load()?.find(&name).is_none() {
            // The other rows are for the engine, which reads the same file.
            return Err(wrong(&format!("no measure has the name `{name}`")));
        }
    }
    Ok(rules)
}

/// A finding of the check for copies.
fn copied(finding: &Finding) -> Option<Found> {
    let path = finding.path.as_deref().map_or_default(path_text);
    let line = finding.line.map_or_default(|line| format!(":{line}"));
    let place = format!("{path}{line} {}", finding.message);
    let source = finding.path.as_deref().unwrap_or(Path::new(""));
    (finding.qm == duplicates::QM).then(|| Found::one("new copy", &place).in_source(source))
}

fn changed_files(ctx: &CheckContext<'_>, diff: &str, tracked: &BTreeSet<PathBuf>) -> Vec<Changed> {
    let mut found = sides(diff);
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
    let changed = found.into_iter();
    changed.map(|text| Changed::of(text, ctx.policy)).collect()
}

impl Changed {
    fn of(text: Sides, policy: &Project) -> Self {
        let path = path_text(&text.path);
        let is_product = is_compared(&text.path, &policy.duplicates)
            && !has_word(&text.path, TESTS)
            && !has_word(&text.path, ASIDE)
            && !path.starts_with('.');
        Self {
            language: Language::of(&text.path),
            path,
            is_product,
            text,
        }
    }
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
        source: None,
    }
}

#[cfg(test)]
mod tests;
