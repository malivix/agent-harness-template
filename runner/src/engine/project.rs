//! The `Project` type, and the steps that make one from files.

pub(super) mod copy_windows;
pub(super) mod file_gaps;
pub(super) mod file_reader;
pub(super) mod hashes;
pub(super) mod new_numbers;
pub(super) mod outline;
pub(super) mod own_tokens;
pub(super) mod pairs;
pub(super) mod path_counts;
pub(super) mod rows;
mod run_of_nodes;
pub(super) mod sample;
#[cfg(test)]
pub(super) mod small;
pub(super) mod token_facts;
pub(super) mod tree_counts;
mod value_form;
pub(super) mod ways;
pub(super) mod workers;

use std::sync::Arc;

use super::answer::{Gap, Reason};
use super::copies::{CopyIndex, copy_index};
use super::facts::{
    FactGroup, FileId, FileRecord, Function, Item, KeptFunction, NameId, Pair, RowRef, SourceSet,
};
use super::joined::Joined;
use super::links::{CallLinks, ImportGraph, NameUses, call_links, imports, name_uses};
use super::{NameTable, ProjectParts, Work};

/// All source files of one side: the head or one merge base.
///
/// Unchanged files share their record, and all sides share the names. The joins over files are
/// computed when the first unit asks for them.
#[derive(Debug)]
pub struct Project {
    parts: ProjectParts,
    /// Functions of changed files that were not kept.
    unkept: Vec<Gap>,
    /// Steps for one join.
    steps: u64,
    imports: Joined<ImportGraph>,
    uses: Joined<NameUses>,
    links: Joined<CallLinks>,
    copies: Joined<CopyIndex>,
}

impl Project {
    /// A project from its parts. The engine makes it from files, and tests make it by hand.
    /// `steps_per_token` is the one of [`Limits`](super::Limits).
    #[must_use]
    pub fn new(mut parts: ProjectParts, steps_per_token: u64) -> Self {
        parts.records.sort_unstable_by_key(|record| record.file);
        let tokens: u64 = parts
            .records
            .iter()
            .map(|record| u64::from(record.tokens))
            .sum();
        Self {
            parts,
            unkept: Vec::new(),
            steps: tokens
                .saturating_mul(steps_per_token)
                .saturating_add(100_000),
            imports: Joined::default(),
            uses: Joined::default(),
            links: Joined::default(),
            copies: Joined::default(),
        }
    }

    /// The same project, which knows that these functions are too long for flow.
    pub(super) fn without(mut self, unkept: Vec<Gap>) -> Self {
        self.unkept = unkept;
        self
    }

    /// The files of all sides.
    #[must_use]
    pub fn sources(&self) -> &Arc<SourceSet> {
        &self.parts.sources
    }

    /// The records of this side, sorted by [`FileId`].
    #[must_use]
    pub fn records(&self) -> &[Arc<FileRecord>] {
        &self.parts.records
    }

    /// The record of a file. `None` when it does not stand on this side or was not read.
    #[must_use]
    pub fn record(&self, file: FileId) -> Option<&FileRecord> {
        let records = &self.parts.records;
        let found = records.binary_search_by_key(&file, |record| record.file);
        found.ok().map(|index| &*records[index])
    }

    /// A row of `FileRecord::functions`.
    #[must_use]
    pub fn function(&self, row: RowRef) -> Option<&Function> {
        self.record(row.file)?.functions.get(row.row as usize)
    }

    /// A row of `FileRecord::items`.
    #[must_use]
    pub fn item(&self, row: RowRef) -> Option<&Item> {
        self.record(row.file)?.items.get(row.row as usize)
    }

    /// The table of names. All sides share it.
    #[must_use]
    pub fn names(&self) -> &Arc<NameTable> {
        &self.parts.names
    }

    /// The text of a name.
    #[must_use]
    pub fn name(&self, name: NameId) -> &str {
        self.parts.names.name(name)
    }

    /// The number of a text, when some file has it.
    #[must_use]
    pub fn find(&self, text: &str) -> Option<NameId> {
        self.parts.names.find(text)
    }

    /// The functions of a merge base in changed files beside those of the head. Empty for the
    /// head itself.
    #[must_use]
    pub fn pairs(&self) -> &[Pair] {
        &self.parts.pairs
    }

    /// The functions that were kept for flow, sorted by row.
    ///
    /// When one of a changed file is missing, because it is longer than `Limits::kept_tokens`, the
    /// rows of the unit that need flow are incomplete. [`Project::unkept`] names it.
    ///
    /// # Errors
    ///
    /// [`Reason::UndeclaredFact`] when the unit declares neither `flow` nor `def-use`.
    pub fn kept(&self, work: &Work) -> Result<&[Arc<KeptFunction>], Reason> {
        if !work.has(FactGroup::DefUse) {
            work.need(FactGroup::Flow)?;
        }
        let missed = self.unkept.first().map_or(Ok(()), |gap| Err(gap.reason));
        // The others can still be judged, so the unit gets them.
        let flow = [FactGroup::Flow, FactGroup::DefUse];
        work.given(&flow, missed).or(Ok(()))?;
        Ok(&self.parts.kept)
    }

    /// The functions of changed files that were not kept for flow.
    #[must_use]
    pub fn unkept(&self) -> &[Gap] {
        &self.unkept
    }

    /// Which file imports which.
    ///
    /// # Errors
    ///
    /// [`Reason::UndeclaredFact`], [`Reason::WorkLimit`] or [`Reason::Deadline`].
    pub fn imports(&self, work: &Work) -> Result<&ImportGraph, Reason> {
        work.need(FactGroup::Imports)?;
        work.given(&[FactGroup::Imports], self.join_imports(work))
    }

    /// Who uses which item.
    ///
    /// # Errors
    ///
    /// As [`Project::imports`].
    pub fn uses(&self, work: &Work) -> Result<&NameUses, Reason> {
        work.need(FactGroup::Links)?;
        work.given(&[FactGroup::Links], self.join_uses(work))
    }

    /// Which call reaches which item.
    ///
    /// # Errors
    ///
    /// As [`Project::imports`].
    pub fn links(&self, work: &Work) -> Result<&CallLinks, Reason> {
        work.need(FactGroup::Links)?;
        let links = self.join_uses(work).and_then(|uses| {
            let graph = self.join_imports(work)?;
            self.links
                .get(|| call_links(self, graph, uses, &work.part(self.steps)))
        });
        work.given(&[FactGroup::Links], links)
    }

    /// Equal text.
    ///
    /// # Errors
    ///
    /// As [`Project::imports`].
    pub fn copies(&self, work: &Work) -> Result<&CopyIndex, Reason> {
        work.need(FactGroup::Copies)?;
        let copies = self.copies.get(|| copy_index(self, &work.part(self.steps)));
        work.given(&[FactGroup::Copies], copies)
    }

    /// The import graph without the question whether it is declared: links are built on it.
    fn join_imports(&self, work: &Work) -> Result<&ImportGraph, Reason> {
        self.imports
            .get(|| imports(self, &self.parts.settings, &work.part(self.steps)))
    }

    fn join_uses(&self, work: &Work) -> Result<&NameUses, Reason> {
        let graph = self.join_imports(work)?;
        self.uses
            .get(|| name_uses(self, graph, &work.part(self.steps)))
    }
}

#[cfg(test)]
mod decision_tests;
#[cfg(test)]
mod name_tests;
#[cfg(test)]
mod read_tests;
#[cfg(test)]
mod record_tests;
#[cfg(test)]
mod tests;
