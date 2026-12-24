# Planned quality measures

Status: **Proposed**
Owner: the owner
Date: 2026-12-24

No check exists for these measures. A project does not get this page: it gets only the rows that a step measures, in [quality-measures.md](../../packs/standards/docs/quality-measures.md) and the pack supplements. When you write a check, move its row there and give it a stage ([HAR-07](../../packs/standards/docs/harness.md#har-07-a-new-measure-starts-at-report)).

An ID is permanent. Never use one of this page, or a retired one, for another measure. IDs 115 to 129 and 187 are free.

**Gate trigger** says what moves a row to `gate`: a milestone (`M1` is the project's first), an event, a spike `SQ-NN`, `ADR` or `never`.

## Owner decisions

The owner approved these gates, each at its trigger: QM-01 to QM-08, QM-10, QM-11, QM-13, QM-14, QM-29, QM-33, QM-37, QM-38, QM-49, QM-57, QM-58, QM-61, QM-64, QM-66, QM-80 to QM-82, QM-91 (header rules), QM-96 to QM-98.

## Retired IDs

| Retired IDs | What replaces them |
| --- | --- |
| QM-30, QM-83, QM-110, QM-111, QM-112, QM-154 to QM-159, QM-207 | review |
| QM-31, QM-32, QM-62 | `deps-policy` and each pure unit's lint config |
| QM-101 | the planted-fault tests in `test` |
| QM-102 | HAR-13 |
| QM-108.listed | the full-tier `protected-diff` step |
| QM-40.early-exit, QM-40.approved, QM-40.unapproved, QM-99, QM-104, QM-106 | nothing |
| QM-59, QM-60, QM-77, QM-88, QM-131, QM-134, QM-136, QM-138, QM-139, QM-167, QM-206 | nothing. Each measured one product |

## Proposed changes of planned rows

- QM-87: check each subcommand that takes a path with a non-UTF-8 path on Unix and a non-ASCII name.
- QM-79: also report estimated cycles and cache hits from `perf-counts`.
- Allow lists: an entry under a new key has `path` or `name` (never both), `part` (the exempt part letter or lint), `reason` and `owner`.
- QM-184 and QM-191: the `reason` of a disallowed-method or disallowed-type suppression starts with `internal keys:` (a hasher for keys the project makes, with a `bench:<id>` or `ADR NNNN`), `bound:` (a linear call in a loop, with the constant that bounds the loop), `once:` (a single linear call outside every loop and adapter closure) or `adapter:` (a call in the one module that a ban excepts).

## All languages

### Format, build and lints

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-211 (**Proposed**) | `.gitattributes` holds `* text=auto eol=lf` and no later `eol=crlf` | harness | `gitattributes` | M1 |

### Size and complexity

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-14 | File length in code lines, without test modules. Warn 500, fail 600 | harness | `file-size` | M1 |
| QM-15 | Cyclomatic complexity per function, `?` not counted. Limit 10 | metrics | `complexity` | SQ-01 |
| QM-16 | Cognitive complexity per function. Limit 15, hint at 10 | metrics | `complexity` | SQ-01 |
| QM-17 | Functions per impl, methods and summed complexity (WMC) per type. Limit 20, 40 | metrics, parser | `complexity` | SQ-01 |
| QM-18 | Halstead, ABC, maintainability index, exits, tokens per function, LOC kinds | metrics | `metrics` | never |
| QM-21 | CRAP per function: complexity squared times missing coverage cubed, plus complexity. Limit 30 | CRAP tool | `crap` | SQ-18, then after 4 weekly runs |

### Duplication, dead code and debt

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-22 | New exact clones in non-test code, from 50 tokens and 6 lines. Limit 0 | jscpd or a pack tool | `dupes` | SQ-02 |
| QM-23 | Duplicated token share. Ceiling 3 percent | same | `dupes` | ADR |
| QM-24 | Near-miss clones. Similarity 0.8 | same | `dupes-near` | never |
| QM-27 | TODO without an issue key (limit 0), total debt markers | harness | `todo-comments` | M1 |
| QM-28 | Commented-out code on changed lines | parser | `commented-code` | SQ-13 |
| QM-29 | Debt marks per lint. The count only falls | harness | `debt-marks` | M1 |

### Structure and API

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-35 | Unit coupling, instability, abstractness, distance, dependencies on less stable units, propagation cost, graph depth | harness | `arch-metrics` | never. Ratchet after 12 weekly runs |
| QM-200 (**Proposed**) | `if`, `match` and loops in bin units outside `fn main`. Start value 0, no evidence | parser | `bin-wiring` | ADR, after the M1 baseline |

### Tests: pass, integrity and hygiene

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-41 | In production code: `cfg(test)` logic, test-name literals, CI variable reads, `eq` bodies that return a constant | parser | `test-integrity` | SQ-03 |
| QM-42 | Zero-assert tests, banned asserts, empty tests, sleeps, prints, `#[ignore]` without reason. Limit 0 new | lint, parser | `test-integrity` | SQ-03 |
| QM-43 | Pending and unreferenced snapshots | snapshot tool | `snapshots` | M1 |
| QM-44 | Flaky tests: stress runs of new and changed tests, scheduled hunt | tests | `stress`, `flaky-hunt` | M1 |
| QM-45 | Quarantine entries: age and share | harness | `quarantine` | M1 |
| QM-46 | Test time: kill limits, p50 and p95 per kind | tests | `test`, `test-all` | ADR |
| QM-47 | New test names in behavior form, no `test_` prefix. Limit 100 percent | lint, harness | `test-integrity` | M1 (prefix). Never (behavior form) |
| QM-48 | Test count and time by kind | tests | `test-shape` | never |
| QM-135 | Versions in `harness/formats.toml` without a fixture and a passing read or migration test. Limit 0 | harness | `state-fixtures` | the first release that writes a format |
| QM-142 (**Proposed**) | Assertions that use only test-local or identical operands, or that may not run. Limit 0 new | parser | `test-integrity` | M1 (exact parts), SQ-37 (condition part) |
| QM-143 (**Proposed**) | Assertions with both sides computed and no `// oracle:` comment. Limit 0 new | parser | `test-integrity` | SQ-37 and SQ-42 |
| QM-145 (**Proposed**) | Duplicate test bodies. Limit 0 new groups | parser | `test-integrity` | M1 |
| QM-146 (**Proposed**) | Mock frameworks in the crate graph | deny | `deps-policy` | M1 (ban list). SQ-60 (`exclude-dev`) |
| QM-202 (**Proposed**) | Error variants that reach the binary and no test names. Limit 0 | parser | `error-tests` | M1, after the owner defines which enums count |

### Test strength and input space

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-49 | Missed mutants on changed lines of core units, and in the files that a test-only diff covers. Limit 0 | mutation | `mutants` | M1 (core), SQ-04 (test-only diffs), ADR after SQ-04 (others) |
| QM-50 | Mutation score per unit | mutation | `mutants-all` | never |
| QM-51 | Pseudo-tested functions, timeout and unviable share. Investigate unviable over 30 percent | mutation | `mutants`, `mutants-all` | never |
| QM-53 | Line, region and function coverage per unit | coverage | `coverage` | never |
| QM-55 | Property tests in listed modules. Regression files append-only | parser | `input-tests` | M1 |
| QM-56 | Fuzz target and corpus replay test per listed parser | harness, tests | `input-tests`, `test-all` | M1 |
| QM-57 | Fuzz crashes. Limit 0 in 300 s per target | fuzzer | `fuzz` | M1 |
| QM-144 (**Proposed**) | Tests that fail on no caught mutant, blast radius per caught mutant | mutation | `mutants-all` | never (gate). SQ-38 (ratchet) |
| QM-147 (**Proposed**) | The new and changed tests of a `fix` pull request fail on the merge-base sources | tests, git | `fail-first` | SQ-39 (report). ADR after 4 weeks, a start value, **unverified** (gate) |

### Supply chain and security

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-63 | Cooldown: config value, age of new lockfile entries, no committed override. Limit 7 days | package manager, harness | `cooldown` | M1 (config), SQ-08 and SQ-26 (age) |
| QM-64 | Advisories on a fresh database | advisory tool | `audit` | M1 |
| QM-65 | Secrets in staged changes and in history. Limit 0 outside the allowlist | Kingfisher, no validation | `secrets` | SQ-07 |
| QM-66 | Workflow findings at the regular persona (limit 0), actions pinned by full SHA (100 percent), no stored registry token | zizmor, offline | `workflows` | M1 |
| QM-67 | Unsafe and unmaintained dependencies, libyears, counts, new names within distance 2 of another | health tools | `deps-health` | never |
| QM-69 | Release artifacts: clean dependency list, complete SBOM, verified attestation | release tools | `release-verify` | the first release |
| QM-70 | Two release builds have the same SHA-256 | harness | `repro` | SQ-20 |
| QM-71 | A trust-boundary change updates its `THREATS.md` entry. Named tests exist | harness | `threats` | M1 |
| QM-72 | Secret canary in logs, traces and errors. Limit 0 | tests | `test`, `test-all` | M1 |
| QM-140 | `LICENSE` files match the SPDX expression, manifests inherit it, `REUSE.toml` covers every tracked file | harness | `licensing` | ADR |
| QM-141 | Crates and bundled components without a notice in a release archive. Limit 0 | notices tool | `notices` | SQ-33 |

### Performance and size

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-73 | Instructions per benchmark against the default branch. Start value 3 percent, set from noise | counts | `perf-counts` | SQ-09 |
| QM-74 | Benchmarks of `harness/perf.toml` present, limit 100 percent. Drops over 20 percent flagged | harness | `perf-counts` | SQ-09 |
| QM-75 | Heap blocks and bytes per scenario, zero in hot paths | allocator tests | `perf-heap` | ADR |
| QM-76 | Stripped binary size per target, default and full features | harness | `binary-size` | ADR |
| QM-79 | Wall time, latency percentiles, peak RSS, build times, generated code size, size by unit | timing tools | `perf-wall` | never |

### Docs, prose, CLI output and logs

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-80 | Markdown lint | rumdl | `markdown` | M1 |
| QM-81 | Spelling | typos-cli | `spelling` | M1 |
| QM-86 | Overdue recheck dates, plans with no progress entry for 14 days, stale doc symbols, untouched mapped docs | harness | `freshness` | ADR, after M1 (doc map). Never (dates) |
| QM-87 | Subcommands with a help, an error, a `--json`, a `NO_COLOR` and a no-TTY case. Limit 100 percent | CLI cases | `cli-cases` | M1 |
| QM-89 | Error message style | parser | `error-style` | SQ-10 |
| QM-90 | Log event schema | parser | `log-schema` | SQ-10 |
| QM-132 | Code strings missing from `contracts/error-codes.toml`, entries removed, renamed or given a new kind | parser | `error-codes` | ADR |
| QM-148 (**Proposed**) | Narration phrases in added comments | SQ-42 scanner | `comments` | SQ-56 |
| QM-149 (**Proposed**) | Banners and block comments | SQ-42 scanner | `comments` | M1 |
| QM-150 (**Proposed**) | Echo comments and two-word comments | SQ-42 scanner | `comments` | SQ-56 |
| QM-151 (**Proposed**) | Comment density per function (start value 0.25, no evidence), comments removed where code stayed | SQ-42 scanner | `comments` | never |
| QM-152 (**Proposed**) | Doc summary: one sentence, final period, plural headings, no echo of the name, length | SQ-42 scanner | `doc-shape` | M1 (sentence, period, headings). SQ-56 (echo). ADR after the M1 baseline (length) |
| QM-153 (**Proposed**) | Doc summary echo ratio above 0.5, imperative first word | SQ-42 scanner | `doc-shape` | SQ-56 (echo). Never (first word) |
| QM-203 (**Proposed**) | Doc and harness data file names that break the name rule. Limit 0 | harness | `file-names` | M1 |
| QM-204 (**Proposed**) | Escape bytes in `NO_COLOR` and no-TTY transcripts, progress text on stdout | CLI cases | `cli-cases` | M1 |
| QM-205 (**Proposed**) | Incident notes with a missing part or regression test. Limit 0 | harness | `incidents` | the first release |

### Git, pull requests and review

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-92 | Pull request size | harness | `pr-size` | M1 |
| QM-93 | Failed pull request body rules, checklist answered. Limit 0 | harness | `pr-evidence` | M1 |
| QM-94 | Protected paths missing from `CODEOWNERS`, dead patterns. Limit 0 | harness | `codeowners` | M1 |
| QM-95 | Review coverage, veto rate, useful comments, change entropy, adapted DORA five | harness | `review-report` | never |
| QM-160 (**Proposed**) | Reviewer output form: severity, rule ID, SHA range, file, lines, evidence. A gate rule needs blocker severity | harness | `review-format` | SQ-45, then M1 (exact parts). A QM parse with a stage field (cited QM ID). Never (sizes) |
| QM-161 (**Proposed**) | Author replies: one per blocker and major, with a fix commit in range or an issue key | harness | `review-replies` | SQ-45, then M1 (exact parts). Never (fix path, reason length, open blockers) |
| QM-208 (**Proposed**) | `CHANGELOG.md` lines changed outside a release tool pull request. Limit 0 | git harness | `changelog` | M1 |
| QM-209 (**Proposed**) | Units per commit outside the cross-cutting scopes. Flag above 1 | harness | `commits` | ADR, after the M1 baseline |
| QM-210 (**Proposed**) | Reviewer catch rate on seeded diffs, per reviewer prompt change. No limit until a baseline | SQ-14 eval | `reviewer-eval` | SQ-14 and SQ-57, then ADR |

### Harness and agent process

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-97 | Skill limits | harness | `skills` | M1 |
| QM-98 | Formats of the files that the steps name. Research recheck date at most 6 months after the note date | harness | `adr`, `plans`, `research`, `placeholders`, `gitignore`, `shared-agent-files` | M1 |
| QM-105 | Changed files outside the plan's `Paths:` list | harness | `scope` | ADR, after M1 |
| QM-107 | Churn, hotspots, cross-unit change coupling, agent code no human reviewed | kimun after SQ-17, or harness | `history` | never |

### Single purpose proxies

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-113 | Public items per module. Start value 20, no evidence | parser | `single-purpose` | never. Ratchet after M1 |
| QM-114 | `use` items per module that name other project modules | parser | `single-purpose` | never. Ratchet after M1 |

### Design records

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-162 (**Proposed**) | Hits of a [design trigger](../../packs/standards/docs/design.md#11-design-triggers) with no resolving `Design:` trailer. Limit 0 | harness | `design-trigger` | SQ-46 (triggers). Never (report lines) |
| QM-163 (**Proposed**) | Design section parts, two or more alternatives with a reason, resolving goal IDs | harness | `plans` | M1 (parts, IDs). ADR (reason length) |
| QM-164 (**Proposed**) | ADR driver IDs that an option or the outcome does not name. Limit 0 | harness | `adr` | never. It proves shape only |
| QM-165 (**Proposed**) | ADR graph: two-way supersede links, no reused number or deleted file, an Accepted ADR changed only in its status line | git harness | `adr` | M1 |
| QM-166 (**Proposed**) | ADR `check:` confirmations without a live step and planted-fault test (limit 0), `manual:` share | harness | `fitness` | M1. Never (share) |
| QM-168 (**Proposed**) | Erosion share per unit and per pull request | metrics | `complexity` | never |

### Clarity

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-174 (**Proposed**) | Bare numeric literals per unit | parser | `clarity` | never |

### Algorithms

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-188 (**Proposed**) | Functions in scope without a `# Complexity` section and `O(` class that agree with the scaling entry | parser | `complexity-docs` | M1 |
| QM-189 (**Proposed**) | Instructions at 8N over N per `scaling` entry, typical and worst case | counts | `perf-scaling` | SQ-53, then ADR |
| QM-190 (**Proposed**) | Peak live bytes and blocks at 8N over N, with the class limits of QM-189 | allocator tests | `perf-heap` | ADR |
| QM-191 (**Proposed**) | A `disallowed_methods` expect without a prefix, an unresolved or unused `bound:` constant, a `once:` call in a loop | parser | `bound-reasons` | M1 (gate part), after the owner settles the missing prefixes. SQ-54 (report part) |
| QM-192 (**Proposed**) | Loop-aware idiom findings of DES-17, hand-written algorithm hints | parser | `algo-lint` | SQ-54, then ADR |
| QM-193 (**Proposed**) | Batch scenarios in `call_bounds` with no call-count test or a literal bound | parser | `call-counts` | M1 |
| QM-194 (**Proposed**) | A per-item `.await` in a loop or an adapter closure | parser | `algo-lint` | SQ-54, then ADR |
| QM-195 (**Proposed**) | Algorithms modules with no independent model property test | parser | `input-tests` | M1 |

## Rust

The parts of the `clarity` rows, with exceptions in `clarity_allow` of `harness/architecture.toml`. Items inside a trait impl are exempt where the trait fixes the name or signature.

- QM-170: (a) an `Option<bool>` parameter or field; (b) a `Fn(bool)`, `FnMut(bool)` or `FnOnce(bool)` in a signature; (c) unused; (d) a `fn` named `validate*`, `check*`, `verify*`, `ensure*` or `is_valid*` that returns `bool` or `Result<(), _>`, report only.
- QM-171: (a) a `bool` field or a `fn` returning `bool` without `is_`, `has_` or `can_`; (b) a name whose last word is on the vague list: `data`, `info`, `tmp`, `temp`, `val`, `value`, `obj`, `item`, `thing`, `stuff`, `util`, `helper`, `manager`, `handler`, `process`, `handle`, `do`, `run`; (c) a number named with a unit stem (`timeout`, `delay`, `interval`, `ttl`, `deadline`) and no unit suffix; (d) name words missing from `harness/words.txt`, the writing.md glossary and the CODE-25 short forms; (e) a `pub` field or parameter ending in `_id`, `_path`, `_url`, `_ms`, `_secs`, `_bytes` or `_count` with a bare `String`, `&str` or number type.
- QM-172, in non-test code: (a) an `Err(_)` or `Err(_name)` pattern; (b) a `map_err` closure whose one parameter is `_` or starts with `_`; (c) `if let Ok`, `while let Ok` or `let Ok(..) = .. else`, report only.
- QM-173: (a) the count of `!` plus `!=` per `if`, `while` or guard condition, over a start value; an `if` with no `else` whose body exits is exempt; (b) a bool name with `not`, `no`, `non`, `disable`, `without` or `never` as a whole word; (c) a struct with a `bool` and an `Option` field whose names share a word; (d) a variant named `Unknown`, `Other`, `Invalid` or `Default` beside other variants.

The parts of the `patterns` rows. The allow lists `deref`, `shared_cell`, `single_impl_trait`, `newtype` and `string_param`, the blocking-call list, the word list and the `wire` flag are new keys of `harness/architecture.toml`.

- QM-177: (a) `Rc<RefCell<..>>`, aliases and single-field newtypes over it, outside `shared_cell`; (b) a public `fn` return or public struct field that is `impl Deref` or a `std::sync`, `tokio::sync` or `parking_lot` guard, unless the type has a `deref` entry; (c) a count of `Arc<Mutex<` and `Arc<RwLock<` paths, report only.
- QM-178: workspace traits with fewer than two `impl` blocks, outside `single_impl_trait`.
- QM-179: (a) `unwrap`, `expect`, `panic!`, `todo!`, an assert macro or a listed blocking call in `fn drop` or a same-file function it calls; (b) a `Drop` type without `#[must_use]`, report only.
- QM-180, outside `newtype`: (a) a `pub struct` whose one field is `pub`; (b) `pub type X = T` with T a primitive or `String`; (c) a type with a fallible constructor that derives `Deserialize` without `serde(try_from)`.
- QM-181: (a) a `String`, `&str` or `Cow<str>` parameter or field whose name holds `kind`, `mode`, `status`, `state`, `level`, `format`, `action`, `op` or `phase`, outside `string_param`; (b) a `match` with 3 or more string-literal arms, report only; crates with `wire = true` are exempt from (b).

### Rust: format, build and lints

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-02 | `Cargo.toml` key order | cargo-sort | `manifest-order` | M1 |
| QM-03 | Toolchain, `rust-version` and clippy `msrv` agree | harness | `toolchain-sync` | M1 |
| QM-04 | Every crate inherits the lint table | harness | `lint-tables` | M1 |
| QM-06 | Warnings per target triple | clippy | `clippy-targets` | M1 |
| QM-07 | Builds with each feature alone | cargo-hack | `features` | M1 |
| QM-08 | Feature powerset, depth 3 | cargo-hack | `features-powerset` | M1 |
| QM-09 | Keys of every profile table, `overflow-checks = true` in release | harness | `profiles` | M1 |

### Rust: size and complexity

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-19 | New `macro_rules!` outside the allow list | syn harness | `macros` | M1 |
| QM-20 | Macro token share, generic and lifetime load, blanket impls, alias depth | syn harness | `macros` | never |

### Rust: duplication, dead code and debt

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-25 | Unused and misplaced dependencies, unlinked files | Cargo lints `unused_dependencies`, `unused_workspace_dependencies`; cargo-shear | `deps-unused` | M1 |
| QM-26 | Workspace-wide unused `pub` items | cargo-hawk | `unused-pub` | never |

### Rust: structure and API

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-34 | Module cycles inside a crate; limit 0 new | cargo-modules | `modules` | SQ-06 |
| QM-36 | Public API surface delta | cargo-public-api, nightly | `public-api` | ADR |
| QM-37 | Semver breaks | cargo-semver-checks | `semver` | ADR |
| QM-133 | API shape rules on crates marked `published = true`: private struct fields, `#[non_exhaustive]` on types that can grow, sealed traits, `Send + Sync + 'static` errors | syn harness | `api-rules` | ADR |
| QM-199 (**Proposed**) | Port traits used both as `dyn` and as a generic bound; limit 0 mixed ports | syn harness | `port-dispatch` | ADR, after the M1 baseline shows the false hits |

### Rust: tests: pass, integrity and hygiene

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-201 (**Proposed**) | Tests outside a test module: clippy `tests_outside_test_module` | clippy | `clippy` | the owner's yes, then M1 |

### Rust: test strength and input space

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-54 | Branch coverage | cargo-llvm-cov, nightly | `branch-coverage` | never |
| QM-58 | Undefined behavior in unsafe crates | Miri, nightly | `miri` | the milestone that adds the first unsafe crate |

### Rust: supply chain and security

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-68 | Audit coverage: exemption count; limit exemptions never rise once the ratchet starts | cargo-vet | `vet` | SQ-19, then the first public binary |
| QM-137 | Days the pinned toolchain lags the newest stable Rust release | harness over the Rust release channel manifest | `toolchain-age` | never |

### Rust: performance and size

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-78 | Slow polls in async integration tests; limit 0 polls over 10 ms; ratio at 50 microseconds | tokio-metrics | `perf-async` | ADR |

### Rust: docs, prose, CLI output and logs

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-84 | rustdoc warnings; docs on public items | `cargo doc` with `-D warnings`; `missing_docs` | `rustdoc`, `clippy` | M1 |
| QM-85 | Doc coverage and example coverage percent; doc comments that echo the item name | rustdoc show-coverage, nightly; harness | `doc-coverage` | never |
| QM-130 | Public futures in adapter, face and bin crates, and port methods that return `BoxFuture`, carry a `# Cancel safety` rustdoc section; limit 0 missing | syn harness | `cancel-docs` | M2 |

### Rust: clarity

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-169 (**Proposed**) | Identifier length: names at or below the `min_ident_chars` threshold, outside its allow list; limit threshold 1; allow list `["i"]`; 0 hits | clippy `min_ident_chars` | `clippy` | M1, after SQ-47 and an owner decision |
| QM-170 (**Proposed**) | Bool-shaped and check-shaped items: parts (a) and (b), and the report part (d) | syn harness | `clarity` | (a) and (b) M1, after SQ-47; (d) never |
| QM-171 (**Proposed**) | Name shape, parts (a) to (e) | syn harness | `clarity` | (a) M1, after SQ-47; (b) to (e) never |
| QM-172 (**Proposed**) | Dropped errors outside tests, parts (a) to (c) | syn harness | `clarity` | (a) and (b) M1, after SQ-47; (c) never |
| QM-173 (**Proposed**) | Condition and state shape, parts (a) to (d) | syn harness | `clarity` | never |

### Rust: design patterns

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

### Rust: data structures

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-184 (**Proposed**) | Placement and resolution of `disallowed_types` expects, and of `disallowed_methods` expects with an `internal keys:` reason; hasher wrappers in trust-boundary files; limit 0 misplaced expects; 0 unresolved reasons | syn harness | `collection-reasons` | M1, once planted faults pass (HAR-08 E2); owner question 132 (benchmark half of part (d)); never (trust-boundary part) |
| QM-185 (**Proposed**) | `serde_json` feature `preserve_order` denied; limit 0 builds with `preserve_order` enabled | cargo-deny `[[bans.features]]` | `deps-policy` | M1, the first commit with `serde_json` in the graph (HAR-08 E1 run) |
| QM-186 (**Proposed**) | Size of each type in `[type_sizes]` of `harness/perf.toml`, on `x86_64-unknown-linux-musl` and the pinned toolchain | harness with nextest, CI only | `type-sizes` | M1 (existence); ADR (bound) |
| QM-212 (**Proposed**) | `Serialize` derive on a type with a direct std `HashMap` or `HashSet` field | syn harness | `hash-fields` | M1, on the owner's yes |

### Rust: algorithms

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-196 (**Proposed**) | Limit consts in `checked_arithmetic` crates with no test at minus 1, equal and plus 1; limit 100 percent | syn harness | `limit-tests` | SQ-54 |
| QM-197 (**Proposed**) | Bare `any::<int>()` or integer ranges used as a size, length or count in property tests of `checked_arithmetic` crates | syn harness | `algo-lint` | SQ-54, then ADR |
| QM-198 (**Proposed**) | Self-recursive functions in `checked_arithmetic` crates with no depth argument compared with a limit const | syn harness | `algo-lint` | SQ-54, then ADR |
