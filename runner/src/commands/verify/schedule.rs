//! Runs the planned steps, those that may overlap at the same time.
//!
//! A step without `parallel = true` runs alone: it waits for all steps before it. The steps between
//! two such steps are a stretch. In a stretch run first the checks that stand before its programs,
//! then the programs, then the other checks. Checks and programs do not mix, because a check can
//! list a file that a program then deletes. There are two exceptions:
//!
//! - The checks in [`early`] start beside the programs. Their result counts only when no file that
//!   they can read changed in that time ([`super::tree`]). Else they run again in their place.
//! - `test-lists` starts programs of the project. It runs beside the marked steps when a marked step
//!   starts the same program, and only after that step. Else it runs alone.
//!
//! The units of one step stay in order: they share its caches and its report. Steps with one
//! report file do not overlap either, or one could read what the other wrote.
//!
//! Rows, times and records keep the plan order.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use super::reports::Shared;
use super::tree::Tree;
use super::{
    BaseLocks, RecordPaths, Reports, Row, RunInput, RunResult, StepTime, expansion, junit,
    link_locations, logs, per_unit, render, run_one, skipped_record, step_log,
};
use crate::checks::inventory_checkout::BaseCheckout;
use crate::checks::measures;
use crate::config::gates::{Action, Overlap, Step};
use crate::config::project::TestList;
use crate::config::quality::QualityFile;
use crate::exit::HarnessError;
use crate::record::{StepRecord, StepState};
use crate::together;
use crate::verify::cancellation;
use crate::verify::plan::{PlannedStep, Verdict};

/// The most steps that run at the same time.
const AT_ONCE: usize = 4;

/// The one check that starts programs of the project, which can write files.
const STARTS_PROGRAMS: &str = "test-lists";

/// How one step ended.
pub(super) struct Ended {
    pub(super) row: Row,
    pub(super) time: StepTime,
    pub(super) record: StepRecord,
}

/// The steps of a group that wait, and what each reads before it starts. A step holds the queue
/// until it is clear whether its program runs, so that these decisions fall in plan order.
pub(super) struct Queue<'q, 'a> {
    /// The units of one step are one job.
    jobs: std::vec::IntoIter<&'q [Waiting<'q>]>,
    /// One for the whole run, because it asks Git once.
    pub(super) locks: &'q mut BaseLocks<'a>,
}

/// The hold of one step on the queue.
pub(super) type Turn<'t, 'q, 'a> = MutexGuard<'t, Queue<'q, 'a>>;

/// A step that runs, and its place in the group.
type Waiting<'a> = (usize, &'a per_unit::Invocation<'a>);

/// A step that ran.
struct Done {
    place: usize,
    ended: Result<Ended, HarnessError>,
}

/// What a step does to the steps around it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Check,
    Program,
    /// `test-lists` beside the marked programs.
    Lister,
    Alone,
}

/// Steps that run together, by their places in the plan.
#[derive(Debug, Default, PartialEq, Eq)]
struct Round {
    places: Vec<usize>,
    /// Checks of a later round that start with this one.
    early: Vec<usize>,
}

impl Round {
    fn of(places: Vec<usize>) -> Self {
        Self {
            places,
            early: Vec::new(),
        }
    }
}

/// What a run says about its checks.
#[derive(Clone, Copy)]
struct Facts {
    /// `test-lists` can run beside the programs.
    lists_beside: bool,
    /// An adapter shares what the step `measures` read.
    has_adapters: bool,
}

/// The kind of a step that runs, `None` for one that does not.
fn kind(invocation: &per_unit::Invocation<'_>, facts: Facts) -> Option<Kind> {
    let planned = &invocation.planned;
    let runs = planned.verdict == Verdict::Run;
    runs.then(|| match (&planned.step.action, planned.step.overlap) {
        (Action::Check(id), _) if id == STARTS_PROGRAMS && facts.lists_beside => Kind::Lister,
        (Action::Check(id), _) if id == STARTS_PROGRAMS => Kind::Alone,
        (Action::Check(_), _) => Kind::Check,
        (Action::Program { .. }, Overlap::Allowed) => Kind::Program,
        (Action::Program { .. }, Overlap::Never) => Kind::Alone,
    })
}

fn program<'a>(invocation: &'a per_unit::Invocation<'_>) -> Option<&'a str> {
    match &invocation.planned.step.action {
        Action::Program { program, .. } => Some(program),
        Action::Check(_) => None,
    }
}

/// True when each list comes from a program that also a marked step of the run starts. Such a
/// lister does the first part of that step, so it writes nothing either that another step reads.
fn lists_beside(lists: &[TestList], steps: &[per_unit::Invocation<'_>]) -> bool {
    let marked = |list: &TestList| {
        let same =
            |own: &&per_unit::Invocation<'_>| program(own) == list.argv.first().map(|a| &**a);
        let mut steps = steps.iter().filter(same).peekable();
        steps.peek().is_some() && steps.all(|own| own.planned.step.overlap == Overlap::Allowed)
    };
    lists.iter().all(marked)
}

/// The checks that can start before the programs have ended: they take long, and they read only
/// files that Git lists. The step `measures` shares what it read with the adapters, so with one of
/// those it waits.
fn early(id: &str, facts: Facts) -> bool {
    match id {
        measures::ID => !facts.has_adapters,
        "duplicates" | "test-integrity" => true,
        _ => false,
    }
}

/// The rounds of a plan. A step that does not run is in none.
fn rounds(root: &Path, steps: &[per_unit::Invocation<'_>], facts: Facts) -> Vec<Round> {
    let mut rounds = Vec::new();
    let mut stretch = Stretch::default();
    for (place, invocation) in steps.iter().enumerate() {
        match kind(invocation, facts) {
            None => {}
            Some(Kind::Alone) => {
                std::mem::take(&mut stretch).end(steps, facts, &mut rounds);
                rounds.push(Round::of(vec![place]));
            }
            Some(Kind::Lister) => stretch.lister = Some(place),
            Some(Kind::Check) if stretch.programs.is_empty() => stretch.before.push(place),
            Some(Kind::Check) => stretch.after.push(place),
            Some(Kind::Program) => stretch.add(root, place, &invocation.planned.step),
        }
    }
    stretch.end(steps, facts, &mut rounds);
    rounds
}

/// The steps between two steps that run alone.
#[derive(Default)]
struct Stretch {
    before: Vec<usize>,
    /// Programs of one part do not share a report.
    programs: Vec<Vec<usize>>,
    /// The reports of the last part, with the step of each.
    files: Vec<(String, Shared)>,
    lister: Option<usize>,
    after: Vec<usize>,
}

impl Stretch {
    fn add(&mut self, root: &Path, place: usize, step: &Step) {
        let (id, shared) = (super::per_unit::base(&step.id), Shared::of(root, step));
        let mut files = self.files.iter();
        let meets = files.any(|(other, earlier)| other != id && earlier.meets(&shared));
        if meets || self.programs.is_empty() {
            self.programs.push(Vec::new());
            self.files.clear();
        }
        self.files.push((id.to_owned(), shared));
        self.programs
            .last_mut()
            .into_iter()
            .for_each(|part| part.push(place));
    }

    fn end(self, steps: &[per_unit::Invocation<'_>], facts: Facts, rounds: &mut Vec<Round>) {
        let mut own = vec![Round::of(self.before)];
        own.extend(self.programs.into_iter().map(Round::of));
        // A lister without a program here runs before the checks, as a program does.
        if self.lister.is_some() && own.len() == 1 {
            own.push(Round::default());
        }
        if let Some(last) = own
            .last_mut()
            .filter(|_| self.lister.is_some() || !self.after.is_empty())
        {
            last.places.extend(self.lister);
            let id = |place: &usize| steps[*place].planned.step.id.as_str();
            let after = self.after.iter().filter(|place| early(id(place), facts));
            last.early = after.copied().collect();
        }
        own.push(Round::of(self.after));
        rounds.extend(own.into_iter().filter(|round| !round.places.is_empty()));
    }
}

/// `jobs` with one job of each program first. Two builds of Cargo wait for each other, and they
/// must not keep the steps of all other programs waiting too.
fn mixed<'q>(jobs: Vec<&'q [Waiting<'q>]>) -> Vec<&'q [Waiting<'q>]> {
    let mut seen = BTreeSet::new();
    let of = |job: &&'q [Waiting<'q>]| job.first().and_then(|step| program(step.1));
    let (mut first, rest): (Vec<_>, Vec<_>) = jobs
        .into_iter()
        .partition(|job| of(job).is_some_and(|program| seen.insert(program)));
    first.extend(rest);
    first
}

/// The row of a step that does not run. A report that lost its input, or that waits for CI, is
/// no reason to stop.
fn not_run(planned: &PlannedStep, quality: &QualityFile) -> Option<Row> {
    let row = render::verdict_row(planned)?;
    if !row.kind.fails() || !render::only_reports(&planned.step, quality) {
        return Some(row);
    }
    let why = row.lines.first().map_or("", String::as_str);
    Some(render::broken_row(&row.id, why))
}

/// The units of one step are one job.
fn jobs_of<'q>(steps: &'q [Waiting<'q>]) -> Vec<&'q [Waiting<'q>]> {
    let id = |step: &Waiting<'q>| super::per_unit::base(&step.1.planned.step.id);
    steps.chunk_by(|a, b| id(a) == id(b)).collect()
}

fn is_lister(invocation: &per_unit::Invocation<'_>) -> bool {
    matches!(&invocation.planned.step.action, Action::Check(id) if id == STARTS_PROGRAMS)
}

fn has_lister(steps: &[Waiting<'_>]) -> bool {
    steps.iter().any(|step| is_lister(step.1))
}

fn join<T>(thread: std::thread::ScopedJoinHandle<'_, T>) -> T {
    match thread.join() {
        Ok(done) => done,
        Err(panic) => std::panic::resume_unwind(panic),
    }
}

/// The running jobs that start the program of a lister. Two copies of it can get in the way of each
/// other, so the lister waits for them.
struct Same<'a> {
    lists: &'a [TestList],
    left: Mutex<usize>,
    ended: Condvar,
}

impl<'a> Same<'a> {
    fn new(lists: &'a [TestList], jobs: &[&[Waiting<'_>]]) -> Self {
        let mut same = Self {
            lists,
            left: Mutex::default(),
            ended: Condvar::new(),
        };
        let left = jobs.iter().filter(|job| same.starts(job)).count();
        same.left = Mutex::new(left);
        same
    }

    /// True when `job` starts the program of a lister.
    fn starts(&self, job: &[Waiting<'_>]) -> bool {
        let name = job.first().and_then(|step| program(step.1));
        let is = |list: &TestList| list.argv.first().is_some_and(|own| Some(&**own) == name);
        self.lists.iter().any(is)
    }

    fn wait(&self) {
        let left = self.left.lock().unwrap_or_else(PoisonError::into_inner);
        let done = self.ended.wait_while(left, |left| *left > 0);
        drop(done.unwrap_or_else(PoisonError::into_inner));
    }
}

/// Counts a job as ended, also when it crashed.
struct Ends<'a>(&'a Same<'a>);

impl Drop for Ends<'_> {
    fn drop(&mut self) {
        let mut left = self.0.left.lock().unwrap_or_else(PoisonError::into_inner);
        *left = left.saturating_sub(1);
        self.0.ended.notify_all();
    }
}

type Observer<'a> = Option<&'a (dyn Fn(&Row) + Sync)>;

struct Runner<'a> {
    observe: Observer<'a>,
    input: &'a RunInput<'a>,
    folders: &'a expansion::Folders<'a>,
    links: link_locations::Console,
    locks: Mutex<BaseLocks<'a>>,
    /// For `test-lists`, made while it waits.
    checkout: Mutex<Option<BaseCheckout>>,
}

pub(super) fn run_steps_in(
    input: &RunInput<'_>,
    records: &RecordPaths<'_>,
    expanded: &[per_unit::Invocation<'_>],
    links: link_locations::Console,
    observe: Observer<'_>,
) -> Result<RunResult, HarnessError> {
    let reports = Reports::before_run(input.root, expanded);
    let input = &RunInput {
        reports: Some(&reports),
        ..*input
    };
    let runner = Runner {
        observe,
        input,
        folders: &input.expansion.folders(),
        links,
        locks: Mutex::new(BaseLocks::new(input.root, input.context.merge_base)),
        checkout: Mutex::default(),
    };
    let facts = Facts {
        lists_beside: lists_beside(&input.context.policy.test_list, expanded),
        has_adapters: !super::asking::adapters(input.planned).is_empty(),
    };
    let mut ended: Vec<Option<Ended>> = expanded.iter().map(|_| None).collect();
    crate::output::live::begin(
        expanded
            .iter()
            .filter(|item| kind(item, facts).is_some())
            .count(),
    );
    let mut started = None;
    for round in rounds(input.root, expanded, facts) {
        cancellation::check()?;
        for done in runner.round(expanded, &round, &mut started)? {
            let step = done.ended?;
            logs::write_record_in(folder_of(input, records, &step.record.step), &step.record)?;
            ended[done.place] = Some(step);
        }
    }
    let mut rows = Vec::new();
    let mut walls = Vec::new();
    let mut records_found = Vec::new();
    for (invocation, done) in expanded.iter().zip(ended) {
        let planned = &invocation.planned;
        if let Some(step) = done {
            walls.push(step.time);
            rows.push(step.row);
            records_found.push(step.record);
        } else if let Some(row) = not_run(planned, input.quality) {
            let folder = folder_of(input, records, &planned.step.id);
            logs::write_record_in(folder, &skipped_record(planned))?;
            rows.push(row);
        }
        // Else the branch removed the step: it does not run and writes no record.
        if planned.gate_diff {
            let row = render::gate_diff_row(&planned.step.id, input.gate_diff_reason);
            rows.push(row);
        }
    }
    Ok(RunResult {
        rows,
        walls,
        records: records_found,
        wall: input.started.elapsed(),
    })
}

/// The folder for the record of the step `id`.
fn folder_of<'a>(input: &RunInput<'_>, records: &'a RecordPaths<'_>, id: &str) -> &'a Path {
    if input.report_only || input.report_steps.iter().any(|step| step == id) {
        &records.report
    } else {
        &records.gate
    }
}

/// Checks that ran beside the programs, and the files as they were before the checks read them.
struct Early {
    before: Option<Tree>,
    /// The files after the last program.
    after: Option<Tree>,
    done: Vec<Done>,
}

impl Runner<'_> {
    /// Runs the steps of one round and returns them in plan order. `started` holds the checks that
    /// an earlier round started for this one.
    fn round(
        &self,
        steps: &[per_unit::Invocation<'_>],
        round: &Round,
        started: &mut Option<Early>,
    ) -> Result<Vec<Done>, HarnessError> {
        let waiting = |places: &[usize]| -> Vec<Waiting<'_>> {
            places.iter().map(|&place| (place, &steps[place])).collect()
        };
        let mut own = waiting(&round.places);
        for (_, invocation) in &own {
            junit::check_id(&invocation.planned.step)?;
        }
        let mut done = Vec::new();
        let has_programs = own.iter().any(|step| program(step.1).is_some());
        if !has_programs && let Some(early) = started.take() {
            done = self.still_valid(early);
            own.retain(|(place, _)| done.iter().all(|valid| valid.place != *place));
        }
        let early = waiting(&round.early);
        let jobs = || mixed(jobs_of(&own));
        if early.is_empty() {
            done.extend(self.run(jobs(), &self.locks, self.observe));
        } else {
            let programs = || self.run(jobs(), &self.locks, self.observe);
            let (checks, ended) = together::both(|| self.early(&early), programs);
            done.extend(ended);
            *started = Some(checks);
        }
        let settle = || match self.input.reuse {
            Some(reuse) if has_programs => reuse.settle(),
            Some(reuse) if has_lister(&own) => reuse.list_later(),
            _ => {}
        };
        match started.as_mut().filter(|_| !early.is_empty()) {
            // Both look at the files that the programs left, and neither writes one.
            Some(checks) => {
                (checks.after, ()) = together::both(|| Tree::read(self.input.root), settle);
            }
            None => settle(),
        }
        done.sort_by_key(|done| done.place);
        Ok(done)
    }

    fn early(&self, checks: &[Waiting<'_>]) -> Early {
        // First of all, so that no check reads a file that is not looked at.
        let now = std::time::SystemTime::now();
        let before = Tree::read(self.input.root).filter(|tree| tree.is_settled(now));
        let locks = Mutex::new(BaseLocks::new(self.input.root, None));
        let done = match before {
            // These answers can be discarded. Only announce them after validation.
            Some(_) => self.run(jobs_of(checks), &locks, None),
            None => Vec::new(),
        };
        Early {
            before,
            after: None,
            done,
        }
    }

    /// The results of `early` when they are those that the checks would give now. An error counts
    /// for nothing: the check then runs again and says it in its place.
    fn still_valid(&self, early: Early) -> Vec<Done> {
        let is_same = early.before.is_some() && early.before == early.after;
        if is_same && early.done.iter().all(|done| done.ended.is_ok()) {
            if let Some(show) = self.observe {
                for step in early
                    .done
                    .iter()
                    .filter_map(|done| done.ended.as_ref().ok())
                {
                    crate::output::live::accepted(&step.time.step, step.time.wall_ms);
                    show(&step.row);
                }
            }
            return early.done;
        }
        if let Some(cell) = self.input.context.reading {
            cell.renew();
        }
        Vec::new()
    }

    /// Runs `jobs`, at most [`AT_ONCE`] at the same time. No step starts after one that stopped
    /// on an error.
    fn run(
        &self,
        jobs: Vec<&[Waiting<'_>]>,
        locks: &Mutex<BaseLocks<'_>>,
        observe: Observer<'_>,
    ) -> Vec<Done> {
        let threads = jobs.len().min(AT_ONCE);
        let mut locks = locks.lock().unwrap_or_else(PoisonError::into_inner);
        let same = Same::new(&self.input.context.policy.test_list, &jobs);
        let queue = Mutex::new(Queue {
            jobs: jobs.into_iter(),
            locks: &mut locks,
        });
        let stopped = AtomicBool::new(false);
        let work = || self.work(&queue, &stopped, &same, observe);
        if threads < 2 {
            return work();
        }
        std::thread::scope(|scope| {
            let running: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
            running.into_iter().flat_map(join).collect()
        })
    }

    fn work(
        &self,
        queue: &Mutex<Queue<'_, '_>>,
        stopped: &AtomicBool,
        same: &Same<'_>,
        observe: Observer<'_>,
    ) -> Vec<Done> {
        let lock = || queue.lock().unwrap_or_else(PoisonError::into_inner);
        let mut done = Vec::new();
        loop {
            let mut turn = lock();
            let Some(job) = turn.jobs.next() else {
                return done;
            };
            let _ends = same.starts(job).then(|| Ends(same));
            let mut first = Some(turn);
            for (place, invocation) in job {
                let own_turn = first.take().unwrap_or_else(lock);
                if stopped.load(Ordering::Relaxed) {
                    return done;
                }
                let own_turn = if is_lister(invocation) {
                    // It is the last job, and nobody else waits for the queue.
                    drop(own_turn);
                    self.check_out();
                    same.wait();
                    lock()
                } else {
                    own_turn
                };
                let id = &invocation.planned.step.id;
                if observe.is_some() {
                    crate::output::live::started(id);
                }
                let ended = self.step(invocation, own_turn, self.input.run_dir);
                if let Some(show) = observe {
                    crate::output::live::ended(id);
                    let _observed = ended.as_ref().map(|result| show(&result.row));
                }
                if ended.is_err() {
                    stopped.store(true, Ordering::Relaxed);
                }
                done.push(Done {
                    place: *place,
                    ended,
                });
            }
        }
    }

    /// Makes the checkout of the merge base for `test-lists`. No program of the project starts.
    fn check_out(&self) {
        let context = self.input.context;
        let base = context
            .merge_base
            .filter(|_| !context.policy.test_list.is_empty());
        let made = base.and_then(|base| BaseCheckout::new(self.input.root, base));
        *self.checkout.lock().unwrap_or_else(PoisonError::into_inner) = made;
    }

    fn step(
        &self,
        invocation: &per_unit::Invocation<'_>,
        turn: Turn<'_, '_, '_>,
        run_dir: &Path,
    ) -> Result<Ended, HarnessError> {
        cancellation::check()?;
        let begun = std::time::Instant::now();
        let input = RunInput {
            run_dir,
            ..*self.input
        };
        let output = step_log::StepLog::new(run_dir, &invocation.planned.step, self.links);
        let step = &invocation.planned.step;
        let run = || {
            let start = (self.folders, turn);
            let ready = is_lister(invocation).then(|| self.checkout.lock());
            let ready = ready.map(|ready| ready.unwrap_or_else(PoisonError::into_inner).take());
            let given = (self.left(), ready.flatten());
            run_one(&input, invocation, start, given, output)
        };
        if !render::only_reports(step, input.quality) {
            return run();
        }
        // Not even a crash of a report stops a run.
        let why = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)) {
            Ok(Ok(ended)) => return Ok(ended),
            Ok(Err(error)) => error.to_string(),
            Err(_) => "the check crashed".to_owned(),
        };
        cancellation::check()?;
        Ok(Ended {
            row: render::broken_row(&step.id, &why),
            time: StepTime::of(&step.id, begun.elapsed()),
            record: StepRecord::new(&step.id, StepState::Unknown),
        })
    }

    /// The time before the deadline of the tier.
    fn left(&self) -> Option<Duration> {
        let deadline = self.input.deadline?;
        Some(deadline.saturating_sub(self.input.started.elapsed()))
    }
}
