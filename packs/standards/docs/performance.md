# Performance

Status: **Decided**
Owner: the owner
Date: 2026-12-05

This standard covers speed, memory, size and startup. Only the owner changes a rule. A rule marked **Proposed** is not in force. See QM-73 to QM-79 in [quality-measures.md section 3.8](quality-measures.md#38-performance-and-size) for thresholds. The benchmarks section of `docs/architecture/architecture.md` (docs pack) lists the benchmarks. See the research index (`docs/research/README.md`, docs pack) for the source notes.

**Ir** is the number of instructions that the program executes. An instruction-counting harness measures Ir (Gungraun under Valgrind in the Rust pack). A **hot path** runs on every request or call. `harness/perf.toml` lists these paths. Until the first benchmark exists, no performance step runs. Reviewers check every rule here during that period.

## 1. Counts gate, wall time reports

### PERF-01 Gate on counts, report wall time

- Rule: A gate uses instructions, allocations, bytes or counts. Wall time and RSS gate only against a wide absolute ceiling that a QM row names.
- Checked by: `review`.

### PERF-02 Compare on the same runner in the same job

- Rule: A relative gate builds the pull request and the default branch on one runner image in one CI job. Never compare the result with a value from another machine.
- Checked by: `review`.

### PERF-03 A threshold sits above measured noise

- Rule: Before you use a relative threshold as a gate, run the suite twice on the same unchanged commit. Set the threshold to at least three times the largest change you measure.
- Checked by: `review`.

## 2. The budget file `harness/perf.toml`

`harness/perf.toml` lists the required benchmark IDs, hot paths and heap bounds for each scenario. This is a [protected file](harness.md#8-protected-files). To raise a bound, you need an ADR that the owner accepts (HAR-03). Thresholds stay in quality-measures.md.

## 3. Benchmark design

The count harness runs on Linux CI only. The timing harness runs in the scheduled tier only. The gate reads only the JSON summary from the count harness. It never reads text output.

### PERF-04 Each hot path has a benchmark that keeps its work

- Rule: Give each hot path a benchmark. List its ID in `harness/perf.toml`.
- Checked by: `review`.

Fix the inputs in the benchmark file. Keep the inputs and outputs from the optimizer (for example, with `black_box`). The setup must do none of the work of the hot path.

### PERF-05 A drop over the flag limit gets a second look

- Rule: If the cost of a benchmark falls by more than the QM-74 flag limit, the report flags the result. Reviewers check that the benchmark still does the work. The flag never blocks a change.
- Checked by: `review`.

## 4. Memory

Heap tests use a test-support counting allocator. Each hot path has a zero-allocation test. The test takes a snapshot, runs the path and asserts that there are no new blocks. [QM-75](quality-measures.md#38-performance-and-size) sets the bounds. Bounds can only decrease.

### PERF-06 Heap tests read their bounds from the budget file

- Rule: A heap test reads its bound from `harness/perf.toml` by scenario ID. Never use a literal bound in the test code.
- Checked by: `review`.

## 5. Size and startup

### PERF-07 Size and startup have budgets

- Rule: The size budget covers every shipped binary or bundle in default and full feature builds ([QM-76](quality-measures.md#38-performance-and-size)). Add a QM row for the startup budget in [section 3.8](quality-measures.md#38-performance-and-size). It covers the project's `--version` call and one real end-to-end request.
- Checked by: `review`.

## 6. Tools and data

### PERF-10 One harness per kind, and results stay with us

- Rule: Use only one count harness and one timing harness. The pack names both. Never send results to a hosted service.
- Checked by: `review`.

The Rust pack uses Gungraun and Criterion.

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
