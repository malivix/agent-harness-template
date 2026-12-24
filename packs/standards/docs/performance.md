# Performance

Status: **Decided**
Owner: the owner
Date: 2026-12-05

A **hot path** runs on every request or call. The protected file `harness/perf.toml` lists the hot paths, the required benchmark IDs and the heap bounds. A higher bound needs an ADR the owner accepts.

Until the first benchmark exists, no performance step runs. [Section 3.18](quality-measures.md#318-limits-without-a-check) of the measures holds the limits.

### PERF-01 Gate on counts, report wall time

- Rule: A gate uses instructions, allocations, bytes or counts. Wall time and RSS gate only against a wide absolute ceiling that a QM row names.

### PERF-02 Compare on the same runner in the same job

- Rule: A relative gate builds the pull request and the default branch on one runner image in one CI job. Never compare with a value from another machine.

### PERF-03 A threshold sits above measured noise

- Rule: Before a relative threshold gates, run the suite twice on one unchanged commit. Set it to at least three times the largest change you measure.

### PERF-04 Each hot path has a benchmark that keeps its work

- Rule: Fix the benchmark's inputs in its file, keep inputs and outputs from the optimizer (`black_box` in Rust), and do none of the hot path's work in the setup.

### PERF-05 A drop over the flag limit gets a second look

- Rule: When a cost falls by more than the QM-74 limit, reviewers check that the benchmark still does the work. The flag never blocks a change.

### PERF-06 Heap tests read their bounds from the budget file

- Rule: A heap test uses a counting allocator and reads its bound by scenario ID. Each hot path has a zero-allocation test. Bounds only decrease.

### PERF-07 Size and startup have budgets

- Rule: The size budget covers every shipped binary or bundle in default and full feature builds (QM-76). The project adds a QM row for the startup time of its `--version` call and one real end-to-end request.

### PERF-10 One harness per kind, and results stay with us

- Rule: Use only the pack's count harness, on Linux CI, and its timing harness, in the scheduled tier (Gungraun and Criterion in Rust). Never send results to a hosted service.
