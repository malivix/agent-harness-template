//! The step `measures`: reads the project once and judges all due rows. It only reports.
//!
//! `examined` is the count of source files that were read, of those that may get a finding. The
//! judged rows stay in the [`ReadingCell`] for the profile.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::change_view::ChangeFacts;
use super::{CheckContext, CheckOutput, ProjectFacts, ReadingCell, SharedReading, past_runs};
use crate::engine::answer::{Gap, Outcome, Reason};
use crate::engine::facts::{FactGroup, FactSet, SideSet, SourceSet};
use crate::engine::{BitSet, History, HistoryScope, Limits, Reading, Work, history};
use crate::exit::HarnessError;
use crate::fixture::{FixtureReport, run_planted};
use crate::measures::history::{FIXES, OF_YEAR};
use crate::measures::{Catalog, Judged, Row, RunWhen, Runs, UNITS, ViewParts, is_changed, run};
use crate::profile::Results;
use crate::record::StepRecord;
use crate::store::{Store, StoreMode};

/// The name of the check. `render` knows it, because its row has rules of its own.
pub const ID: &str = "measures";

/// The unit whose rows look at the runs before this one.
const RUN_RECORDS: &str = "run_records";

/// The time for the step. What is not judged by then is unknown.
const TIME: Duration = Duration::from_secs(20);

/// The time for the rows that are judged after the last step.
const LATE_TIME: Duration = Duration::from_secs(5);

/// Runs the engine for all due rows.
///
/// # Errors
///
/// When the run made no engine. A project that cannot be read is no error of the run: the row of
/// the step then says why.
pub fn run(ctx: &CheckContext<'_>) -> Result<CheckOutput, HarnessError> {
    let limits = Limits::report(Instant::now() + TIME);
    let when = when_of(ctx);
    let Some(cell) = ctx.reading else {
        return Err(HarnessError::Usage("this run has no engine".to_owned()));
    };
    let judge = || -> Result<_, String> {
        let project = cell.project(when)?;
        let rows = due_rows(&project.catalog, when);
        let read = || {
            if needs_commits(&rows) {
                cell.with_counts(when, |set, tokens| change_commits(set, tokens, &limits))
            } else {
                Ok((cell.for_run(when)?, Err(Reason::UndeclaredFact)))
            }
        };
        let (shared, commits) = read_with_change(ctx, cell, project, when, read)?;
        let mut notes = Vec::new();
        let past = Past::read(ctx, (cell, project, shared), when, (&limits, &mut notes));
        let judged = judge_with((shared, project), past, &rows, &limits, &commits);
        let judged = judged.map_err(|reason| reason.text().to_owned())?;
        Ok((shared, project, judged, notes))
    };
    let (shared, project, judged, notes) = match judge() {
        Ok(all) => all,
        Err(fault) => return Ok(broken(&fault)),
    };
    let mut output = read_files(&shared.reading);
    let fault = project.fault.as_ref();
    let fault = fault.map(|fault| format!("; the settings of the project do not count: {fault}"));
    let mut note = summary(&judged) + &fault.unwrap_or_default();
    for own in notes {
        note.push_str("; ");
        note.push_str(&own);
    }
    output.note = Some(note.replace(char::is_control, " "));
    cell.keep_judged(judged);
    Ok(output)
}

/// The comparison with Git needs the base and the project's settings, but no
/// result of the source analysis. Both the step and the final view reuse it.
fn read_with_change<T>(
    ctx: &CheckContext<'_>,
    cell: &ReadingCell,
    project: &ProjectFacts,
    when: RunWhen,
    read: impl FnOnce() -> T,
) -> T {
    let Some(base) = ctx.merge_base else {
        return read();
    };
    if !project
        .catalog
        .find(FIXES)
        .is_some_and(|row| is_due(row, when))
    {
        return read();
    }
    let change = || cell.read_change(ctx, base);
    crate::together::alongside(change, read).0
}

/// Nothing was read. The row is then unknown and ends the run: the engine is broken.
fn broken(fault: &str) -> CheckOutput {
    CheckOutput {
        note: Some(fault.replace(char::is_control, " ")),
        ..CheckOutput::default()
    }
}

/// The run that the checks belong to.
pub(crate) fn when_of(ctx: &CheckContext<'_>) -> RunWhen {
    if ctx.reading.is_some_and(|cell| cell.includes_scheduled) {
        RunWhen::Schedule
    } else if ctx.ci {
        RunWhen::Ci
    } else {
        RunWhen::Verify
    }
}

/// True for a row that has to be answered in the run `when`. A planned one has no answer.
pub(super) fn is_due(row: &Row, when: RunWhen) -> bool {
    run::is_due(row, when) && row.is_built()
}

/// The rows that the built-in steps of a run judge, planned ones too: they are unknown.
pub(super) fn due_rows(catalog: &Catalog, when: RunWhen) -> Vec<&Row> {
    let rows = catalog.rows().iter();
    rows.filter(|row| run::is_due_in_step(row, when)).collect()
}

/// What Git says beyond the files and the commits of the change.
#[derive(Clone, Copy, Debug)]
struct Past<'a> {
    year: Result<&'a History, Reason>,
    fixes: Result<&'a [String], Reason>,
}

impl<'a> Past<'a> {
    /// Reads what the rows of the run `when` ask for, also those after the last step, which take it
    /// from the cell. `notes` gets the faults of the store.
    fn read(
        ctx: &CheckContext<'_>,
        (cell, project, shared): (&'a ReadingCell, &ProjectFacts, &SharedReading),
        when: RunWhen,
        (limits, notes): (&Limits, &mut Vec<String>),
    ) -> Self {
        let catalog = &project.catalog;
        let is_asked = |id: &str| catalog.find(id).is_some_and(|row| is_due(row, when));
        let year = if OF_YEAR.iter().any(|id| is_asked(id)) {
            cell.year(
                &work_of_commits(shared.reading.counts.tokens, limits),
                |faults| *notes = faults,
            )
        } else {
            Err(Reason::UndeclaredFact)
        };
        let fixes = if is_asked(FIXES) {
            let base = ctx.merge_base.ok_or(Reason::NoMergeBase);
            let change =
                base.and_then(|base| cell.read_change(ctx, base).ok_or(Reason::Unreadable));
            change.map(ChangeFacts::fixes)
        } else {
            Err(Reason::UndeclaredFact)
        };
        Self { year, fixes }
    }
}

/// Judge an adapter whose items are joined to the files of the real change.
pub(crate) fn judge_lookup(
    input: (&SharedReading, &ProjectFacts),
    row: &Row,
    evidence: &crate::adapters::Evidence,
) -> Result<Judged, Reason> {
    let limits = Limits::report(Instant::now() + LATE_TIME);
    let commits = Err(Reason::UndeclaredFact);
    let past = Past {
        year: Err(Reason::UndeclaredFact),
        fixes: Err(Reason::UndeclaredFact),
    };
    let parts = ViewParts {
        evidence: std::slice::from_ref(evidence),
        ..parts(input, &commits, past)
    };
    run::run(&parts, &[row], &limits)?
        .pop()
        .ok_or(Reason::NotBuilt)
}

/// Judges `rows`, none of which looks at past commits, on the reading of the run.
#[cfg(test)]
pub(crate) fn judge_rows(
    input: (&SharedReading, &ProjectFacts),
    rows: &[&Row],
    limits: &Limits,
) -> Result<Vec<Judged>, Reason> {
    let past = Past {
        year: Err(Reason::UndeclaredFact),
        fixes: Err(Reason::UndeclaredFact),
    };
    judge_with(input, past, rows, limits, &commits(input.0, rows, limits))
}

/// Judges `rows` on the reading of the run.
///
/// # Errors
///
/// As [`run::run`].
fn judge_with(
    (shared, project): (&SharedReading, &ProjectFacts),
    past: Past<'_>,
    rows: &[&Row],
    limits: &Limits,
    commits: &Result<History, Reason>,
) -> Result<Vec<Judged>, Reason> {
    let parts = parts((shared, project), commits, past);
    run::run(&parts, rows, limits)
}

/// The commits of the change, when a row asks for them. They need no store.
fn commits(shared: &SharedReading, rows: &[&Row], limits: &Limits) -> Result<History, Reason> {
    if !needs_commits(rows) {
        return Err(Reason::UndeclaredFact);
    }
    let read = &shared.reading;
    change_commits(&read.sources, read.counts.tokens, limits)
}

fn needs_commits(rows: &[&Row]) -> bool {
    rows.iter().any(|row| {
        row.facts.has(FactGroup::History) && !OF_YEAR.contains(&row.id.0) && row.is_built()
    })
}

fn change_commits(set: &SourceSet, tokens: u64, limits: &Limits) -> Result<History, Reason> {
    let store = Store::open(Path::new(""), StoreMode::Off);
    let work = work_of_commits(tokens, limits);
    history(set, HistoryScope::ThisChange, &store, &work)
}

fn work_of_commits(steps: u64, limits: &Limits) -> Work {
    let steps = steps.saturating_mul(limits.steps_per_token);
    let facts = FactSet::of(&[FactGroup::History]);
    Work::new(steps.saturating_add(1_000_000), limits.deadline, facts)
}

/// All that a unit can look at before the last step has ended.
fn parts<'a>(
    (shared, project): (&'a SharedReading, &'a ProjectFacts),
    commits: &'a Result<History, Reason>,
    past: Past<'a>,
) -> ViewParts<'a> {
    ViewParts {
        catalog: project
            .fault
            .is_none()
            .then_some(&project.catalog)
            .ok_or(Reason::UnknownForm),
        reading: &shared.reading,
        bytes: &shared.bytes,
        history: commits.as_ref().map_err(|reason| *reason),
        patches: None,
        year: past.year,
        fixes: past.fixes,
        formats: Ok(&shared.formats),
        base_formats: shared.base_formats.as_deref().map_err(|reason| *reason),
        declared: project.declared.as_ref().map_err(|reason| *reason),
        base_declared: project.base_declared.as_deref().map_err(|reason| *reason),
        marks: project.marks.as_deref().map_err(|reason| *reason),
        task: project.task.as_ref().map_err(|reason| *reason),
        // These exist only after the last step.
        fixtures: Err(Reason::UndeclaredFact),
        evidence: &[],
        runs: Err(Reason::UndeclaredFact),
    }
}

/// What a run knows when its last step has ended.
#[derive(Debug)]
pub(crate) struct AfterRun<'a> {
    judged: Vec<Judged>,
    project: &'a ProjectFacts,
    unread: Vec<Gap>,
    aside: Vec<Arc<Path>>,
}

impl AfterRun<'_> {
    pub(crate) fn results(&self) -> Results<'_> {
        Results {
            judged: &self.judged,
            catalog: &self.project.catalog,
            unread: &self.unread,
            aside: &self.aside,
            fault: self.project.fault.as_deref(),
        }
    }
}

/// All judged rows of a run whose steps have ended with `steps`, in the order of the catalog.
/// `None` when the step `measures` judged nothing and no check offered an answer.
pub(crate) fn judge_after<'a>(
    ctx: &CheckContext<'a>,
    steps: &[StepRecord],
) -> Option<AfterRun<'a>> {
    let cell = ctx.reading?;
    let evidence = cell.evidence();
    let early = cell.judged();
    if early.is_none() && !evidence.iter().any(|own| own.request.is_empty()) {
        return None;
    }
    let when = when_of(ctx);
    let (shared, project) = (cell.for_run(when).ok()?, cell.project(when).ok()?);
    let limits = Limits::report(Instant::now() + LATE_TIME);
    let catalog = &project.catalog;
    // Somebody can name a check whose rows are due in no plain run. Then its answer is judged.
    let is_offered = |row: &Row| evidence.iter().any(|own| own.is_offered_for(row.id.0));
    let is_late = |row: &&Row| {
        let is_late = run::is_due(row, when) && !run::is_due_in_step(row, when);
        (early.is_some() && is_late) || is_offered(row)
    };
    let rows: Vec<&Row> = catalog.rows().iter().filter(is_late).collect();
    let asks_past = |row: &&Row| {
        (row.unit.0 == RUN_RECORDS
            || (row.unit.0 == "questions" && row.facts.has(FactGroup::Sessions))
            || (row.unit.0 == "people_records"
                && row.facts.has_any(&[FactGroup::Runs, FactGroup::Sessions])))
            && is_due(row, when)
    };
    let past = if rows.iter().any(asks_past) {
        past_runs::read(ctx, cell, project, &shared.reading.sources.change)
    } else {
        Err(Reason::UndeclaredFact)
    };
    let runs = Runs {
        steps: steps.to_vec(),
        past,
    };
    let needs_fixtures = |row: &Row| is_due(row, when) && row.facts.has(FactGroup::Fixtures);
    let fixtures = if rows.iter().any(|row| needs_fixtures(row)) {
        fixtures(ctx.root)
    } else {
        Err(Reason::UndeclaredFact)
    };
    let commits = commits(shared, &rows, &limits);
    // The step has said what is wrong with the store.
    let input = (cell, project, shared);
    let of_git = Past::read(ctx, input, when, (&limits, &mut Vec::new()));
    let parts = ViewParts {
        fixtures: fixtures.as_ref().map_err(|reason| *reason),
        evidence: &evidence,
        runs: Ok(&runs),
        ..parts((shared, project), &commits, of_git)
    };
    let late = run::run(&parts, &rows, &limits).ok()?;
    let place = |judged: &Judged| catalog.rows().iter().position(|row| row.id == judged.row);
    let mut all: Vec<Judged> = early.into_iter().flatten().cloned().chain(late).collect();
    all.sort_by_cached_key(place);
    Some(AfterRun {
        judged: all,
        project,
        unread: read_files(&shared.reading).unread,
        aside: left_out(&shared.reading),
    })
}

/// How each row does on its planted fault. The cases are those that this runner was built with, so
/// nothing in `root` decides what is written or started. A project that is not the runner has no
/// row to prove, and its report is empty.
fn fixtures(root: &Path) -> Result<FixtureReport, Reason> {
    if !is_the_runner(root) {
        return Ok(FixtureReport::default());
    }
    let report = run_planted(UNITS).map_err(|_error| Reason::Unreadable)?;
    if report.rows.is_empty() {
        return Err(Reason::NoProbe);
    }
    Ok(report)
}

/// True for the repository of the runner. Another project can claim to be it. That does no harm:
/// what it then learns is true for the runner.
fn is_the_runner(root: &Path) -> bool {
    let path = root.join("runner").join("Cargo.toml");
    // A link can lead to a pipe or a device, which never ends.
    let meta = path.symlink_metadata();
    let is_text = meta.is_ok_and(|own| own.is_file() && own.len() <= Limits::FILE_BYTES as u64);
    let text = is_text.then(|| std::fs::read_to_string(path).ok());
    let manifest = text
        .flatten()
        .and_then(|text| text.parse::<toml::Table>().ok());
    let name = manifest
        .as_ref()
        .and_then(|manifest| manifest.get("package")?.get("name")?.as_str());
    name == Some(env!("CARGO_PKG_NAME"))
}

/// How many source files were to be read at the head and what was not read. Files that a tool
/// wrote are left out: no row reports something in them. So is a link that the change left alone:
/// it has no code of its own.
fn read_files(reading: &Reading) -> CheckOutput {
    let set = &reading.sources;
    let mut expected = BitSet::default();
    for (id, file) in set.numbered() {
        let is_source = file.language.is_some() && file.side.has(SideSet::HEAD);
        let is_empty = file.look.is_link() && !is_changed(file);
        if is_source && file.class.may_get_finding() && !is_empty {
            expected.insert(id.0);
        }
    }
    let records = reading.head.records().iter().map(|record| record.file.0);
    let mut read: BitSet = records.filter(|&id| expected.contains(id)).collect();
    let mut unread = Vec::new();
    for (id, gap) in &reading.gaps.files {
        if expected.contains(id.0) {
            read.remove(id.0);
            unread.push(gap.clone());
        }
    }
    CheckOutput {
        examined: read.len(),
        expected: Some(expected.len()),
        unread,
        ..CheckOutput::default()
    }
}

/// The changed source files that a tool wrote.
fn left_out(reading: &Reading) -> Vec<Arc<Path>> {
    let files = reading.sources.files.iter();
    let files = files.filter(|file| {
        let is_source = file.language.is_some() && file.side.has(SideSet::HEAD);
        is_source && is_changed(file) && !file.class.may_get_finding()
    });
    files.map(|file| Arc::clone(&file.path)).collect()
}

/// How many rows have an answer, by its kind. There is no total: a row that is not built is no
/// better than one that is clear.
fn summary(judged: &[Judged]) -> String {
    let (mut found, mut clear, mut none_new) = (0, 0, 0);
    let (mut unknown, mut not_built) = (0, 0);
    for row in judged {
        match &row.outcome {
            Outcome::Found { .. } => found += 1,
            Outcome::Clear { .. } | Outcome::Unchanged { .. } => clear += 1,
            Outcome::NoneNew { .. } => none_new += 1,
            Outcome::Unknown { why, .. } if why.contains(&Reason::NotBuilt) => not_built += 1,
            Outcome::Unknown { .. } => unknown += 1,
            Outcome::NotHere => {}
        }
    }
    format!(
        "rows: {found} found, {clear} clear, {none_new} with nothing new, {unknown} unknown, \
         {not_built} not built"
    )
}

#[cfg(test)]
mod tests;
