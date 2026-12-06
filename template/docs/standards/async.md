# Async code

Status: **Decided**
Owner: the owner
Date: 2026-12-05

Rules for concurrent and asynchronous code in any language. Only the owner changes a rule. Owned elsewhere: [CODE-08](code.md#code-08-bound-everything) (named limits). The pack supplement owns task holders, cancellation, locks and the runtime rules of its language.

| Term | Meaning |
| --- | --- |
| task holder | The value that can wait for a task and stop it. |
| cancel safe | Loses no data if dropped or cancelled early. |
| outside wait | A wait on network, child process, socket, pipe, file lock or caller answer. |

## 1. Deadlines and queues

### ASYNC-05 Every outside wait has a deadline

- Rule: Each outside wait has a deadline, through the language's timeout form or a timer port in pure code. HTTP clients come only from the project's one client builder, with connect and read timeouts. A deadline error names the wait and the limit.
- Checked by: `pack:test-all`, `review`.

### ASYNC-06 Channels are bounded and full means wait or refuse

- Rule: Every channel has a named-constant capacity; never unbounded. On full, the sender waits under its deadline or returns a typed error, never dropping a message without a counted, logged reason.
- Checked by: `review`.

### ASYNC-11 Retries go through one helper with a budget

- Rule: Retry only through the one retry helper module, only operations marked safe to repeat, with backoff and jitter, a named attempt limit and the caller's deadline. Count and log each retry.
- Checked by: `review`.

## Rules in language packs

| ID | Pack |
| --- | --- |
| ASYNC-01, ASYNC-02, ASYNC-03 | rust (`packs/rust/standards/async.md`) |
| ASYNC-07, ASYNC-08, ASYNC-09, ASYNC-10 | rust (`packs/rust/standards/async.md`) |

## Not in the template

| ID | Why |
| --- | --- |
| ASYNC-04 | The shutdown order of one product's daemon and gateway. |
