# Rust supplement to Testing

Status: **Decided**
Owner: the owner
Date: 2026-12-05

Rust rules and checks that add to the standards pack's `docs/standards/testing.md`. Rule IDs are shared with the template and never reused.

## 1. Rust forms of template rules

| Template rule | Rust form |
| --- | --- |
| Layers | unit tests in the same file, in `#[cfg(test)] mod tests`; integration tests in `tests/`; run by nextest |
| TEST-02 | no bare `is_ok()` or `is_some()`; `#[should_panic(expected = "...")]` and `?` on the code under test count. `check:clippy (assertions_on_result_states, assertions_on_constants)` |
| TEST-03 | a new `#[ignore]` is a test-integrity signal |
| TEST-05 | `tempfile` or `assert_fs` |
| TEST-08 | `insta` `.snap` files and `trycmd` `.trycmd` cases; redact with insta filters |
| TEST-11 | profiles in `.config/nextest.toml` |
| TEST-12 | cargo-mutants, skips in `.cargo/mutants.toml` |
| TEST-09 | `proptest` and `cargo-fuzz`; `proptest-regressions/` and `fuzz/corpus/` are append-only |
| TEST-14 | `trycmd` cases |

## 2. Concurrency

### TEST-15 Concurrency primitives get model checks

- Rule: Prefer a std or tokio primitive. A hand-written lock or atomic structure has a loom or shuttle test before it merges.
- Checked by: `review`.
