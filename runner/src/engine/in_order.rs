//! Bounded parallel reads in input order.

/// `work` for each item, in the order of the items, on at most `threads` threads.
pub(crate) fn in_order<T: Sync, R: Send>(
    items: &[T],
    threads: usize,
    minimum: usize,
    work: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    let size = items.len().div_ceil(threads.max(1)).max(minimum.max(1));
    let run = |part: &[T]| part.iter().map(&work).collect::<Vec<R>>();
    if items.len() <= size {
        return run(items);
    }
    std::thread::scope(|scope| {
        let started: Vec<_> = items
            .chunks(size)
            .map(|part| {
                let thread = std::thread::Builder::new();
                (part, thread.spawn_scoped(scope, move || run(part)))
            })
            .collect();
        let mut all = Vec::with_capacity(items.len());
        for (part, thread) in started {
            // Without a thread, or after a fault in it, the part is done here.
            let done = thread.ok().and_then(|thread| thread.join().ok());
            all.extend(done.unwrap_or_else(|| run(part)));
        }
        all
    })
}
