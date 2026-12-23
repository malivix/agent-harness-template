# Async code

Status: **Decided**
Owner: the owner
Date: 2026-12-05

These rules apply to concurrent code in any language.

### ASYNC-05 Every outside wait has a deadline

- Rule: Set a deadline for each wait on a network, child process, socket, pipe, file lock or caller. The deadline error names the wait and its limit. Pure code uses a timer port.
- Checked by: `pack:test-all`, `review`.

Create HTTP clients only with the one project builder, which sets connection and read timeouts.

### ASYNC-06 Channels are bounded and full means wait or refuse

- Rule: Give each channel a finite capacity in a named constant. When it is full, wait within the deadline or return a typed error. Count and log each dropped message with its reason.

### ASYNC-11 Retries go through one helper with a budget

- Rule: Use one helper module for all retries, only for operations marked safe to repeat. It uses backoff and jitter, keeps the named attempt limit and the caller's deadline, and counts and logs each retry.
