# Performance

Status: **Decided**
Owner: the owner
Date: 2026-12-05

How the project measures speed, memory, size and startup. Only the owner changes a rule. A rule marked **Proposed** is not in force. Thresholds: [quality-measures.md section 3.8](quality-measures.md#38-performance-and-size), QM-73 to QM-79. Benchmark list: the benchmarks section of [architecture.md](../architecture/architecture.md). Background research: [quality-performance.md](../research/background/quality-performance.md).

Terms: **Ir** is instructions executed, counted by an instruction-counting harness (Gungraun under Valgrind in the rust pack). A **hot path** runs on every request or call and is listed in `harness/perf.toml`. Until the first benchmark exists, no perf step runs and every rule here is review.

## 1. Counts gate, wall time reports

### PERF-01 Gate on counts, report wall time

- Rule: A gate uses instructions, allocations, bytes or counts. Wall time and RSS gate only against a wide absolute ceiling that a QM row names.
- Checked by: `review`.

### PERF-02 Compare on the same runner in the same job

- Rule: A relative gate builds the pull request and the default branch on one runner image in one CI job, never against a number stored from another machine.
- Checked by: `review`.

### PERF-03 A threshold sits above measured noise

- Rule: Before a relative threshold gates, run the suite twice on an unchanged commit; the threshold is at least three times the largest change seen.
- Checked by: `review`.

## 2. The budget file `harness/perf.toml`

`harness/perf.toml` holds the required benchmark IDs, the hot-path list and the heap bounds per scenario. It is a [protected file](harness.md#8-protected-files), and a raised bound needs an owner-accepted ADR (HAR-03). Thresholds stay in quality-measures.md.

## 3. Benchmark design

The count harness runs on Linux CI only. The timing harness runs in the scheduled tier only. The gate reads the count harness's JSON summary, never text.

### PERF-04 Each hot path has a benchmark that keeps its work

- Rule: Each hot path has a benchmark with its ID in `harness/perf.toml`, inputs fixed in the benchmark file and kept from the optimizer (such as `black_box`) with the outputs. Its setup does none of the path's work.
- Checked by: `review`.

### PERF-05 A drop over the flag limit gets a second look

- Rule: When a benchmark gets cheaper by more than the QM-74 flag limit, the report flags it and review confirms the work still runs; the flag never gates.
- Checked by: `review`.

## 4. Memory

Heap tests use a test-support counting allocator. A hot path has a zero-allocation test: snapshot, run, assert no new blocks. [QM-75](quality-measures.md#38-performance-and-size) owns the bounds; bounds only fall.

### PERF-06 Heap tests read their bounds from the budget file

- Rule: A heap test reads its bound from `harness/perf.toml` by scenario ID, never from a literal in test code.
- Checked by: `review`.

## 5. Size and startup

### PERF-07 Size and startup have budgets

- Rule: The size budget covers every shipped binary or bundle in default and full feature builds ([QM-76](quality-measures.md#38-performance-and-size)). The startup budget covers the project's `--version` call and one real end-to-end request, in a QM row the project adds to [section 3.8](quality-measures.md#38-performance-and-size).
- Checked by: `review`.

## 6. Tools and data

### PERF-10 One harness per kind, and results stay with us

- Rule: One count harness and one timing harness, both named by the pack (Gungraun and Criterion in the rust pack); no other benchmark harness enters the project, and no result goes to a hosted service.
- Checked by: `review`.

## Rules in language packs

| ID | Pack |
| --- | --- |
| PERF-08 | rust (`packs/rust/standards/performance.md`) |
| PERF-09 | rust (`packs/rust/standards/performance.md`) |
| PERF-13 | rust (`packs/rust/standards/performance.md`) |

## Retired IDs

IDs are never reused ([STD-01](README.md#std-01-one-prefix-per-file-ids-never-reused)).

| ID | Title | Why |
| --- | --- | --- |
| PERF-11 | A cost claim has a two-size count test | Proposed, never approved, and no plan or ADR named it. |
| PERF-12 | A fuzz run caps the time and size of each input | Proposed, never approved, and no plan or ADR named it. |
