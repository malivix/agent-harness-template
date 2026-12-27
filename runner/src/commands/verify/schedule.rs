//! Runs the planned steps, those that may overlap at the same time.
//!
//! Consecutive steps of one kind form a group: built-in checks, which only read, or program steps
//! with `parallel = true`. Each other step is a group of its own, so it waits for all steps before
//! it. Checks and programs never mix, because a check can list a file that a program then deletes.
//! The units of one step stay in order: they share its caches and its report. Steps with one
//! report file do not overlap either, or one could read what the other wrote.
//!
//! Rows, times and records keep the plan order.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::reports::Shared;
use super::{
    BaseLocks, RecordPaths, Reports, Row, RunInput, RunResult, StepTime, expansion, junit,
    link_locations, logs, per_unit, render, run_one, skipped_record, step_log,
};
use crate::config::gates::{Action, Overlap};
use crate::exit::HarnessError;
use crate::record::StepRecord;
use crate::verify::cancellation;
use crate::verify::plan::Verdict;

/// The most steps that run at the same time.
const AT_ONCE: usize = 4;

/// The one check that starts programs of the project, which can write files.
const STARTS_PROGRAMS: &str = "test-lists";

/// The tests that never ended in a step that stopped at its time limit.
fn stopped_at(row: &Row) -> Option<&[String]> {
    let (title, tests) = row.shown.problems.first()?.lists.first()?;
    (title == render::ENDLESS).then_some(tests)
}

/// How one step ended.
pub(super) struct Ended {
    pub(super) row: Row,
    pub(super) time: StepTime,
    pub(super) record: StepRecord,
    /// The step or the tier ran out of time while it ran.
    pub(super) timed_out: bool,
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

/// A step that ran, and when.
struct Done {
    place: usize,
    begun: Instant,
    end: Instant,
    ended: Result<Ended, HarnessError>,
}

impl Done {
    /// True when a program of `others` ran at some moment of this step.
    fn overlapped(&self, others: &[Self]) -> bool {
        others.iter().any(|other| {
            let ran = other.ended.as_ref().is_ok_and(|ended| !ended.time.reused);
            ran && other.place != self.place && other.begun < self.end && self.begun < other.end
        })
    }
}

/// What a step does to the group around it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Check,
    Program,
    Alone,
}

/// The kind of a step that runs, `None` for one that does not.
fn kind(invocation: &per_unit::Invocation<'_>) -> Option<Kind> {
    let planned = &invocation.planned;
    let runs = planned.verdict == Verdict::Run;
    runs.then(|| match (&planned.step.action, planned.step.overlap) {
        (Action::Check(id), _) if id == STARTS_PROGRAMS => Kind::Alone,
        (Action::Check(_), _) => Kind::Check,
        (Action::Program { .. }, Overlap::Allowed) => Kind::Program,
        (Action::Program { .. }, Overlap::Never) => Kind::Alone,
    })
}

/// How many steps from the front of `rest` form the next group. A step that does not run belongs
/// to any group. The units of a step without the key are groups of their own too.
fn group_size(root: &Path, rest: &[per_unit::Invocation<'_>]) -> usize {
    let mut group = None;
    let mut files: Vec<(&str, Shared)> = Vec::new();
    for (at, invocation) in rest.iter().enumerate() {
        let Some(own) = kind(invocation) else {
            continue;
        };
        if group.is_some_and(|group| group != own || own == Kind::Alone) {
            return at;
        }
        let step = &invocation.planned.step;
        let (id, shared) = (base(&step.id), Shared::of(root, step));
        if files
            .iter()
            .any(|(other, earlier)| *other != id && earlier.meets(&shared))
        {
            return at;
        }
        files.push((id, shared));
        group = Some(own);
    }
    rest.len()
}

/// The configured ID of a step, which all its units share.
fn base(id: &str) -> &str {
    id.split_once('@').map_or(id, |(id, _)| id)
}

struct Runner<'a> {
    input: &'a RunInput<'a>,
    folders: &'a expansion::Folders<'a>,
    links: link_locations::Console,
    locks: Mutex<BaseLocks<'a>>,
}

pub(super) fn run_steps_in(
    input: &RunInput<'_>,
    records: &RecordPaths<'_>,
    expanded: &[per_unit::Invocation<'_>],
    links: link_locations::Console,
) -> Result<RunResult, HarnessError> {
    let reports = Reports::before_run(input.root, expanded);
    let input = &RunInput {
        reports: Some(&reports),
        ..*input
    };
    let runner = Runner {
        input,
        folders: &input.expansion.folders(),
        links,
        locks: Mutex::new(BaseLocks::new(input.root, input.context.merge_base)),
    };
    let mut rows = Vec::new();
    let mut walls = Vec::new();
    let mut records_found = Vec::new();
    let mut rest = expanded;
    while !rest.is_empty() {
        cancellation::check()?;
        let (group, after) = rest.split_at(group_size(input.root, rest));
        rest = after;
        let mut ended = runner.group(group)?.into_iter().peekable();
        for (place, invocation) in group.iter().enumerate() {
            let planned = &invocation.planned;
            let folder = if input.report_only || input.report_steps.contains(&planned.step.id) {
                &records.report
            } else {
                &records.gate
            };
            if let Some(done) = ended.next_if(|done| done.place == place) {
                let step = done.ended?;
                logs::write_record_in(folder, &step.record)?;
                walls.push(step.time);
                rows.push(step.row);
                records_found.push(step.record);
            } else if let Some(row) = render::verdict_row(planned) {
                logs::write_record_in(folder, &skipped_record(planned))?;
                rows.push(row);
            }
            // Else the branch removed the step: it does not run and writes no record.
            if planned.gate_diff {
                let row = render::gate_diff_row(&planned.step.id, input.gate_diff_reason);
                rows.push(row);
            }
        }
    }
    Ok(RunResult {
        rows,
        walls,
        records: records_found,
        wall: input.started.elapsed(),
    })
}

impl Runner<'_> {
    /// Runs the steps of one group and returns them in plan order.
    fn group(&self, group: &[per_unit::Invocation<'_>]) -> Result<Vec<Done>, HarnessError> {
        for invocation in group {
            junit::check_id(&invocation.planned.step)?;
        }
        let waiting: Vec<Waiting<'_>> = group
            .iter()
            .enumerate()
            .filter(|(_, invocation)| kind(invocation).is_some())
            .collect();
        let id = |step: &Waiting<'_>| base(&step.1.planned.step.id).to_owned();
        let jobs: Vec<_> = waiting.chunk_by(|a, b| id(a) == id(b)).collect();
        let mut done = self.run(jobs, self.input.run_dir);
        done.sort_by_key(|done| done.place);
        self.repeat_alone(&waiting, &mut done)?;
        Ok(done)
    }

    /// Runs `jobs`, at most [`AT_ONCE`] at the same time. No step starts after one that stopped
    /// on an error.
    fn run(&self, jobs: Vec<&[Waiting<'_>]>, run_dir: &Path) -> Vec<Done> {
        let threads = jobs.len().min(AT_ONCE);
        let mut locks = self.locks.lock().unwrap_or_else(PoisonError::into_inner);
        let queue = Mutex::new(Queue {
            jobs: jobs.into_iter(),
            locks: &mut locks,
        });
        let stopped = AtomicBool::new(false);
        let work = || self.work(&queue, &stopped, run_dir);
        let done = if threads < 2 {
            work()
        } else {
            std::thread::scope(|scope| {
                let running: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
                running
                    .into_iter()
                    .flat_map(|thread| match thread.join() {
                        Ok(done) => done,
                        Err(panic) => std::panic::resume_unwind(panic),
                    })
                    .collect()
            })
        };
        if let Some(reuse) = self.input.reuse {
            reuse.settle();
        }
        done
    }

    fn work(
        &self,
        queue: &Mutex<Queue<'_, '_>>,
        stopped: &AtomicBool,
        run_dir: &Path,
    ) -> Vec<Done> {
        let lock = || queue.lock().unwrap_or_else(PoisonError::into_inner);
        let mut done = Vec::new();
        loop {
            let mut turn = lock();
            let Some(job) = turn.jobs.next() else {
                return done;
            };
            let mut first = Some(turn);
            for (place, invocation) in job {
                let own_turn = first.take().unwrap_or_else(lock);
                if stopped.load(Ordering::Relaxed) {
                    return done;
                }
                let begun = Instant::now();
                let ended = self.step(invocation, own_turn, run_dir);
                if ended.is_err() {
                    stopped.store(true, Ordering::Relaxed);
                }
                done.push(Done {
                    place: *place,
                    begun,
                    end: Instant::now(),
                    ended,
                });
            }
        }
    }

    fn step(
        &self,
        invocation: &per_unit::Invocation<'_>,
        turn: Turn<'_, '_, '_>,
        run_dir: &Path,
    ) -> Result<Ended, HarnessError> {
        cancellation::check()?;
        let input = RunInput {
            run_dir,
            ..*self.input
        };
        let output = step_log::StepLog::new(run_dir, &invocation.planned.step, self.links);
        run_one(
            &input,
            invocation,
            (self.folders, turn),
            self.left(),
            output,
        )
    }

    /// The time before the deadline of the tier.
    fn left(&self) -> Option<Duration> {
        let deadline = self.input.deadline?;
        Some(deadline.saturating_sub(self.input.started.elapsed()))
    }

    /// Its neighbours can be why a step ran out of time, so it gets a second run on its own. Its
    /// files go to another folder, because a part of the first run can still write.
    fn repeat_alone(&self, waiting: &[Waiting<'_>], done: &mut [Done]) -> Result<(), HarnessError> {
        for at in 0..done.len() {
            let late = done[at].ended.as_ref().is_ok_and(|ended| ended.timed_out);
            if !late || self.left() == Some(Duration::ZERO) || !done[at].overlapped(done) {
                continue;
            }
            let run_dir = self.input.run_dir.join("alone");
            std::fs::create_dir_all(&run_dir).map_err(|error| HarnessError::Environment {
                what: format!("cannot make {}: {error}", run_dir.display()),
                install: "check that the checkout folder is writable".to_owned(),
            })?;
            let own = waiting.iter().filter(|step| step.0 == done[at].place);
            let own: Vec<_> = own.copied().collect();
            for mut again in self.run(vec![own.as_slice()], &run_dir) {
                if let (Ok(second), Ok(first)) = (&mut again.ended, &done[at].ended) {
                    let note = "note: timed out beside other steps, so it ran again alone";
                    second.row.lines.splice(1..1, [note.to_owned()]);
                    let said = second_try(&first.row, &second.row);
                    second.row.shown.notes.push(said);
                    second.time.wall_ms += first.time.wall_ms;
                }
                done[at].ended = again.ended;
            }
        }
        Ok(())
    }
}

/// What the screen says about a step that ran again alone after `first`.
fn second_try(first: &Row, second: &Row) -> String {
    if !second.kind.fails() {
        return "it ran twice: it hit its time limit beside other checks and passed alone"
            .to_owned();
    }
    let said = "this was the second try, with no other check running";
    let tests = stopped_at(second);
    if tests.is_some() && tests == stopped_at(first) {
        return format!("{said}; the first stopped at the same tests");
    }
    said.to_owned()
}
