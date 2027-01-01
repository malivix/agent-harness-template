//! The `ReadingCell` type.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use super::change_view::ChangeFacts;
use super::measures::is_due;
use super::{CheckContext, ProjectFacts, SharedReading};
use crate::adapters::Evidence;
use crate::engine::answer::Reason;
use crate::engine::facts::{FactGroup, FactSet, SideSet, SourceSet};
use crate::engine::{self, Checkout, History, HistoryScope, Limits, ReadPlan, Work};
use crate::exit::HarnessError;
use crate::formats::{self, FormatKind, Formats};
use crate::git::{self, FilesTree};
use crate::measures::{Catalog, Judged, Row, RunWhen, UNITS, Unit, UnitEntry};
use crate::store::{Store, StoreMode};
use crate::verify::plan::Tier;

/// Independent work that needs the token count but no file contents.
type OnCount<'a> = Option<&'a mut dyn FnMut(&SourceSet, u64)>;

/// The reading of the engine, for all checks of a run. It is made when the first check asks.
///
/// All callers of a run name the same due rows, so the answer does not depend on which check asks
/// first. It has no deadline: a check that can stop a change shares it with the report, and on a
/// slow machine both must see the same. Only joins and units of the report have one.
#[derive(Debug)]
pub struct ReadingCell {
    root: PathBuf,
    target: Option<String>,
    needs: FactSet,
    units: Vec<&'static dyn Unit>,
    /// The adapters that a step of this run asks. The rows of the other ones have no answer, so
    /// nothing is read for them.
    adapters: Vec<String>,
    first: Read,
    /// What was read after [`ReadingCell::renew`].
    second: OnceLock<Box<Read>>,
    /// The answers of adapters that have passed their probes and checks.
    evidence: Mutex<Vec<Evidence>>,
    /// True for a scheduled run or a local request for the measures step.
    pub(super) includes_scheduled: bool,
    /// Which files the run is about.
    tree: Option<FilesTree>,
    /// The folder with the logs and reports of the run.
    run_dir: Option<PathBuf>,
    /// The run may read the store and write to it.
    uses_store: bool,
}

/// What was read of the project at one time, and what the rows say about it.
#[derive(Debug, Default)]
struct Read {
    set: OnceLock<Result<Arc<SourceSet>, String>>,
    project: OnceLock<Result<ProjectFacts, String>>,
    made: OnceLock<Result<SharedReading, String>>,
    /// The rows that the step `measures` judged, for the profile and the last lines.
    judged: OnceLock<Vec<Judged>>,
    /// What Git says about the change, when a row has asked for it.
    change: OnceLock<Option<ChangeFacts>>,
    /// The commits of 12 months, when a row has asked for them.
    year: OnceLock<Result<History, Reason>>,
}

impl ReadingCell {
    /// A cell for the checkout at `root`. `target` is as for [`engine::sources`]. `needs` and
    /// `units` are those of all rows that are due in this run.
    #[must_use]
    pub fn new(
        root: PathBuf,
        target: Option<String>,
        needs: FactSet,
        units: Vec<&'static dyn Unit>,
    ) -> Self {
        Self {
            root,
            target,
            needs,
            units,
            adapters: Vec::new(),
            first: Read::default(),
            second: OnceLock::new(),
            evidence: Mutex::default(),
            includes_scheduled: false,
            tree: None,
            run_dir: None,
            uses_store: false,
        }
    }

    /// Select the rows due in the report and its output folder.
    #[must_use]
    pub(crate) fn for_report(self, tier: Tier, run_dir: &Path) -> Self {
        Self {
            includes_scheduled: tier == Tier::Scheduled,
            run_dir: Some(run_dir.to_path_buf()),
            ..self
        }
    }

    /// The same cell for a run about the files of `tree`.
    pub(crate) fn with_tree(self, tree: FilesTree) -> Self {
        Self {
            tree: Some(tree),
            ..self
        }
    }

    /// The same cell for a run that may use the store.
    pub(crate) fn with_store(self) -> Self {
        Self {
            uses_store: true,
            ..self
        }
    }

    /// What Git says about the change from `base`. The first caller asks Git. `None` when Git
    /// fails: the view then asks again and says why.
    pub(super) fn read_change(&self, ctx: &CheckContext<'_>, base: &str) -> Option<&ChangeFacts> {
        let read = || ChangeFacts::read(ctx, base).ok();
        self.read().change.get_or_init(read).as_ref()
    }

    /// What Git said about the change, when somebody has asked.
    pub(super) fn change(&self) -> Option<&ChangeFacts> {
        self.read().change.get()?.as_ref()
    }

    /// The commits of 12 months. The first caller reads them, and `keep` gets the faults of the
    /// store. They cost time and change no answer.
    pub(super) fn year(
        &self,
        work: &Work,
        keep: impl FnOnce(Vec<String>),
    ) -> Result<&History, Reason> {
        let read = || {
            let set = self.sources().map_err(|_error| Reason::Unreadable)?;
            let mode = if self.uses_store {
                StoreMode::On {
                    max_bytes: crate::store::STORE_BYTES,
                }
            } else {
                StoreMode::Off
            };
            let folders = git::folders(&self.root);
            let shared = folders.map_or_else(PathBuf::new, |(_, shared)| shared);
            let store = Store::open(&shared, mode);
            let year = engine::history(set, HistoryScope::Year, &store, work);
            keep(store.finish().notes);
            year
        };
        let year = self.read().year.get_or_init(read);
        year.as_ref().map_err(|reason| *reason)
    }

    pub(super) fn run_dir(&self) -> Option<&Path> {
        self.run_dir.as_deref()
    }

    /// Which files the run is about. `None` for a run of some steps, or over the index.
    pub(crate) fn tree(&self) -> Option<&FilesTree> {
        self.tree.as_ref()
    }

    fn read(&self) -> &Read {
        self.second.get().map_or(&self.first, |second| &**second)
    }

    /// Forgets what was read, because a step has changed a file since. It works once in a run, and
    /// only while no check reads.
    pub(crate) fn renew(&self) {
        self.second.get_or_init(Box::default);
    }

    /// A cell for a run in which no row is due: only the head is read, and no unit writes notes.
    #[must_use]
    pub fn without_rows(root: &Path) -> Self {
        Self::new(root.to_path_buf(), None, FactSet::default(), Vec::new())
    }

    /// A cell for a run whose steps ask `adapters`.
    #[must_use]
    pub fn of_run(root: &Path, adapters: Vec<String>) -> Self {
        Self {
            adapters,
            ..Self::without_rows(root)
        }
    }

    /// The files on all sides. The first caller lists them.
    ///
    /// # Errors
    ///
    /// The fault in words.
    pub fn sources(&self) -> Result<&Arc<SourceSet>, String> {
        let list = || engine::sources(&self.root, self.target.as_deref(), &Limits::gate());
        let set = self
            .read()
            .set
            .get_or_init(|| list().map(Arc::new).map_err(|error| error.to_string()));
        set.as_ref().map_err(Clone::clone)
    }

    /// The catalog and the declarations of the project for the run `when`. The first caller reads
    /// them.
    ///
    /// # Errors
    ///
    /// The fault in words.
    pub fn project(&self, when: RunWhen) -> Result<&ProjectFacts, String> {
        let read = || {
            let (sources, catalog) = Catalog::alongside(|| self.sources());
            Ok(ProjectFacts::read(
                sources?,
                when,
                catalog.map_err(|error| error.to_string())?,
            ))
        };
        let project = self.read().project.get_or_init(read);
        project.as_ref().map_err(Clone::clone)
    }

    /// The reading for all rows that are due in the run `when`, also those that are judged after
    /// the last step. A planned row has no answer, and nothing is read for it. The first caller
    /// makes the reading, as for [`ReadingCell::get`].
    ///
    /// # Errors
    ///
    /// The fault in words.
    pub fn for_run(&self, when: RunWhen) -> Result<&SharedReading, String> {
        self.for_step(when, None)
    }

    fn for_step(&self, when: RunWhen, task: OnCount<'_>) -> Result<&SharedReading, String> {
        let rows = self.project(when)?.catalog.rows().iter();
        self.selected(
            &rows
                .filter(|row| self.has_answer(row, when))
                .collect::<Vec<_>>(),
            task,
        )
    }

    /// Start the commit read as soon as its budget is known. When another
    /// check already made the reading, use the same counts after it returns.
    pub(super) fn with_counts<T>(
        &self,
        when: RunWhen,
        mut task: impl FnMut(&SourceSet, u64) -> T,
    ) -> Result<(&SharedReading, T), String> {
        let mut answer = None;
        let shared = self.for_step(
            when,
            Some(&mut |set, count| {
                answer = Some(task(set, count));
            }),
        )?;
        let read = &shared.reading;
        Ok((
            shared,
            answer.unwrap_or_else(|| task(&read.sources, read.counts.tokens)),
        ))
    }

    fn has_answer(&self, row: &Row, when: RunWhen) -> bool {
        // Source comparisons can use an existing report without requiring an adapter.
        let waits = row.facts.has(FactGroup::Evidence)
            && !row.facts.has(FactGroup::Fixtures)
            && !matches!(
                row.id.0,
                "unused-code"
                    | "orphans-of-change"
                    | "repair-by-removal"
                    | "breaking-interface-change"
                    | "breaking-contract"
                    | "message-schema-compatibility"
                    | "blocking-migration"
            );
        is_due(row, when) && (!waits || self.adapters.iter().any(|name| *name == row.unit.0))
    }

    /// The reading with what `rows` need. The first caller makes it.
    ///
    /// # Errors
    ///
    /// The fault in words.
    pub fn for_rows(&self, rows: &[&Row]) -> Result<&SharedReading, String> {
        self.selected(rows, None)
    }

    fn selected(&self, rows: &[&Row], task: OnCount<'_>) -> Result<&SharedReading, String> {
        let needs = rows.iter().fold(self.needs, |all, row| all.with(row.facts));
        let due = |entry: &&UnitEntry| rows.iter().any(|row| row.unit == entry.unit.name());
        let units = UNITS.iter().filter(due).map(|entry| entry.unit);
        let units: Vec<&'static dyn Unit> = self.units.iter().copied().chain(units).collect();
        let made = self
            .read()
            .made
            .get_or_init(|| self.make(needs, &units, task));
        made.as_ref().map_err(Clone::clone)
    }

    /// Keeps the answer of an adapter for the rows that are judged after the last step. A later
    /// one takes the place of the one before: first of all a step says that there is no answer.
    pub(crate) fn keep_evidence(&self, evidence: Evidence) {
        let mut all = self.evidence.lock().unwrap_or_else(PoisonError::into_inner);
        all.retain(|own| own.adapter != evidence.adapter);
        all.push(evidence);
    }

    /// The answers of adapters so far.
    pub(crate) fn evidence(&self) -> Vec<Evidence> {
        let all = self.evidence.lock().unwrap_or_else(PoisonError::into_inner);
        all.clone()
    }

    /// Keeps what the step `measures` judged. Only the first call counts.
    pub(super) fn keep_judged(&self, rows: Vec<Judged>) {
        self.read().judged.get_or_init(|| rows);
    }

    /// The rows that the step `measures` judged, in the order of the catalog. `None` before it
    /// ran, and when it could not read the project.
    #[must_use]
    pub fn judged(&self) -> Option<&[Judged]> {
        self.read().judged.get().map(Vec::as_slice)
    }

    /// The reading. The first caller makes it, and a fault stays for the run.
    ///
    /// # Errors
    ///
    /// The fault in words.
    pub fn get(&self) -> Result<&SharedReading, String> {
        let made = self
            .read()
            .made
            .get_or_init(|| self.make(self.needs, &self.units, None));
        made.as_ref().map_err(Clone::clone)
    }

    fn make(
        &self,
        needs: FactSet,
        units: &[&'static dyn Unit],
        task: OnCount<'_>,
    ) -> Result<SharedReading, String> {
        let words = |error: HarnessError| error.to_string();
        let limits = Limits::gate();
        let set = Arc::clone(self.sources()?);
        let bytes = Checkout::open(&set).map_err(words)?;
        let work = work_for(&set, needs, &limits);
        let head = formats::read_side(&set, SideSet::HEAD, &bytes, &work, limits.threads);
        let base_formats = if needs.has(FactGroup::Base) {
            base_formats(&set, &bytes, needs, &limits)
        } else {
            Err(Reason::UndeclaredFact)
        };
        let bases = (0..).zip(base_formats.iter().flatten());
        let bases = bases.map(|(position, own)| (SideSet::base(position), own));
        // Without them the project knows no manifest, and it says so when an import is asked for.
        let has_imports = needs.has(FactGroup::Imports) || needs.has(FactGroup::Links);
        let settings = std::iter::once((SideSet::HEAD, &head))
            .chain(bases)
            .filter(|_| has_imports)
            .map(|(side, own)| formats::project_settings(own, &set, side))
            .collect();
        let plan = ReadPlan {
            units,
            needs,
            settings,
        };
        let mut reading = engine::read(&set, &bytes, plan, &limits)
            .map_err(|reason| format!("the source files were not read: {reason}"))?;
        // Recheck the checkout after the last source read. Only an independent
        // read of immutable commits may overlap the check. Join before publishing.
        let check = || engine::changed_since(&set).map_err(words);
        let gaps = match task {
            Some(run) => crate::together::alongside(check, || run(&set, reading.counts.tokens)).1,
            None => check(),
        };
        reading.gaps.add(gaps?);
        Ok(SharedReading {
            reading,
            bytes,
            formats: head,
            base_formats,
        })
    }
}

fn base_formats(
    set: &SourceSet,
    bytes: &Checkout,
    needs: FactSet,
    limits: &Limits,
) -> Result<Vec<Formats>, Reason> {
    let bases = set.change.bases.as_ref().map_err(|reason| *reason)?;
    let read = |position| {
        let work = work_for(set, needs, limits);
        formats::read_side(set, SideSet::base(position), bytes, &work, limits.threads)
    };
    Ok((0..bases.len()).map(read).collect())
}

/// The work for the formats of one side. It depends on the files and not on a clock.
fn work_for(set: &SourceSet, needs: FactSet, limits: &Limits) -> Work {
    let files = set.files.iter();
    let sizes = files.filter(|file| FormatKind::of(&file.path).is_some());
    let bytes = sizes.fold(0_u64, |sum, file| sum.saturating_add(file.size));
    let steps = bytes.saturating_mul(limits.steps_per_token);
    Work::new(steps, None, needs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fault_is_found_once_and_stays() {
        let root = PathBuf::from("no-such-folder");
        let cell = ReadingCell::new(root, None, FactSet::ALL, Vec::new());
        let first = cell.get().unwrap_err();
        assert_ne!(first, "");
        assert_eq!(cell.get().unwrap_err(), first);
        assert!(
            cell.first.made.get().is_some(),
            "the second call made nothing"
        );
    }

    #[test]
    fn a_renewed_cell_reads_the_project_again() {
        let cell = ReadingCell::new("no-such-folder".into(), None, FactSet::ALL, Vec::new());
        cell.get().unwrap_err();
        cell.renew();
        assert!(cell.read().made.get().is_none(), "the old answer stays");
        cell.get().unwrap_err();
        let second = std::ptr::from_ref(cell.read());
        cell.renew();
        assert_eq!(std::ptr::from_ref(cell.read()), second, "once in a run");
    }

    #[test]
    fn history_can_use_final_counts_before_the_shared_reading_is_published() {
        let fixture = crate::fixture::Fixture::new("source_history_join");
        fixture.git_init();
        fixture.write("app.py", "result = 1\n");
        fixture.commit("feat: count");
        let cell = ReadingCell::without_rows(fixture.root());
        for cached in [false, true] {
            let mut calls = 0;
            let (shared, tokens) = cell
                .with_counts(RunWhen::Verify, |set, count| {
                    calls += 1;
                    assert_eq!(cell.read().made.get().is_some(), cached);
                    assert_eq!(set.root, fixture.root());
                    count
                })
                .unwrap();
            assert_eq!(calls, 1);
            assert_eq!(tokens, shared.reading.counts.tokens);
            assert!(std::ptr::eq(shared, cell.for_run(RunWhen::Verify).unwrap()));
        }
    }

    #[test]
    fn comparison_needs_the_source_even_when_no_tool_runs() {
        let cell = ReadingCell::new("not-used".into(), None, FactSet::ALL, Vec::new());
        let catalog = crate::measures::Catalog::load().unwrap();
        for row in [
            "breaking-contract",
            "blocking-migration",
            "message-schema-compatibility",
        ] {
            let measure = catalog.find(row).unwrap();
            assert!(cell.has_answer(measure, RunWhen::Schedule), "{row}");
            assert!(!cell.has_answer(measure, RunWhen::Verify));
        }
        assert!(!cell.has_answer(
            catalog.find("type-and-lint-findings").unwrap(),
            RunWhen::Schedule
        ));
    }
}
