# Rust supplement to Quality measures

Status: **Decided**
Owner: the owner
Date: 2026-12-24

Rust rows that add to the standards pack's `docs/standards/quality-measures.md`. Row IDs are shared with the template and never reused. The headings match its section 3, and section 1 explains the columns.

## Rust quality rows

### 3.1 Format, build and lints

Counters: QM-01, a `#[rustfmt::skip]` is visible in review. QM-05 and QM-109, an `#[expect(lint)]` needs a reason (HAR-04) and review reads each one.

Rules these rows check: SEC-04 (QM-109), CODE-41.

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-01 | Lines that `cargo fmt --check` would change | rustfmt | fast | gate | 0 | `fmt` |
| QM-05 | Records with level warning or error in clippy JSON output on the host target, whole lint table, after `-D warnings` | clippy `-D warnings` | fast | gate | 0 | `clippy` |
| QM-109 | `indexing_slicing`, `arithmetic_side_effects`, `as_conversions`, `string_slice` hits. A crate-level `#![deny(...)]` turns them on in crates that `harness/architecture.toml` marks `checked_arithmetic = true`; that it overrides the workspace table is **unverified** until SQ-29. Other crates report through the planned `clippy-arith` | clippy | fast (marked crates), full (report run) | gate | 0 in marked crates | `clippy` |

### 3.2 Size and complexity

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-13 | Type complexity score per written type | clippy `type_complexity` | fast | gate | 200 (this design's choice) | `clippy` |

### 3.4 Structure and API

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-33 | Lines of code with the word `unsafe`, or with an attribute `no_mangle`, `export_name` or `link_section`, in crates without `unsafe = true` | harness | fast | gate | 0 | `unsafe-scope` |

### 3.5 Tests: pass, integrity and hygiene

Counter: QM-39, review reads each `ignore` fence and `invalid_codeblock_attributes` stays on.

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-39 | Failures under `cargo test --doc`; examples fenced `ignore` | `cargo test --doc` | fast, full | gate | 0 failing | `doctest` |

### 3.7 Supply chain and security

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-64 (**Proposed**) | Known vulnerabilities on a fresh database | cargo-deny | full, CI | report | 0 | `rust-audit` |

### 3.18 Limits without a check

Rules name these limits. Review applies them.

| ID | Limit |
| --- | --- |
| QM-08 | Feature powerset: depth 3 |
| QM-09 | Every profile table: `overflow-checks = true` in release |
| QM-137 | Days that the pinned toolchain lags the newest stable Rust release: no fixed limit |
