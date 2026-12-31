//! The store: facts about commits that never change, kept between runs.
//!
//! It holds facts and never an outcome. Nothing here can fail for the caller: a fault gives no
//! rows and a note, and then the facts are computed again. A row that may stop a change never
//! sees the store.

/// The size of the store above which old tables are dropped. A year of 5,000 commits takes about
/// 5 MB.
pub(crate) const STORE_BYTES: u64 = 64 << 20;

pub mod codec;
mod evict;
mod fault;
mod folder;
mod generation;
mod key;
mod kind;
mod merge;
mod mode;
mod publish;
mod report;
mod snapshot;
mod stored_rows;
mod stored_table;
mod table;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

pub use fault::StoreFault;
pub use folder::StoreFolder;
pub use key::{Context, Key};
pub use kind::Kind;
pub use mode::StoreMode;
pub use report::StoreReport;
pub(crate) use snapshot::newest_since;
pub use snapshot::{Snapshot, newest, publish_snapshot};
pub use stored_rows::StoredRows;
pub use stored_table::StoredTable;

/// The store of a project. All worktrees share it. Threads may share it too.
#[derive(Debug)]
pub struct Store {
    folder: StoreFolder,
    mode: StoreMode,
    report: Mutex<StoreReport>,
}

impl Store {
    /// The store below `git_folder`, which all worktrees share. It touches no file, so it cannot
    /// fail.
    #[must_use]
    pub fn open(git_folder: &Path, mode: StoreMode) -> Self {
        Self {
            folder: StoreFolder::below(git_folder),
            mode,
            report: Mutex::new(StoreReport::default()),
        }
    }

    /// All rows of `kind` that were computed under `context`. None when the store is off or
    /// damaged.
    #[must_use]
    pub fn rows(&self, kind: Kind, context: &Context) -> StoredRows {
        if self.mode == StoreMode::Off {
            return StoredRows::none(kind, *context);
        }
        let (rows, faults) = table::load(&self.folder, kind, context);
        self.accept(rows, &faults)
    }

    /// The rows that can be trusted. Each fault is noted, and the sound tables still count.
    fn accept(&self, rows: StoredRows, faults: &[StoreFault]) -> StoredRows {
        for fault in faults {
            self.note(fault);
        }
        if rows.clashes() == 0 {
            return rows;
        }
        // Two values for one key: nobody knows how many other rows are wrong.
        self.note(&StoreFault::Clash(rows.clashes()));
        self.clear(rows.kind());
        StoredRows::none(rows.kind(), *rows.context())
    }

    /// Adds rows to those that were read as `read`, which names kind, context and generation. Give
    /// only rows that are new.
    pub fn add(&self, read: &StoredRows, rows: &BTreeMap<Key, Vec<u8>>) {
        if self.mode == StoreMode::Off || rows.is_empty() {
            return;
        }
        let (kept, done) = publish::add(&self.folder, read, rows);
        self.update(|report| report.added += kept as u64);
        if let Err(fault) = done {
            self.note(&fault);
        }
    }

    /// Says that a stored row of `kind` was false. Nobody knows how many others are, so all go.
    pub fn refute(&self, kind: Kind) {
        if self.mode != StoreMode::Off {
            self.note(&StoreFault::False);
            self.clear(kind);
        }
    }

    /// Forgets all rows of `kind`. A run that still writes to the old ones changes nothing.
    pub fn clear(&self, kind: Kind) {
        if self.mode != StoreMode::Off
            && let Err(fault) = generation::start_new(&self.folder, kind)
        {
            self.note(&fault);
        }
    }

    /// Joins small tables and drops old ones, when this run added something. Call it once, at the
    /// end.
    #[must_use]
    pub fn finish(self) -> StoreReport {
        let report = self.report.into_inner();
        let mut report = report.unwrap_or_else(PoisonError::into_inner);
        if let StoreMode::On { max_bytes } = self.mode
            && report.added > 0
        {
            // A store that cannot be joined must still not grow for ever.
            for done in [
                merge::merge(&self.folder),
                evict::evict(&self.folder, max_bytes),
            ] {
                if let Err(fault) = done {
                    report.add_note(&fault);
                }
            }
        }
        report
    }

    fn note(&self, fault: &StoreFault) {
        self.update(|report| report.add_note(fault));
    }

    fn update(&self, change: impl FnOnce(&mut StoreReport)) {
        change(&mut self.report.lock().unwrap_or_else(PoisonError::into_inner));
    }
}

#[cfg(test)]
mod tests;
