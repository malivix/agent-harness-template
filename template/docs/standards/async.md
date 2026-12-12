# Async code

Status: **Decided**
Owner: the owner
Date: 2026-12-05

These rules apply to concurrent and asynchronous code in any language. Only the owner changes a rule. See [CODE-08](code.md#code-08-bound-everything) for named limits. The pack supplement covers task holders, cancellation, locks and the runtime.

| Term | Meaning |
| --- | --- |
| task holder | The value that can wait for a task and stop it. |
| cancel safe | An early drop or cancellation causes no data loss. |
| outside wait | A wait for a network, child process, socket, pipe, file lock or caller response. |

## 1. Deadlines and queues

### ASYNC-05 Every outside wait has a deadline

- Rule: Set a deadline for each outside wait. Use the timeout mechanism of the language or a timer port in pure code. Identify the wait and its limit in each deadline error.
- Checked by: `pack:test-all`, `review`.

Create HTTP clients only with the single project builder. Set connection and read timeouts.

### ASYNC-06 Channels are bounded and full means wait or refuse

- Rule: Set a finite capacity for each channel with a named constant. When the channel is full, wait within the deadline or return a typed error. Never drop a message without counting and logging the reason.
- Checked by: `review`.

### ASYNC-11 Retries go through one helper with a budget

- Rule: Use one helper module for all retries. Retry only operations marked safe to repeat.
- Checked by: `review`.

Use backoff and jitter. Respect the named attempt limit and the deadline of the caller. Count and log each retry.

## Rules in language packs

| ID | Pack |
| --- | --- |
| ASYNC-01, ASYNC-02, ASYNC-03 | rust (`packs/rust/standards/async.md`) |
| ASYNC-07, ASYNC-08, ASYNC-09, ASYNC-10 | rust (`packs/rust/standards/async.md`) |

## Not in the template

| ID | Why |
| --- | --- |
| ASYNC-04 | The shutdown order of one product's daemon and gateway. |
