# Rust supplement to Async code

Status: **Decided**
Owner: the owner
Date: 2026-12-05

Rust rules that add to the standards pack's `docs/standards/async.md`. Rule IDs are shared with the template and never reused. Related Rust rules: CODE-24 (pure crates), PERF-08 (no blocking), TEST-15 (lock models).

| Term | Rust meaning |
| --- | --- |
| task holder | A `JoinSet`, a `TaskTracker` or an awaited `JoinHandle`. |

## 1. Where these rules apply

No tokio in pure crates (the layers with `core = true` or no `io` in `harness/architecture.toml`).

| Layer | Spawns through | Waits through | Rules here |
| --- | --- | --- | --- |
| pure layers (such as types, core, ports) | `Spawner` port | `Timer` port, `first_of` | ASYNC-02, ASYNC-03, ASYNC-05, ASYNC-08, ASYNC-10 |
| I/O layers (such as adapters, faces, bin) | `JoinSet`, `TaskTracker` | `tokio::time::timeout`, `select!`, ports | all |

`first_of(operation, timer)` drops the loser, so cancel safety applies there too. The tokio and reqwest `clippy.toml` bans and the cargo-deny `wrappers` keep tokio out of pure crates; add them with the first pure crate.

## 2. Checks for template rules

| Template rule | Rust check |
| --- | --- |
| ASYNC-05 | `tokio::time::timeout`, the `Timer` port or `first_of`; one `reqwest` client builder |
| ASYNC-06 | `check:clippy (disallowed_methods)` bans unbounded channel constructors |

## 3. Task holders

### ASYNC-01 Every task has a task holder

- Rule: Each spawned task has a task holder: a `JoinSet` when results matter, a `TaskTracker` plus an ASYNC-03 token for many short tasks, or a `JoinHandle` awaited in the same function. Only the bin's `Spawner` module calls `tokio::spawn`, with an `#[expect]` and a reason. Never drop a `JoinHandle` or an unpolled future.
- Checked by: `check:clippy (disallowed_methods, let_underscore_future)`, `review`.

## 4. Cancellation

### ASYNC-02 Only cancel-safe futures go in a select loop

- Rule: A future that `select!` or `first_of` can drop is cancel safe, or made once outside the loop and polled by `&mut`. Public async functions in I/O layers document `# Cancel safety`. A frame half read at cancel is dropped whole, never parsed.
- Checked by: `review`.

Not cancel safe, per the tokio docs: `read_exact`, `read_to_end`, `read_to_string`, `write_all`, `Mutex::lock`, `RwLock::read`, `RwLock::write`, `Semaphore::acquire`, `Notify::notified`.

### ASYNC-03 Stop by token, at the next await

- Rule: Each long-running task takes a `CancellationToken`, or child, from its task holder and selects on `token.cancelled()` beside its work. On cancel it ends its unit, sends its closing message and returns. A pure crate gets the cancel signal through its deadline.
- Checked by: `review`.

A cancelled request that may have reached the other side is reported as uncertain and never resent.

## 5. Locks and futures

### ASYNC-07 No guard of any kind lives across an await

- Rule: No lock guard, `RefCell` borrow or `clippy.toml`-listed guard lives across an `.await`. I/O crates use `std::sync::Mutex` for short non-awaiting sections, and `tokio::sync::Mutex` only when the guard must cross an await, never inside a `select!` branch.
- Checked by: `check:clippy (await_holding_lock, await_holding_refcell_ref, await_holding_invalid_type)`.

### ASYNC-08 Public futures are Send and small

- Rule: Public async functions and port futures are `Send`, asserted by a compile-time test (`fn assert_send<T: Send>(_: &T) {}`) in each public crate. Box a future above the `large_futures` limit. An `async fn` with no `.await` is a plain `fn`.
- Checked by: `check:test`, `check:clippy (future_not_send, large_futures, unused_async)`.

### ASYNC-09 Blocking work is bounded and never stalls shutdown

- Rule: `spawn_blocking` work has a deadline inside the closure and checks a stop flag between steps. Runtime shutdown uses `shutdown_timeout` with the project's drain deadline, never an open wait.
- Checked by: `review`.

### ASYNC-10 Pure crates spawn and wait only through ports

- Rule: Pure-layer crates spawn only through `Spawner`, wait only through `Timer` and `first_of`, and name no runtime type. Tests use a fake clock and a fake spawner.
- Checked by: `review`.
