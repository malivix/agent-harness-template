//! Runs one function on several threads.

use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread;

use super::super::Work;
use super::super::answer::Reason;

/// A reader calls itself for each level of a file. This is far more than 256 levels need.
const STACK_BYTES: usize = 8 << 20;

/// What the threads gave.
pub(in crate::engine) struct Finished<T> {
    /// The results, in no order that says something.
    pub(in crate::engine) results: Vec<T>,
    /// A thread ended with a panic, and its result is lost.
    pub(in crate::engine) is_broken: bool,
}

/// Calls `work` on up to `threads` threads at once, and here when the system gives none. So `work`
/// must take its tasks from a queue that all share.
pub(in crate::engine) fn on_threads<T: Send>(
    threads: usize,
    work: &(dyn Fn() -> T + Sync),
) -> Finished<T> {
    thread::scope(|scope| {
        let start = |_| {
            let builder = thread::Builder::new().stack_size(STACK_BYTES);
            builder.spawn_scoped(scope, work).ok()
        };
        let started: Vec<_> = (0..threads.max(1)).map_while(start).collect();
        if started.is_empty() {
            return Finished {
                results: vec![work()],
                is_broken: false,
            };
        }
        let count = started.len();
        let results = started.into_iter().filter_map(|own| own.join().ok());
        let results: Vec<T> = results.collect();
        Finished {
            is_broken: results.len() < count,
            results,
        }
    })
}

/// How many files a thread takes at once. A list for each file alone would cost more than it saves.
const RUN: usize = 32;

/// Makes something of each run of files, on up to `threads` threads, and gives it in the order of
/// the files. `count` is the number of files, and `start` makes what one thread needs for itself.
///
/// The steps come from `work`. All threads together get as many as one alone, so neither the
/// result nor [`Reason::WorkLimit`] depends on their number.
///
/// # Errors
///
/// The one of `make`, or [`Reason::Unreadable`] when a thread was lost.
pub(crate) fn in_runs<S, T: Send>(
    (threads, count): (usize, usize),
    work: &Work,
    start: impl Fn() -> S + Sync,
    make: impl Fn(Range<usize>, &mut S, &Work) -> Result<T, Reason> + Sync,
) -> Result<Vec<T>, Reason> {
    let threads = threads.clamp(1, count.div_ceil(RUN).max(1));
    // Each may take all that is left. The sum is checked behind it.
    let parts: Vec<Work> = (0..threads).map(|_| work.part(work.left())).collect();
    let (parts, next) = (Mutex::new(parts), AtomicUsize::new(0));
    let one = || {
        let part = parts.lock().unwrap_or_else(PoisonError::into_inner).pop();
        let part = part.ok_or(Reason::Unreadable)?;
        let mut own = start();
        let mut made = Vec::new();
        loop {
            let run = next.fetch_add(1, Ordering::Relaxed);
            let first = run.saturating_mul(RUN);
            if first >= count {
                return Ok((made, part.spent()));
            }
            let files = first..count.min(first + RUN);
            made.push((run, make(files, &mut own, &part)?));
        }
    };
    let finished = if threads == 1 {
        Finished {
            results: vec![one()],
            is_broken: false,
        }
    } else {
        on_threads(threads, &one)
    };
    if finished.is_broken {
        return Err(Reason::Unreadable);
    }
    let mut all = Vec::with_capacity(count.div_ceil(RUN));
    for result in finished.results {
        let (made, spent) = result?;
        work.draw(spent)?;
        all.extend(made);
    }
    all.sort_unstable_by_key(|(run, _)| *run);
    Ok(all.into_iter().map(|(_, made)| made).collect())
}

#[cfg(test)]
mod tests {
    use super::super::super::facts::FactSet;
    use super::*;

    fn squares(threads: usize, steps: u64) -> (Result<Vec<usize>, Reason>, u64) {
        let work = Work::new(steps, None, FactSet::default());
        let made = in_runs(
            (threads, 1_000),
            &work,
            || (),
            |files, (), part| {
                part.draw(files.len() as u64)?;
                Ok(files.map(|file| file * file).collect::<Vec<_>>())
            },
        );
        (made.map(|runs| runs.concat()), work.spent())
    }

    #[test]
    fn the_number_of_threads_changes_neither_the_order_nor_the_limit() {
        let all: Vec<usize> = (0..1_000).map(|file| file * file).collect();
        for threads in [0, 1, 2, 7, 64] {
            assert_eq!(squares(threads, 1_000), (Ok(all.clone()), 1_000));
            assert_eq!(squares(threads, 999).0, Err(Reason::WorkLimit));
        }
    }

    #[test]
    fn no_files_make_nothing() {
        let work = Work::new(0, None, FactSet::default());
        let made = in_runs((4, 0), &work, || (), |_, (), _| Ok(1));
        assert_eq!(made, Ok(Vec::new()));
    }
}
