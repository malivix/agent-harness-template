//! Two pieces of work at the same time.

/// Run an independent read beside the caller's work. If no worker can
/// start, finish the caller's work first and do the read here.
pub(crate) fn alongside<T: Send, U>(
    read: impl Fn() -> T + Sync,
    work: impl FnOnce() -> U,
) -> (U, T) {
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new().spawn_scoped(scope, &read);
        let result = work();
        let answer = match worker {
            Ok(reader) => reader
                .join()
                .unwrap_or_else(|cause| std::panic::resume_unwind(cause)),
            Err(_) => read(),
        };
        (result, answer)
    })
}

/// What `first` and `second` give. `first` gets its own thread. A panic of it goes on here.
pub(crate) fn both<A: Send, B>(
    first: impl FnOnce() -> A + Send,
    second: impl FnOnce() -> B,
) -> (A, B) {
    std::thread::scope(|scope| {
        let first = scope.spawn(first);
        let second = second();
        let first = first.join();
        let first = first.unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        (first, second)
    })
}
