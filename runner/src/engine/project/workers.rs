//! Runs one function on several threads.

use std::thread;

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
