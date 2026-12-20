# Rust supplement to Performance

Status: **Decided**
Owner: the owner
Date: 2026-12-05

Rust rules that add to the standards pack's `docs/standards/performance.md`. Rule IDs are shared with the template and never reused. A rule marked **Proposed** is not in force. The count harness is Gungraun (Valgrind, Linux CI only); the timing harness is Criterion (scheduled tier only).

## 1. Types

### PERF-13 Hot types have a size bound

- Rule (**Proposed**): Each `[type_sizes]` type in `harness/perf.toml` has a test that compares `size_of` with its bound. A rare large enum variant boxes its fields.
- Checked by: `check:clippy (large_enum_variant, result_large_err)`, `review`.

## 2. Async

### PERF-08 No blocking call in async code

- Rule: Async code never calls a blocking API; blocking work goes through `spawn_blocking`. `clippy.toml` lists blocking APIs, such as `std::thread::sleep` and `std::fs` calls, under `disallowed-methods`.
- Checked by: `review`.

The pack's `clippy.toml` starts with `std::thread::sleep` on that list.

## 3. Profiles

### PERF-09 Profiles change only in the budget file

- Rule: `[profile.*]` keys live only in the root `Cargo.toml`, never in a member manifest or `.cargo/config.toml`, with the QM-09 (rust pack quality rows) values. Only the harness sets `RUSTFLAGS`, never CI.
- Checked by: `review`.

The dev profile keeps line tables only, with no debug info for dependencies; `[profile.debugging]` gives the workspace crates full debug info. The pack's `Cargo.toml.fragment` holds these profiles.
