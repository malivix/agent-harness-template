//! The `View` type.

use super::{Runs, ViewParts};
use crate::adapters::Evidence;
use crate::config::declared::Declared;
use crate::engine::answer::{Gap, Reason};
use crate::engine::facts::{Change, FactGroup, FileId, SideSet, SourceFile, SourceSet};
use crate::engine::{ByteSource, History, Project, Work};
use crate::fixture::FixtureReport;
use crate::formats::Formats;
use crate::ledger::task::Task;
use crate::ledger::verdicts::Mark;

/// The groups that the readers of formats deliver.
const FORMATS: &[FactGroup] = &[
    FactGroup::Documents,
    FactGroup::Settings,
    FactGroup::Formats,
];

/// What one unit can see. Every fact beyond the files of the head needs its group in the catalog;
/// without it the answer is [`Reason::UndeclaredFact`], and all later calls fail too.
///
/// A fact that is declared and could not be had is an error for the rows that declare it. The
/// view remembers it, so a unit that drops the error cannot clear them, and its other rows go on.
#[derive(Debug)]
pub struct View<'a> {
    parts: ViewParts<'a>,
    work: Work,
}

impl<'a> View<'a> {
    /// The view of a unit. `work` knows the facts of its due rows.
    #[must_use]
    pub fn new(parts: ViewParts<'a>, work: Work) -> Self {
        Self { parts, work }
    }

    /// The catalog with project settings already applied.
    pub(super) fn catalog(&self) -> Result<&'a super::Catalog, Reason> {
        self.work.need(FactGroup::Settings)?;
        self.work.given(&[FactGroup::Settings], self.parts.catalog)
    }

    /// The steps and the deadline. Every loop over pairs draws from it, and the joins of
    /// [`Project`] take it.
    #[must_use]
    pub fn work(&self) -> &Work {
        &self.work
    }

    /// Run one optional row within the remaining allowance. A failed
    /// lookup or exhausted balance leaves that row open.
    pub(super) fn remaining(
        &self,
        run: impl FnOnce(&Self) -> Result<(), Reason>,
    ) -> Result<(), Reason> {
        self.within(self.work.left(), run)
    }

    /// Reserve part of the balance for work after a costly optional search.
    pub(super) fn within(
        &self,
        steps: u64,
        run: impl FnOnce(&Self) -> Result<(), Reason>,
    ) -> Result<(), Reason> {
        let local = Self::new(self.parts, self.work.part(steps.min(self.work.left())));
        let result = run(&local);
        self.work.settle(&local.work)?;
        result
    }

    /// The faults of the list of files. With one nobody knows what else belongs to a side. A
    /// submodule that the change left alone is none.
    pub(super) fn list_gaps(&self) -> impl Iterator<Item = &'a Gap> {
        let reading = self.parts.reading;
        reading.sources.gaps.iter().chain(&reading.gaps.list)
    }

    /// The versions of files that were not read, or that changed meanwhile.
    pub(super) fn unread_files(&self) -> &'a [(FileId, Gap)] {
        &self.parts.reading.gaps.files
    }

    /// The file list and its contents have no gaps outside the language readers.
    pub(super) fn all_files_available(&self) -> bool {
        self.list_gaps().next().is_none()
            && self.unread_files().is_empty()
            && self.sources().modules.is_empty()
    }

    /// The files of all sides.
    #[must_use]
    pub fn sources(&self) -> &'a SourceSet {
        &self.parts.reading.sources
    }

    /// Non-generated, non-vendored inputs on one side, by project path.
    pub(super) fn indexed_files(
        &self,
        side: SideSet,
    ) -> std::collections::HashMap<&'a std::path::Path, (FileId, &'a SourceFile)> {
        self.sources()
            .numbered()
            .filter(|(_, file)| file.side.has(side) && file.class.may_get_finding())
            .map(|(id, file)| (file.path.as_ref(), (id, file)))
            .collect()
    }

    /// The project now.
    #[must_use]
    pub fn head(&self) -> &'a Project {
        &self.parts.reading.head
    }

    /// The bytes of a file, to compare text.
    #[must_use]
    pub fn bytes(&self) -> &'a dyn ByteSource {
        self.parts.bytes
    }

    /// Read one source once and charge for the bytes inspected.
    pub(super) fn read_text(
        &self,
        file: &crate::engine::facts::SourceFile,
    ) -> Result<String, Reason> {
        let mut bytes = Vec::new();
        self.bytes().read(file, &mut bytes)?;
        self.work().draw(bytes.len() as u64)?;
        String::from_utf8(bytes).map_err(|_encoding| Reason::NotText)
    }

    /// The project at each merge base, usually one.
    ///
    /// # Errors
    ///
    /// Why there is none, or [`Reason::UndeclaredFact`]. So have all methods below.
    pub fn bases(&self) -> Result<&'a [Project], Reason> {
        self.work.need(FactGroup::Base)?;
        let bases = self.parts.reading.bases.as_ref();
        let bases = bases.map(Vec::as_slice).map_err(|reason| *reason);
        self.work.given(&[FactGroup::Base], bases)
    }

    /// The change: files, lines and commits.
    ///
    /// # Errors
    ///
    /// As [`View::bases`].
    pub fn change(&self) -> Result<&'a Change, Reason> {
        self.work.need(FactGroup::Change)?;
        Ok(&self.parts.reading.sources.change)
    }

    /// Past commits.
    ///
    /// # Errors
    ///
    /// As [`View::bases`].
    pub fn history(&self) -> Result<&'a History, Reason> {
        self.work.need(FactGroup::History)?;
        self.work.given(&[FactGroup::History], self.parts.history)
    }

    /// The commits of 12 months, at most 5,000. They can come from the store.
    ///
    /// # Errors
    ///
    /// As [`View::bases`].
    pub fn year(&self) -> Result<&'a History, Reason> {
        self.work.need(FactGroup::History)?;
        self.work.given(&[FactGroup::History], self.parts.year)
    }

    /// Visit past edits in any order. The newest commit has position zero.
    pub(super) fn patches(&self, take: &mut crate::engine::VisitPatch<'_>) -> Result<(), Reason> {
        let past = self.year()?;
        if let Some(patches) = self.parts.patches {
            for (at, patch) in patches.iter().rev().enumerate() {
                take(at, patch)?;
            }
            return Ok(());
        }
        crate::engine::read_patches(self.sources(), past, self.work(), take)
    }

    /// For dating branch lines, include first additions and the change itself.
    pub(super) fn branch_lines(
        &self,
        paths: &std::collections::BTreeSet<&std::path::Path>,
        take: &mut crate::engine::VisitPatch<'_>,
    ) -> Result<(), Reason> {
        if self.parts.patches.is_some() {
            return self.patches(take);
        }
        crate::engine::branch_lines(self.sources(), self.year()?, self.work(), paths, take)
    }

    /// The `fix` commits of the change without a test, each with the start of its ID and its
    /// header.
    ///
    /// # Errors
    ///
    /// As [`View::bases`].
    pub fn fixes(&self) -> Result<&'a [String], Reason> {
        self.work.need(FactGroup::Change)?;
        self.work.given(&[FactGroup::Change], self.parts.fixes)
    }

    /// Manifests, settings, documents and other formats of the head: those that the declared
    /// groups name. The lists for all others are empty.
    ///
    /// # Errors
    ///
    /// As [`View::bases`].
    pub fn formats(&self) -> Result<&'a Formats, Reason> {
        self.need_formats()?;
        self.work.given(FORMATS, self.parts.formats)
    }

    /// The same at each merge base.
    ///
    /// # Errors
    ///
    /// As [`View::bases`].
    pub fn base_formats(&self) -> Result<&'a [Formats], Reason> {
        self.need_formats()?;
        self.work.need(FactGroup::Base)?;
        self.work.given(&[FactGroup::Base], self.parts.base_formats)
    }

    /// Some rows recognize built-in names even when the project adds none.
    pub(super) fn optional_declarations(&self) -> Result<Option<&'a Declared>, Reason> {
        self.work.need(FactGroup::Declared)?;
        match self.parts.declared {
            Err(Reason::NothingDeclared) => Ok(None),
            _ => self.declared().map(Some),
        }
    }

    /// What the project declares.
    ///
    /// # Errors
    ///
    /// As [`View::bases`].
    pub fn declared(&self) -> Result<&'a Declared, Reason> {
        self.work.need(FactGroup::Declared)?;
        self.work.given(&[FactGroup::Declared], self.parts.declared)
    }

    /// The same at each merge base.
    ///
    /// # Errors
    ///
    /// As [`View::bases`].
    pub fn base_declared(&self) -> Result<&'a [Declared], Reason> {
        self.work.need(FactGroup::Declared)?;
        self.work.need(FactGroup::Base)?;
        self.work
            .given(&[FactGroup::Base], self.parts.base_declared)
    }

    /// The answer of an adapter.
    ///
    /// # Errors
    ///
    /// As [`View::bases`], and [`Reason::ToolAbsent`] when no step asks it.
    pub fn evidence(&self, adapter: &str) -> Result<&'a Evidence, Reason> {
        let found = self.optional_evidence(adapter)?;
        self.work
            .given(&[FactGroup::Evidence], found.ok_or(Reason::ToolAbsent))
    }

    /// Optional corroboration for a row that also reads the source directly.
    pub(super) fn optional_evidence(&self, adapter: &str) -> Result<Option<&'a Evidence>, Reason> {
        self.work.need(FactGroup::Evidence)?;
        Ok(self.parts.evidence.iter().find(|e| e.adapter == adapter))
    }

    /// This run and past runs. A record names the session that wrote it.
    ///
    /// # Errors
    ///
    /// As [`View::bases`].
    pub fn runs(&self) -> Result<&'a Runs, Reason> {
        if !self.work.has(FactGroup::Sessions) {
            self.work.need(FactGroup::Runs)?;
        }
        let groups = [FactGroup::Runs, FactGroup::Sessions];
        self.work.given(&groups, self.parts.runs)
    }

    /// What people and reviewers said about findings.
    ///
    /// # Errors
    ///
    /// As [`View::bases`].
    pub fn marks(&self) -> Result<&'a [Mark], Reason> {
        self.work.need(FactGroup::Marks)?;
        self.work.given(&[FactGroup::Marks], self.parts.marks)
    }

    /// The task.
    ///
    /// # Errors
    ///
    /// As [`View::bases`].
    pub fn task(&self) -> Result<&'a Task, Reason> {
        self.work.need(FactGroup::Task)?;
        self.work.given(&[FactGroup::Task], self.parts.task)
    }

    /// How each row did on its planted fault.
    ///
    /// # Errors
    ///
    /// As [`View::bases`].
    pub fn fixtures(&self) -> Result<&'a FixtureReport, Reason> {
        self.work.need(FactGroup::Fixtures)?;
        self.work.given(&[FactGroup::Fixtures], self.parts.fixtures)
    }

    fn need_formats(&self) -> Result<(), Reason> {
        // Asking for the last one makes the error when none is there.
        let declared = FORMATS.iter().find(|&&group| self.work.has(group));
        self.work.need(*declared.unwrap_or(&FactGroup::Formats))
    }
}

#[cfg(test)]
mod tests;
