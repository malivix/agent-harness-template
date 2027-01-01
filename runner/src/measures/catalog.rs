//! The `Catalog` type.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::{Level, MeasureId, NotBuiltRow, Proof, Row, RowText, UNITS, UnitEntry, UnitName};
use crate::config::measures::MeasureSettings;
use crate::engine::facts::FactSet;
use crate::exit::HarnessError;
use crate::ledger::verdicts::{self, Mark};

/// All rows, built into the runner. A project changes level, limit and run of a row in
/// `harness/measures.toml`; see [`Catalog::of_project`].
#[derive(Clone, Debug, PartialEq)]
pub struct Catalog {
    rows: Arc<[Row]>,
    not_built: Arc<[NotBuiltRow]>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NotBuiltText {
    name: String,
    area: String,
    reason: String,
}

// The embedded files cannot change during a run. Concurrent first readers
// share one parse, including any error in the built-in text.
static READ: OnceLock<Result<Catalog, HarnessError>> = OnceLock::new();

impl Catalog {
    /// Reads the catalog.
    ///
    /// # Errors
    ///
    /// When a file of it is wrong. A test reads all of them, so this cannot happen in a release.
    pub fn load() -> Result<Self, HarnessError> {
        READ.get_or_init(|| {
            let threads = std::thread::available_parallelism().map_or(1, usize::from);
            Catalog::read(UNITS, threads.min(4))
        })
        .clone()
    }

    /// Decode the embedded tables while the caller lists files. The worker
    /// needs no project state and never waits on the caller's file list.
    pub(crate) fn alongside<T>(list: impl FnOnce() -> T) -> (T, Result<Self, HarnessError>) {
        if let Some(catalog) = READ.get() {
            return (list(), catalog.clone());
        }
        std::thread::scope(|scope| {
            let worker = std::thread::Builder::new().spawn_scoped(scope, Self::load);
            let files = list();
            let catalog = match worker {
                Ok(reader) => reader
                    .join()
                    .unwrap_or_else(|cause| std::panic::resume_unwind(cause)),
                Err(_) => Self::load(),
            };
            (files, catalog)
        })
    }

    fn read(entries: &[UnitEntry], threads: usize) -> Result<Self, HarnessError> {
        let mut proofs: BTreeMap<String, Proof> =
            parse(include_str!("proof.toml"), "measures/proof.toml")?;
        let mut rows = Vec::new();
        // A worker reads only its own files. Attach proofs in catalogue
        // order so duplicate and malformed entries report the same error.
        let groups = crate::engine::in_order(entries, threads, 1, |entry| {
            let file = format!("measures/{}.toml", entry.unit.name());
            parse::<BTreeMap<String, RowText>>(entry.catalog, &file)
        });
        for (entry, group) in entries.iter().zip(groups) {
            let unit = entry.unit.name();
            let file = format!("measures/{unit}.toml");
            let mut texts = group?;
            for id in ids(entry.catalog) {
                let Some(text) = texts.remove(id.0) else {
                    return Err(wrong(&file, id.0));
                };
                rows.push(Row {
                    id,
                    unit,
                    facts: FactSet::of(&text.facts),
                    text,
                    proof: proofs.remove(id.0),
                });
            }
            if let Some(left) = texts.keys().next() {
                return Err(wrong(&file, left));
            }
        }
        if let Some(left) = proofs.keys().next() {
            return Err(wrong("measures/proof.toml", left));
        }
        Ok(Self {
            rows: rows.into(),
            not_built: not_built()?.into(),
        })
    }

    /// The catalog as it counts for a project: with its own levels, limits and runs, and with the
    /// lower level of a row whose findings were mostly not useful. No row gets above what it has
    /// shown. A row that is off runs only for a project that names a level.
    #[must_use]
    pub fn of_project(mut self, settings: &MeasureSettings, marks: &[Mark]) -> Self {
        // The common case uses only the built-in settings. Never write a
        // project's limits or verdicts into the shared catalog.
        if settings.rows.is_empty() && marks.is_empty() {
            return self;
        }
        for row in Arc::make_mut(&mut self.rows) {
            if let Some(own) = settings.rows.get(row.id.0) {
                if let Some(level) = own.level {
                    row.text.off = level == Level::Off;
                    row.text.level = level.min(row.text.level);
                }
                if let Some(limit) = &own.limit {
                    row.text.has_own_limit = true;
                    row.text.limit = limit.clone();
                    row.text.threshold = format!("{limit} (harness/measures.toml)");
                }
                row.text.run = own.run.unwrap_or(row.text.run);
            }
            let level = row.level();
            if verdicts::level(row.id, level, marks) < level {
                row.text.level = Level::Weak;
            }
        }
        self
    }

    /// The rows with a unit, unit by unit.
    #[must_use]
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// The rows without one, each with its reason.
    #[must_use]
    pub fn not_built(&self) -> &[NotBuiltRow] {
        &self.not_built
    }

    /// The row with this name.
    #[must_use]
    pub fn find(&self, id: &str) -> Option<&Row> {
        self.rows.iter().find(|row| row.id.0 == id)
    }

    /// The rows of one unit.
    pub fn of_unit(&self, unit: UnitName) -> impl Iterator<Item = &Row> + '_ {
        self.rows.iter().filter(move |row| row.unit == unit)
    }
}

fn not_built() -> Result<Vec<NotBuiltRow>, HarnessError> {
    let file = "measures/not_built.toml";
    let text = include_str!("not_built.toml");
    let mut texts: BTreeMap<String, NotBuiltText> = parse(text, file)?;
    ids(text)
        .map(|id| {
            let row = texts.remove(id.0).ok_or_else(|| wrong(file, id.0))?;
            Ok(NotBuiltRow {
                id,
                name: row.name,
                area: row.area,
                reason: row.reason,
            })
        })
        .collect()
}

/// The names in the headings of a catalog file, in its order. They point into the text of the
/// runner, so they live as long as it does.
fn ids(text: &'static str) -> impl Iterator<Item = MeasureId> {
    let headings = text.lines().filter_map(|line| line.strip_prefix('['));
    headings.filter_map(|line| line.strip_suffix(']').map(MeasureId))
}

fn parse<T: DeserializeOwned>(text: &str, file: &str) -> Result<T, HarnessError> {
    crate::config::parse_toml(text, Path::new(file))
}

fn wrong(file: &str, row: &str) -> HarnessError {
    HarnessError::Config {
        path: file.into(),
        line: None,
        message: format!("the row {row} does not fit"),
    }
}

#[cfg(test)]
mod tests;
