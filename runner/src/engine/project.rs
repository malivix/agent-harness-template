//! The `Project` type, and the steps that make one from files.

pub(super) mod copy_windows;
pub(super) mod file_gaps;
pub(super) mod file_reader;
pub(super) mod hashes;
mod looped;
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
pub(crate) mod workers;

use std::sync::Arc;

use super::answer::{Gap, Reason};
use super::copies::{CopyIndex, copy_index};
use super::facts::{
    FactGroup, FileId, FileRecord, Function, FunctionFlags, Item, KeptFunction, NameId, Pair,
    RowRef, SourceSet,
};
use super::joined::Joined;
use super::links::{CallLinks, ImportGraph, NameUses, call_links, imports, name_uses};
use super::{DefUse, FlowGraph, NameTable, ProjectParts, ProjectSettings, Work, def_use, flow};
use workers::in_runs;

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
    steps_per_token: u64,
    /// Threads for one join.
    threads: usize,
    imports: Joined<ImportGraph>,
    uses: Joined<NameUses>,
    links: Joined<CallLinks>,
    copies: Joined<CopyIndex>,
    /// By the position in `ProjectParts::kept`.
    flows: Joined<Vec<Result<FlowGraph, Reason>>>,
    def_uses: Joined<Vec<Result<DefUse, Reason>>>,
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
            steps_per_token,
            threads: 1,
            imports: Joined::default(),
            uses: Joined::default(),
            links: Joined::default(),
            copies: Joined::default(),
            flows: Joined::default(),
            def_uses: Joined::default(),
        }
    }

    /// The same project, which knows that these functions are too long for flow.
    pub(super) fn without(mut self, unkept: Vec<Gap>) -> Self {
        self.unkept = unkept;
        self
    }

    /// The same project, whose joins use this many threads.
    pub(super) fn on(mut self, threads: usize) -> Self {
        self.threads = threads;
        self
    }

    /// Threads for one join.
    pub(super) fn threads(&self) -> usize {
        self.threads
    }

    /// The files of all sides.
    #[must_use]
    pub fn sources(&self) -> &Arc<SourceSet> {
        &self.parts.sources
    }

    /// What the manifests of this side say about imports.
    pub(crate) fn settings(&self) -> &ProjectSettings {
        &self.parts.settings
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

    /// The blocks and edges of a function that was kept. The graphs of all kept functions are made
    /// together at the first question.
    ///
    /// # Errors
    ///
    /// [`Reason::UndeclaredFact`], [`Reason::Deadline`], the error of [`super::flow()`],
    /// [`Reason::PartUnread`] when a part of the function was not read or when it was not kept.
    pub fn flow(&self, function: RowRef, work: &Work) -> Result<&FlowGraph, Reason> {
        work.need(FactGroup::Flow)?;
        let found = self
            .join_flows(work)
            .and_then(|all| self.of_kept(all, function));
        work.given(&[FactGroup::Flow], found)
    }

    /// Which write reaches which read in a function that was kept.
    ///
    /// # Errors
    ///
    /// As [`Project::flow`].
    pub fn def_use(&self, function: RowRef, work: &Work) -> Result<&DefUse, Reason> {
        work.need(FactGroup::DefUse)?;
        let found = self.join_flows(work).and_then(|flows| {
            let all = self.def_uses.get(|| {
                self.each_kept(work, |index, own, part| {
                    def_use(flows[index].as_ref().map_err(|&reason| reason)?, own, part)
                })
            })?;
            self.of_kept(all, function)
        });
        work.given(&[FactGroup::DefUse], found)
    }

    fn join_flows(&self, work: &Work) -> Result<&Vec<Result<FlowGraph, Reason>>, Reason> {
        self.flows.get(|| {
            self.each_kept(work, |_, own, part| {
                let known = self.function(own.row).ok_or(Reason::PartUnread)?;
                if known.flags.has(FunctionFlags::UNREAD_PART) {
                    return Err(Reason::PartUnread);
                }
                flow(own, part)
            })
        })
    }

    /// Makes something of each kept function. Each has steps of its own, so one that takes too many
    /// is unknown alone.
    fn each_kept<T: Send>(
        &self,
        work: &Work,
        make: impl Fn(usize, &KeptFunction, &Work) -> Result<T, Reason> + Sync,
    ) -> Result<Vec<Result<T, Reason>>, Reason> {
        let kept = &self.parts.kept;
        let runs = in_runs(
            (self.threads, kept.len()),
            &work.part(u64::MAX),
            || (),
            |run, (), part| {
                let mut made = Vec::with_capacity(run.len());
                for index in run {
                    let own = &kept[index];
                    let tokens = own.tokens.len() as u64;
                    let steps = tokens.saturating_mul(self.steps_per_token);
                    let result = make(index, own, &part.part(steps.saturating_add(100_000)));
                    if matches!(result, Err(Reason::Deadline)) {
                        return Err(Reason::Deadline);
                    }
                    made.push(result);
                }
                Ok(made)
            },
        )?;
        Ok(runs.into_iter().flatten().collect())
    }

    fn of_kept<'a, T>(
        &self,
        all: &'a [Result<T, Reason>],
        function: RowRef,
    ) -> Result<&'a T, Reason> {
        let kept = &self.parts.kept;
        let index = kept.binary_search_by_key(&function, |own| own.row);
        let found = index.ok().and_then(|index| all.get(index));
        found.map_or(Err(Reason::PartUnread), |own| {
            own.as_ref().map_err(|&reason| reason)
        })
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
