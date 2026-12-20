# Rust supplement to Quality measures

Status: **Decided**
Owner: the owner
Date: 2026-12-05

Rust rows that add to the standards pack's `docs/standards/quality-measures.md`. Row IDs are shared with the template and never reused. The group headings match the template's section 3, and the column meanings are in its section 1.1. `harness` in a Tool cell is an own check in the runner, built with the `syn` parser where named.

## Rust quality rows

Change for QM-68, **Decided** in the source project: cargo-vet reports first and gates before the first public binary; its ratchet waits for SQ-19.

### 3.1 Format, build and lints

Counters: QM-01, a `#[rustfmt::skip]` is visible in review. QM-05 and QM-109, an `#[expect(lint)]` needs a reason (HAR-04) and review reads each one.

Rules these rows check: SEC-04 (QM-09, QM-109), PERF-09, CODE-41.

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-01 | Lines that `cargo fmt --check` would change | rustfmt | fast | gate | 0 | `fmt` |
| QM-05 | Records with level warning or error in clippy JSON output on the host target, whole lint table, after `-D warnings` | clippy `-D warnings` | fast | gate | 0 | `clippy` |
| QM-109 | `indexing_slicing`, `arithmetic_side_effects`, `as_conversions`, `string_slice` hits. A crate-level `#![deny(...)]` turns them on in crates that `harness/architecture.toml` marks `checked_arithmetic = true`; that it overrides the workspace table is **unverified** until SQ-29. Other crates report through the planned `clippy-arith` | clippy | fast (marked crates), full (report run) | gate | 0 in marked crates | `clippy` |

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-02 | `Cargo.toml` key order | cargo-sort | `manifest-order` | M1 |
| QM-03 | Toolchain, `rust-version` and clippy `msrv` agree | harness | `toolchain-sync` | M1 |
| QM-04 | Every crate inherits the lint table | harness | `lint-tables` | M1 |
| QM-06 | Warnings per target triple | clippy | `clippy-targets` | M1 |
| QM-07 | Builds with each feature alone | cargo-hack | `features` | M1 |
| QM-08 | Feature powerset, depth 3 | cargo-hack | `features-powerset` | M1 |
| QM-09 | Keys of every profile table, `overflow-checks = true` in release | harness | `profiles` | M1 |

### 3.2 Size and complexity

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-13 | Type complexity score per written type | clippy `type_complexity` | fast | gate | 200 (this design's choice) | `clippy` |

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-19 | New `macro_rules!` outside the allow list | syn harness | `macros` | M1 |
| QM-20 | Macro token share, generic and lifetime load, blanket impls, alias depth | syn harness | `macros` | never |

### 3.3 Duplication, dead code and debt

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-25 | Unused and misplaced dependencies, unlinked files | Cargo lints `unused_dependencies`, `unused_workspace_dependencies`; cargo-shear | `deps-unused` | M1 |
| QM-26 | Workspace-wide unused `pub` items | cargo-hawk | `unused-pub` | never |

### 3.4 Structure and API

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-33 | `unsafe` blocks, functions and impls, counted by syn, in crates without `unsafe = true` | harness | fast | gate | 0 | `unsafe-scope` |

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-34 | Module cycles inside a crate; limit 0 new | cargo-modules | `modules` | SQ-06 |
| QM-36 | Public API surface delta | cargo-public-api, nightly | `public-api` | ADR |
| QM-37 | Semver breaks | cargo-semver-checks | `semver` | ADR |
| QM-133 | API shape rules on crates marked `published = true`: private struct fields, `#[non_exhaustive]` on types that can grow, sealed traits, `Send + Sync + 'static` errors | syn harness | `api-rules` | ADR |
| QM-199 (**Proposed**) | Port traits used both as `dyn` and as a generic bound; limit 0 mixed ports | syn harness | `port-dispatch` | ADR, after the M1 baseline shows the false hits |

### 3.5 Tests: pass, integrity and hygiene

Counter: QM-39, review reads each `ignore` fence and `invalid_codeblock_attributes` stays on.

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-39 | Failures under `cargo test --doc`; examples fenced `ignore` | `cargo test --doc` | fast, full | gate | 0 failing | `doctest` |

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-201 (**Proposed**) | Tests outside a test module: clippy `tests_outside_test_module` | clippy | `clippy` | the owner's yes, then M1 |

### 3.6 Test strength and input space

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-54 | Branch coverage | cargo-llvm-cov, nightly | `branch-coverage` | never |
| QM-58 | Undefined behavior in unsafe crates | Miri, nightly | `miri` | the milestone that adds the first unsafe crate |

### 3.7 Supply chain and security

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-68 | Audit coverage: exemption count; limit exemptions never rise once the ratchet starts | cargo-vet | `vet` | SQ-19, then the first public binary |
| QM-137 | Days the pinned toolchain lags the newest stable Rust release | harness over the Rust release channel manifest | `toolchain-age` | never |

### 3.8 Performance and size

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-78 | Slow polls in async integration tests; limit 0 polls over 10 ms; ratio at 50 microseconds | tokio-metrics | `perf-async` | ADR |

### 3.9 Docs, prose, CLI output and logs

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-84 | rustdoc warnings; docs on public items | `cargo doc` with `-D warnings`; `missing_docs` | `rustdoc`, `clippy` | M1 |
| QM-85 | Doc coverage and example coverage percent; doc comments that echo the item name | rustdoc show-coverage, nightly; harness | `doc-coverage` | never |
| QM-130 | Public futures in adapter, face and bin crates, and port methods that return `BoxFuture`, carry a `# Cancel safety` rustdoc section; limit 0 missing | syn harness | `cancel-docs` | M2 |

### 3.14 Clarity

Parts of the **Proposed** `clarity` rows. Exceptions go in the `clarity_allow` key of `harness/architecture.toml` (template quality-measures.md section 1.9 schema). Items inside a trait impl are exempt where the trait fixes the name or signature.

- QM-170: (a) an `Option<bool>` parameter or field; (b) a `Fn(bool)`, `FnMut(bool)` or `FnOnce(bool)` in a signature; (c) unused; (d) a `fn` named `validate*`, `check*`, `verify*`, `ensure*` or `is_valid*` that returns `bool` or `Result<(), _>`, report only.
- QM-171: (a) a `bool` field or a `fn` returning `bool` without `is_`, `has_` or `can_`; (b) a name whose last word is on the vague list: `data`, `info`, `tmp`, `temp`, `val`, `value`, `obj`, `item`, `thing`, `stuff`, `util`, `helper`, `manager`, `handler`, `process`, `handle`, `do`, `run`; (c) a number named with a unit stem (`timeout`, `delay`, `interval`, `ttl`, `deadline`) and no unit suffix; (d) name words missing from `harness/words.txt`, the writing.md glossary and the CODE-25 short forms; (e) a `pub` field or parameter ending in `_id`, `_path`, `_url`, `_ms`, `_secs`, `_bytes` or `_count` with a bare `String`, `&str` or number type.
- QM-172, in non-test code: (a) an `Err(_)` or `Err(_name)` pattern; (b) a `map_err` closure whose one parameter is `_` or starts with `_`; (c) `if let Ok`, `while let Ok` or `let Ok(..) = .. else`, report only.
- QM-173: (a) the count of `!` plus `!=` per `if`, `while` or guard condition, over a start value; an `if` with no `else` whose body exits is exempt; (b) a bool name with `not`, `no`, `non`, `disable`, `without` or `never` as a whole word; (c) a struct with a `bool` and an `Option` field whose names share a word; (d) a variant named `Unknown`, `Other`, `Invalid` or `Default` beside other variants.

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-169 (**Proposed**) | Identifier length: names at or below the `min_ident_chars` threshold, outside its allow list; limit threshold 1; allow list `["i"]`; 0 hits | clippy `min_ident_chars` | `clippy` | M1, after SQ-47 and an owner decision |
| QM-170 (**Proposed**) | Bool-shaped and check-shaped items: parts (a) and (b), and the report part (d) | syn harness | `clarity` | (a) and (b) M1, after SQ-47; (d) never |
| QM-171 (**Proposed**) | Name shape, parts (a) to (e) | syn harness | `clarity` | (a) M1, after SQ-47; (b) to (e) never |
| QM-172 (**Proposed**) | Dropped errors outside tests, parts (a) to (c) | syn harness | `clarity` | (a) and (b) M1, after SQ-47; (c) never |
| QM-173 (**Proposed**) | Condition and state shape, parts (a) to (d) | syn harness | `clarity` | never |

### 3.15 Design patterns

Parts of the **Proposed** `patterns` rows. The allow lists `deref`, `shared_cell`, `single_impl_trait`, `newtype` and `string_param`, the blocking-call list, the word list and the `wire` flag are new keys of `harness/architecture.toml`.

- QM-177: (a) `Rc<RefCell<..>>`, aliases and single-field newtypes over it, outside `shared_cell`; (b) a public `fn` return or public struct field that is `impl Deref` or a `std::sync`, `tokio::sync` or `parking_lot` guard, unless the type has a `deref` entry; (c) a count of `Arc<Mutex<` and `Arc<RwLock<` paths, report only.
- QM-178: workspace traits with fewer than two `impl` blocks, outside `single_impl_trait`.
- QM-179: (a) `unwrap`, `expect`, `panic!`, `todo!`, an assert macro or a listed blocking call in `fn drop` or a same-file function it calls; (b) a `Drop` type without `#[must_use]`, report only.
- QM-180, outside `newtype`: (a) a `pub struct` whose one field is `pub`; (b) `pub type X = T` with T a primitive or `String`; (c) a type with a fallible constructor that derives `Deserialize` without `serde(try_from)`.
- QM-181: (a) a `String`, `&str` or `Cow<str>` parameter or field whose name holds `kind`, `mode`, `status`, `state`, `level`, `format`, `action`, `op` or `phase`, outside `string_param`; (b) a `match` with 3 or more string-literal arms, report only; crates with `wire = true` are exempt from (b).

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-175 (**Proposed**) | `impl Deref`, `impl DerefMut` and `Deref` or `DerefMut` derives for a type missing from the `deref` allow list | syn harness | `patterns` | M1 |
| QM-176 (**Proposed**) | Clone-family calls per crate in non-test code | syn harness | `patterns` | never |
| QM-177 (**Proposed**) | (a) `Rc<RefCell<` outside the allow list; (b) public functions that return a lock guard or `impl Deref`, and public structs with a lock guard field; (c) shared lock paths per crate; limit (a), (b) 0; (c) none | syn harness | `patterns` | M1 (a, b); never (c) |
| QM-178 (**Proposed**) | Workspace traits with fewer than two `impl` blocks, outside the allow list; limit 0 new | syn harness | `patterns` | SQ-48, then ADR |
| QM-179 (**Proposed**) | (a) Panicking calls or listed blocking calls in `fn drop` and its direct same-file callees; (b) `Drop` impls on a type without `#[must_use]`; limit (a) 0; (b) none | syn harness | `patterns` | M1 (a); never (b) |
| QM-180 (**Proposed**) | Newtype shape. (a) A single-field public struct with a `pub` field. (b) A `pub type` alias of a primitive or `String`. (c) A type with a fallible constructor that derives `Deserialize` without `serde(try_from)`; limit 0 outside the allow list | syn harness | `patterns` | M1 (b); SQ-48 (a, c) |
| QM-181 (**Proposed**) | String-typed choices. (a) Public `fn` parameters and `pub` fields of type `String`, `&str` or `Cow<str>`, named from the word list. (b) A `match` with 3 or more string-literal arms; limit (a) 0 outside the allow list; (b) none | syn harness | `patterns` | SQ-48 (a); never (b) |
| QM-182 (**Proposed**) | Pattern proxies. (a) A struct with an enum-typed field plus 2 or more `Option` fields. (b) A public struct with 4 or more `pub` `Option` fields, no builder and no `#[non_exhaustive]`. Both counts are start values with no evidence | syn harness | `patterns` | never |
| QM-183 (**Proposed**) | Public functions in library crates whose error type is a string type, directly or through an alias | syn harness | `patterns` | M1 |

### 3.16 Data structures

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-184 (**Proposed**) | Placement and resolution of `disallowed_types` expects, and of `disallowed_methods` expects with an `internal keys:` reason; hasher wrappers in trust-boundary files; limit 0 misplaced expects; 0 unresolved reasons | syn harness | `collection-reasons` | M1, once planted faults pass (HAR-08 E2); owner question 132 (benchmark half of part (d)); never (trust-boundary part) |
| QM-185 (**Proposed**) | `serde_json` feature `preserve_order` denied; limit 0 builds with `preserve_order` enabled | cargo-deny `[[bans.features]]` | `deps-policy` | M1, the first commit with `serde_json` in the graph (HAR-08 E1 run) |
| QM-186 (**Proposed**) | Size of each type in `[type_sizes]` of `harness/perf.toml`, on `x86_64-unknown-linux-musl` and the pinned toolchain | harness with nextest, CI only | `type-sizes` | M1 (existence); ADR (bound) |
| QM-212 (**Proposed**) | `Serialize` derive on a type with a direct std `HashMap` or `HashSet` field | syn harness | `hash-fields` | M1, on the owner's yes |

### 3.17 Algorithms

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-196 (**Proposed**) | Limit consts in `checked_arithmetic` crates with no test at minus 1, equal and plus 1; limit 100 percent | syn harness | `limit-tests` | SQ-54 |
| QM-197 (**Proposed**) | Bare `any::<int>()` or integer ranges used as a size, length or count in property tests of `checked_arithmetic` crates | syn harness | `algo-lint` | SQ-54, then ADR |
| QM-198 (**Proposed**) | Self-recursive functions in `checked_arithmetic` crates with no depth argument compared with a limit const | syn harness | `algo-lint` | SQ-54, then ADR |
