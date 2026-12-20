# Quality measures

Status: **Decided**
Owner: the owner
Date: 2026-12-05

Only the owner changes a row. This file defines every number a check enforces ([STD-04](README.md#std-04-a-checked-number-lives-in-quality-measuresmd)).
For steps that run, reviewers make sure that the rows agree with `harness/quality.toml` ([HAR-10](harness.md#har-10-every-step-has-one-qm-row)).
See [harness.md](harness.md) for operation and `docs/research/open-spikes.md` (docs pack) for open spikes (`SQ-NN`).
Pack supplements add rows. IDs never change.

## 1. How to read a row

Review each QM row as a rule. The Step column gives the `Checked by` value ([STD-02](README.md#std-02-checked-by-is-true-at-the-stage-its-row-names)).

### 1.1 Columns

| Column | Meaning |
| --- | --- |
| ID | `QM-NN`, never reused. A part of a row has a suffix, such as `QM-40.early-exit`. Retired IDs are listed in [section 3](#3-catalogue). |
| Measure | What the check counts or compares, and its formula. A Rust construct in a measure is an example. The pack supplement gives each language's form. |
| Tool | The program that produces the number. A role such as "pack lint" means the tool the language pack names for that role. The Rust tool follows in brackets. "harness" means an own check in the runner. Versions live in `harness/tools.toml` only. |
| Tier | `fast`, `full` or `scheduled` ([section 4.1](#41-tier-budgets-qm-103)). |
| Stage | The stage now ([section 1.2](#12-stages)). |
| Threshold | The limit the check applies. A "start value" is a first guess that a baseline replaces. |
| Step | The step ID in `harness/gates.toml`. |
| Gate trigger | What moves a planned row to `gate`: a milestone, an event such as the first release, a spike `SQ-NN`, `ADR`, or `never`. `M1` means the project's first product milestone, `M2` and `M3` the next ones (roadmap `docs/product/roadmap.md` of the docs pack). An `SQ-NN` names a spike of the background research. The project runs it again or replaces it before the row gates. |
| Counter | How an agent could fake a good number, and what stops it. Rows with a running step only. |

Planned rows show only ID, Measure, Tool, Step and Gate trigger. A **Proposed** planned row needs owner approval.

### 1.2 Stages

| Stage | Meaning |
| --- | --- |
| `planned` | No check exists yet. |
| `report` | The step writes a number and never fails. |
| `baseline` | The number is recorded on real code, M1 at the earliest. |
| `ratchet` | The number may not get worse than its stored value. |
| `gate` | A breach fails the tier. |

Report values never affect the agent's success signal.

### 1.3 Abbreviations

| Term | Meaning |
| --- | --- |
| Ca, Ce, SDP | afferent and efferent unit coupling. The Stable Dependencies Principle |
| WMC | weighted methods per class: the sum of cyclomatic complexity over a type's methods |
| CRAP | complexity squared times missing coverage cubed, plus complexity |
| Ir | instructions executed, counted by the pack's count harness |

A mutant is a small code change a tool makes. A test detects the mutant if the change causes failure.
A clone is duplicate code.

### 1.4 Source names

The template repository archives the original research. See the research index (`docs/research/README.md`, docs pack).

### 1.5 How other files link a row

Link the row ID to its group heading, as in `[QM-10](quality-measures.md#32-size-and-complexity)`.
Section 3 headings are permanent. Packs use the same names.

### 1.6 Proposed row changes

These **Proposed** changes need owner approval. Current rows still apply.

| Row | Proposed change |
| --- | --- |
| QM-87 | Check each subcommand that takes a path. Include a non-UTF-8 path on Unix and a non-ASCII name. Show the path without loss. Until the owner selects a format, check only that the output succeeds. |
| QM-79 | Also reports estimated cycles and cache hits from the count harness summary that `perf-counts` writes for QM-73, report only. |
| QM-96.generated | New row: each file that `harness sync` writes (the managed part of `AGENTS.md`, `CLAUDE.md`, the agent settings, the `.codex` files, `CODEOWNERS`, the CI workflows, the git hooks) equals what sync would write now. Tool harness. Tier fast. Stage gate. Threshold 0 differing files. Step `generated-drift`. |
| QM-40 | Also counts a test that the pack's test lister (`[[test_list]]` of `harness/project.toml`) reports at the merge base and not at the head. Step `test-lists`, full tier, report. |
| QM-05 | In the python and typescript packs, type-checker errors (mypy, tsc) count under QM-05 too, as the rust pack's compiler diagnostics do under clippy. |
| QM-82 | Web links run as the scheduled step `links-online` (lychee), report only. |

### 1.7 Changing a row

Changes to thresholds, stages or tools are protected at [tier T3](agent-conduct.md#autonomy-tiers).

1. Open an issue with the row, old value and new value.
2. In one commit, update the row, its `harness/quality.toml` key and the tool settings.
3. For promotion to `gate`, write the [HAR-07](harness.md#har-07-a-new-measure-starts-at-report) ADR. Only the owner accepts it.

For a lower ratchet value, use `harness ratchet update` in the fix commit. The row stays unchanged.

### 1.8 Approved gates

The owner approved these gates ([HAR-08](harness.md#har-08-only-a-verified-tool-or-a-tested-own-check-can-gate), E3). Each gate requires its trigger.
See pack supplements for pack rows.

| Group | Approved gates |
| --- | --- |
| 3.1, 3.2 | QM-01 to QM-08, QM-10, QM-11, QM-13, QM-14 |
| 3.3, 3.4 | QM-29, QM-33, QM-37 |
| 3.5, 3.6 | QM-38, QM-49, QM-57, QM-58 |
| 3.7 | QM-61, QM-64, QM-66 |
| 3.9 to 3.11 | QM-80 to QM-82, QM-91 (header rules), QM-96, QM-97, QM-98 |

### 1.9 Allow list schema

**Proposed**. Each entry under a new harness allow list key requires `path` or `name` (never both), `part`, `reason` and `owner`.
The part identifies the exempt part letter or lint. Existing lists keep their format.

### 1.10 Reason grammar for disallowed lint expects

**Proposed**. For disallowed-method or disallowed-type suppressions, use the prefix, colon and reason in `reason`.
Until owner approval, the pack rule applies (Rust HAR-04).

| Prefix | Meaning | Owner |
| --- | --- | --- |
| `internal keys:` | A hasher suppression in its collection module. The map holds only keys the project makes. Names a `bench:<id>` or `ADR NNNN`. | DES-13, QM-184 |
| `bound:` | A linear call inside a loop. The first word names the project constant that bounds the loop. | DES-17, QM-191 |
| `once:` | A single linear call that no loop or adapter closure in its item encloses. | DES-17, QM-191 |
| `adapter:` | A call inside the one module that a code.md ban names as its exception. | ASYNC-05, ASYNC-06, CODE-41, QM-191 |

## 2. Lifecycle and eligibility

- [HAR-07](harness.md#har-07-a-new-measure-starts-at-report) specifies `planned`, `report`, `baseline`, `ratchet`, then `gate` with an ADR the owner accepts. A rule by definition can start at `gate` when eligible.
- [HAR-08](harness.md#har-08-only-a-verified-tool-or-a-tested-own-check-can-gate) permits only two types of gates. Research must verify a third-party tool. A harness check must pass planted-fault tests ([HAR-12](harness.md#har-12-each-check-proves-it-can-fail)).
- A row with trigger `never` stays at the report stage.
- Pin tools outside the pack ecosystem. Run them only in CI.

### 2.1 The starting gate set

These steps run from `harness init` onward. The template supplies core steps.
Language packs supply the other steps. The table uses Rust as an example.
Other rows remain `planned` with a gate trigger.

| Step | Rows | What fails at the start |
| --- | --- | --- |
| `commits` | QM-91 | a malformed header, a merge commit, or a `docs` or `chore` commit that touches `[commits] code_globs`. Trailers report as `QM-91.trailers` |
| `agents-md`, `links` | QM-96, QM-82 | all findings |
| `protected-diff` | QM-108 | committed `.worktrees/`, `.harness/` or `.artifacts/` paths, and an ADR moved to Accepted without the owner's approval of the head commit |
| `test-integrity` | QM-40 | nothing. Every finding is a report row |
| `verify` itself | QM-100 | a step that examined nothing |
| pack: format (rust `fmt`) | QM-01 | any format diff |
| pack: lint (rust `clippy`) | QM-05, QM-10 to QM-13, QM-109 | the lint table and the size limits |
| pack: tests (rust `test`, `test-all`, `doctest`) | QM-38, QM-39 | failing tests and doc tests |
| pack: rust `unsafe-scope` | QM-33 | `unsafe` outside unsafe crates |
| pack: `deps-policy` | QM-61 | licences, bans and sources under the deny policy, which also bans upward layer edges |
| pack: `diff-coverage` | QM-52 | nothing. Report only |

For pull requests, `verify --ci` uses core checks from the default branch.
See [section 12.1](harness.md#121-merge-base-checks) for `commits`, `test-integrity`, `test-lists` and `protected-diff`.
QM-91 findings, local state paths and unauthorized ADR acceptance fail the check.
The default reports changes to protected or core paths (`QM-108.unapproved`, `QM-108.core`).
The runner reports `QM-40.*` findings.

If fast `timeout_s` values total more than 480 seconds, `init` gives a warning.
The runner enforces the 480-second deadline on the planned fast steps.

## 3. Catalogue

Never reuse retired IDs. The source project's Git history contains their text.
IDs 115 to 129 and 187 remain unused. Sections 7 and 8 list pack rows and excluded product rules.
Tables with a Gate trigger column list planned rows.

| IDs | Reason |
| --- | --- |
| QM-30, QM-110 | review: review reads each escape hatch and each code change without a test |
| QM-31, QM-32, QM-62 | config: the pack's dependency layer rules in `deps-policy` and each pure unit's lint config replace them |
| QM-83, QM-154 to QM-159 | The old prose check and its style rules remain retired. Reviewers check the current writing guidance. |
| QM-99, QM-104 | scorecard: the `measures-sync`, `scorecard` and `quality-report` commands were removed |
| QM-101 | tests: the planted-fault tests run in `test` |
| QM-102 | output: `verify` keeps its output cut ([section 4.1](#41-tier-budgets-qm-103)) |
| QM-106 | hooks: the `session-report` and Stop hooks were removed |
| QM-108.listed | merged: only the full-tier `protected-diff` step remains |
| QM-111, QM-112, QM-207 | review: their steps (`single-purpose` names and types, `branch-name`) are removed. Review reads names, files and branches |

### 3.1 Format, build and lints

Pack supplements specify format, build and lint measures and counters (Rust QM-01 to QM-09, QM-109).

QM-211 covers COMPAT-10. Pack lints cover CODE-41.

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-211 (**Proposed**) | `.gitattributes` holds `* text=auto eol=lf` and no later `eol=crlf` | harness | `gitattributes` | M1 |

### 3.2 Size and complexity

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-10 | Function length: lines of the span that hold code. Blank and comment-only lines skipped | pack lint (rust: clippy `too_many_lines`) | fast | gate | 80 | `clippy` |
| QM-11 | Interface size: arguments per function. Bool parameters per function. Bool fields per struct | pack lint (rust: clippy) | fast | gate | 5, 1, 2 | `clippy` |
| QM-12 | Block nesting: enclosing blocks plus `impl`, `trait` and inline `mod` items | pack lint (rust: clippy `excessive_nesting`) | fast | gate | 5 (changed from 4) | `clippy` |

The initial limits lack evidence. After SQ-22, an ADR can reduce QM-10 to 60 and QM-12 to 4.
For QM-10 and QM-11, reviewers look for helpers with one caller and context structs with unrelated inputs.
For pack row QM-13, reviewers detect aliases that hide type scores.

These checks cover CODE-02, CODE-45, CODE-46.

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-14 | File length in code lines, test modules excluded. Limit warn 500, fail 600 | harness | `file-size` | M1 |
| QM-15 | Cyclomatic complexity per function, `?` not counted. Limit 10 | pack metrics tool (rust: bca) | `complexity` | SQ-01 |
| QM-16 | Cognitive complexity per function. Limit 15, 10 printed as an agent hint | pack metrics tool (rust: bca) | `complexity` | SQ-01 |
| QM-17 | Impl and type size: functions per impl, WMC, methods per type across impl blocks. Limit 20, 40 | pack metrics tool, pack parser and project check (rust: bca and syn harness) | `complexity` | SQ-01 |
| QM-18 | Derived measures: Halstead volume and effort, ABC, maintainability index, exits, tokens per function, LOC kinds | pack metrics tool (rust: bca, tokei) | `metrics` | never |
| QM-21 | CRAP per function. Limit 30 | pack coverage tool, pack CRAP tool (rust: cargo-crap with llvm-cov LCOV) | `crap` | SQ-18, then after 4 weekly runs |

### 3.3 Duplication, dead code and debt

These checks cover CODE-09, CODE-10, HAR-03, [HAR-14](harness.md#har-14-every-escape-hatch-has-a-reason-and-is-counted), DOC-11, SEC-08, AGT-06, TEST-12.

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-22 | New exact clones in non-test code. Limit 0 new. Block 50 tokens and 6 lines | jscpd or a pack clone tool (rust: cargo-dupes), chosen by SQ-02 | `dupes` | SQ-02 |
| QM-23 | Duplicated token share. Limit ceiling 3 percent | same tool | `dupes` | ADR |
| QM-24 | Renamed and near-miss clones. Limit similarity 0.8 | same tool, identifier and similarity modes | `dupes-near` | never |
| QM-27 | TODO without an issue key. Total debt markers. Limit 0 without key | harness | `todo-comments` | M1 |
| QM-28 | Commented-out code on changed lines | pack parser and project check (rust: syn harness) | `commented-code` | SQ-13 |
| QM-29 | Debt marks per lint. The count only falls | harness | `debt-marks` | M1 |

### 3.4 Structure and API

The unsafe column in the allow list and QM-67 identify dependencies that contain unsafe code.
Pack rules in `deps-policy` (QM-61) prohibit layer edges.

These checks cover [code.md](code.md) layer and unit flags and GIT-12.
Packs cover unsafe scope, cycles and public APIs (QM-33, QM-34, QM-36, QM-37).

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-35 | Unit coupling: Ca, Ce, instability, abstractness, distance, SDP violations, propagation cost, graph depth | pack package metadata. Own check (rust: harness over cargo metadata) | `arch-metrics` | never. Ratchet after 12 weekly runs |
| QM-200 (**Proposed**) | `if`, `match` and loop expressions in bin units. Limit start value 0 outside `fn main`, no evidence | pack parser and project check (rust: syn harness) | `bin-wiring` | ADR, after the M1 baseline |

### 3.5 Tests: pass, integrity and hygiene

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-38 | Failed tests in one nextest run with zero retries. A test past its kill limit fails | pack test runner (rust: cargo-nextest) | fast (changed units), full (all units) | gate | 0 | `test`, `test-all` |
| QM-40 | Test weakening against the merge base: tests gone by path, name and body hash. Fewer assertions per test. New skip attributes. Changed `assert_eq!` expected sides. In CI, tests that `cargo nextest list` shows at the merge base and not at the head. `test = false`, `doctest = false` or `autotests = false` in a member manifest. A changed `.snap` or trycmd case file | pack parser and project check (rust: syn and git harness) | full (CI) | report | 0 without a `Test-change:` trailer, which discloses only | `test-integrity` |
| QM-40.early-exit | A `return` or `?` before the first assertion | pack parser and project check (rust: syn and git harness) | full (CI) | report | 0 | `test-integrity` |
| QM-40.disclosed | QM-40 findings that a `Test-change:` trailer disclosed in the full tier, kept for the evidence list | pack parser and project check (rust: syn and git harness) | full | report | none. Listed for the owner | `test-integrity` |
| QM-40.approved | QM-40 findings that a code owner's approval of the head commit passed in CI | pack parser and project check (rust: syn and git harness) | full (CI) | report | none. Listed for the owner | `test-integrity` |
| QM-40.unapproved | QM-40 findings that a trailer disclosed in CI with no code owner's approval of the head commit | pack parser and project check (rust: syn and git harness) | full, CI | report | none. Listed for the record | `test-integrity` |

**Weakened tests**

The agent discloses a weakened test in a `Test-change: <why>` commit trailer. The trailer never gives approval.
With a local runner crate, CI uses the merge-base build for `test-integrity` ([section 12.1](harness.md#121-merge-base-checks)).
`test-integrity` reports each finding. QM-40 findings never fail the run.
An independent agent review blocks weakened tests before each merge.

QM-40 reports deletion of a failing test (QM-38) or a change that ignores it.
QM-40 detects renamed tests by body hash. Helper assertions count.
Test list comparison detects exclusions by build settings and filters.

These checks cover CODE-28, TEST-02, TEST-03, TEST-04, TEST-05, TEST-08, TEST-10, TEST-11, AGT-04.

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-41 | Test-aware production code: `cfg(test)` logic outside test modules, test-name literals, CI variable reads, `eq` bodies that return a constant | pack parser and project check (rust: syn harness) | `test-integrity` | SQ-03 |
| QM-42 | Zero-assert tests, banned asserts, smell rules (empty test, sleep, `#[ignore]` without reason, print). Limit 0 new | pack lint, pack parser and project check (rust: syn harness and clippy) | `test-integrity` | SQ-03 |
| QM-43 | Pending and unreferenced snapshots | pack snapshot tool (rust: cargo-insta, check mode) | `snapshots` | M1 |
| QM-44 | Flaky tests: stress runs of new and changed tests. Scheduled hunt | pack test runner (rust: cargo-nextest stress and retry profile) | `stress`, `flaky-hunt` | M1 |
| QM-45 | Quarantine entries: age and share | pack test runner. Own check (rust: harness with nextest overrides) | `quarantine` | M1 |
| QM-46 | Test time: kill limits. P50 and p95 per kind | pack test runner (rust: nextest slow-timeout) | `test`, `test-all` | ADR |
| QM-47 | Test names in behavior form, no `test_` prefix. Limit 100 percent of new tests | pack lint. Own check (rust: clippy `redundant_test_prefix`, harness) | `test-integrity` | M1 (prefix part). Never (behavior form) |
| QM-48 | Test pyramid shape: count and time by kind | pack test runner (rust: nextest list and JUnit) | `test-shape` | never |
| QM-135 | On-disk state and config formats: each format version in `harness/formats.toml` has a fixture under `tests/fixtures/formats/` and a passing read or migration test. Limit 0 missing fixtures or tests | pack test runner. Own check (rust: harness with nextest) | `state-fixtures` | the first release that writes a format |
| QM-142 (**Proposed**) | Oracle smells per test: only test-local operands. Identical operands. Every assert under a condition, a closure or a non-literal loop. Limit 0 new | pack parser and project check (rust: syn harness) | `test-integrity` | M1 (exact parts), SQ-37 (condition part) |
| QM-143 (**Proposed**) | `assert_eq!` and `assert_ne!` calls whose both sides are computed, without an `// oracle:` comment. Limit 0 new | pack parser and project check (rust: syn harness with source spans) | `test-integrity` | SQ-37 and SQ-42 |
| QM-145 (**Proposed**) | Exact duplicate test bodies. Limit 0 new groups | pack parser and project check (rust: syn harness, the QM-40 body hash) | `test-integrity` | M1 |
| QM-146 (**Proposed**) | Mock framework crates in the crate graph, dev-dependencies included | pack deny-policy tool (rust: cargo-deny `[bans] deny`) | `deps-policy` | M1 (ban list). SQ-60 (`exclude-dev` part) |
| QM-202 (**Proposed**) | Error enum variants that reach the binary and that no test names. Limit 0 untested variants | pack parser and project check (rust: syn harness) | `error-tests` | M1, after the owner defines which enums count |

### 3.6 Test strength and input space

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-52 | Diff coverage: covered executable lines among added or changed lines, divided by executable lines among them. Unmapped lines left out | pack coverage tool. Own check (rust: own harness over llvm-cov JSON) | full (CI) | report | 90 percent | `diff-coverage` |

Core units gate after M1 and SQ-05. Other units never gate. Mutants on changed lines have priority.
Coverage has no minimum. The runner reports unmapped line counts. The exclusion list is protected.

These checks cover TEST-09, TEST-12, TEST-13.

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-49 | Missed mutants on changed lines of core units. For test-only diffs, in the files those tests cover. Changed lines of other units as a report. Limit 0 missed. Timeouts reported | pack mutation tool (rust: cargo-mutants, diff mode, explicit timeout) | `mutants` | M1 (core crates), SQ-04 (test-only diffs), ADR after SQ-04 (other crates) |
| QM-50 | Mutation score per unit, full sharded run | pack mutation tool (rust: cargo-mutants) | `mutants-all` | never |
| QM-51 | Pseudo-tested functions. Unviable and timeout share. Limit investigate unviable over 30 percent | pack mutation tool (rust: from mutants outcomes) | `mutants`, `mutants-all` | never |
| QM-53 | Line, region and function coverage per unit | pack coverage tool (rust: cargo-llvm-cov) | `coverage` | never |
| QM-55 | Property tests in listed modules. Regression files append-only | pack parser and project check (rust: syn harness) | `input-tests` | M1 |
| QM-56 | Fuzz target per listed parser. Corpus replay as a stable test | harness. Plain tests | `input-tests`, `test-all` | M1 |
| QM-57 | Fuzz crashes. Limit 0 in 300 s per target | pack fuzzer (rust: cargo-fuzz, nightly) | `fuzz` | M1 |
| QM-144 (**Proposed**) | Tests that fail on no caught mutant of their package. Blast radius per caught mutant | pack test runner, pack mutation tool. Own check (rust: harness over cargo-mutants logs and `cargo nextest list`) | `mutants-all` | never (gate). SQ-38 (ratchet) |
| QM-147 (**Proposed**) | Fail-first replay: the added or changed tests of a `fix` pull request, run against the merge-base sources. Limit none at report | pack test runner. Own check (rust: git and nextest harness) | `fail-first` | SQ-39 (report), ADR after 4 weeks of report (gate. The 4 weeks is a start value, **unverified**) |

### 3.7 Supply chain and security

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-61 | Licence, ban, duplicate, wildcard and source findings under `deny.toml`. Advisories wait for a networked CI run | pack deny-policy tool (rust: cargo-deny, `--offline`) | full | gate | 0. Unmaintained and unsound `all`. Yanked `deny`. Licence confidence 0.93. Database staleness 7 days | `deps-policy` |

The deny policy uses the LIC-03 license allow list except for unpublished project packages.
Reviewers examine protected edits to `ignore`, `skip`, `skip-tree` and any decrease in level.

These checks cover SEC-01, SEC-03, SEC-05, SEC-06, SEC-07, SEC-09, SEC-11. Packs add SEC-12 (QM-68).

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-63 | Cooldown: config value. Age of new lockfile entries. Override variable in no committed file. Limit 7 days | pack package manager. Own check (rust: Cargo, harness) | `cooldown` | M1 (config), SQ-08 and SQ-26 (age) |
| QM-64 | Advisories on a fresh database | pack advisory tool (rust: cargo-audit) | `audit` | M1 |
| QM-65 | Secrets in staged changes and in history. Limit 0 outside the allowlist | Kingfisher, validation off | `secrets` | SQ-07 |
| QM-66 | Workflow security. Actions pinned by full SHA. No stored registry token. Limit 0 at the regular persona, 100 percent pinned | zizmor offline, harness | `workflows` | M1 |
| QM-67 | Dependency health: unsafe in dependencies, unmaintained crates, libyears, name distance of new crates, dependency counts. Limit name distance 2 or less is flagged | pack dependency health tools. Own check (rust: cargo-geiger, cargo-unmaintained, cargo-outdated, harness) | `deps-health` | never |
| QM-69 | Release artifacts: embedded dependency list clean, SBOM complete, attestation verifies with the signer workflow | pack advisory tool, pack release tools (rust: cargo-auditable, cargo-audit, cargo-cyclonedx, GitHub attestation (CI only)) | `release-verify` | the first release |
| QM-70 | Reproducible release build. Limit identical SHA-256 | harness | `repro` | SQ-20 |
| QM-71 | Threat model currency: a change in a trust-boundary path changes its `THREATS.md` entry. Named enforcing tests exist | harness | `threats` | M1 |
| QM-72 | Secret canary in logs, traces and errors. Limit 0 hits | integration test | `test`, `test-all` | M1 |
| QM-140 | Licence statement: root `LICENSE` files match the workspace SPDX expression. Every manifest inherits `license`. `REUSE.toml` covers every tracked file. Vendored and generated paths have their own annotation | harness | `licensing` | ADR |
| QM-141 | Each release archive includes third-party notices. Use the locked graph for that binary, target and feature set. Include each bundled component outside the pack. Limit 0 crates or components missing | pack notices tool. Own check (rust: cargo-about, harness) | `notices` | SQ-33 |

### 3.8 Performance and size

Counts determine the gate result because they remain stable on shared runners. Wall time is report only.

These checks cover PERF-02, PERF-04, PERF-05, PERF-06, PERF-07. The owner adds a project row for the PERF-07 startup budget.

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-73 | Instruction count per benchmark against the default branch, same runner. Limit start 3 percent, set from noise | pack count harness (rust: Gungraun, Linux CI only) | `perf-counts` | SQ-09 |
| QM-74 | Required benchmarks present. Drops over 20 percent flagged. Limit 100 percent of `harness/perf.toml` IDs | harness | `perf-counts` | SQ-09 |
| QM-75 | Heap blocks and bytes per scenario. Zero allocations in hot paths | counting allocator tests | `perf-heap` | ADR |
| QM-76 | Stripped binary size per shipped target, default and full feature builds | harness | `binary-size` | ADR |
| QM-79 | Wall-time benchmarks, request latency percentiles, peak RSS, build times, generated code size, size by unit | pack timing harness, pack size tools, pack build timings, pack package manager. Own check (rust: Criterion, harness driver, hyperfine, Cargo timings, cargo-llvm-lines, cargo-bloat) | `perf-wall` | never |

### 3.9 Docs, prose, CLI output and logs

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-82 | Local links, heading anchors and backticked paths resolve. No two paths differ only by case. No file named `agents.md` in another case. lychee fetches outside links in the scheduled tier | harness. Lychee | fast (local), scheduled (outside, job summary and issue when enabled) | gate | 0 | `links` |

Reviewers identify links that authors delete instead of repairing.

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-80 | Markdown lint | rumdl | `markdown` | M1 |
| QM-81 | Spelling | typos-cli | `spelling` | M1 |
| QM-86 | Freshness: overdue research recheck dates, plans with no progress entry, stale doc symbols, untouched mapped docs. Limit plans 14 days | harness | `freshness` | ADR (doc-map part, after M1). Never (dates) |
| QM-87 | CLI cases: each subcommand has a help case, an error case and a `--json` case. `NO_COLOR` and no-TTY cases exist. Limit 100 percent of subcommands | pack CLI case tool. Own check (rust: harness with trycmd) | `cli-cases` | M1 |
| QM-89 | Error message style | pack parser and project check (rust: syn harness) | `error-style` | SQ-10 |
| QM-90 | Log event schema | pack parser and project check (rust: syn harness) | `log-schema` | SQ-10 |
| QM-132 | Error-code registry: every code string in source is in `contracts/error-codes.toml`. No entry removed, renamed or given a new kind. Retired codes stay | pack parser and project check (rust: syn harness) | `error-codes` | ADR |
| QM-148 (**Proposed**) | Narration phrases in added comment lines | harness over the SQ-42 comment scanner | `comments` | the comment calibration spike (SQ-56) |
| QM-149 (**Proposed**) | Banners and block comments in source files | harness over the SQ-42 comment scanner | `comments` | M1 |
| QM-150 (**Proposed**) | Echo comments and two-word comments | harness over the SQ-42 comment scanner | `comments` | the comment calibration spike (SQ-56) |
| QM-151 (**Proposed**) | Plain comment density per function. Comment lines removed where code stayed. Limit start value 0.25, no evidence | harness over the SQ-42 comment scanner | `comments` | never |
| QM-152 (**Proposed**) | Doc summary shape: one sentence, ends with a period, plural heading names, exact echo of the item name, length | harness over the SQ-42 comment scanner | `doc-shape` | M1 (sentence, period, headings). The comment calibration spike, SQ-56 (exact echo). ADR after the M1 baseline (length) |
| QM-153 (**Proposed**) | Doc summary echo ratio and imperative first word. Limit echo ratio above 0.5 | harness over the SQ-42 comment scanner | `doc-shape` | the comment calibration spike, SQ-56 (echo). Never (first word) |
| QM-203 (**Proposed**) | Doc and harness data file names that break the name rule. Limit 0 outside the fixed names | harness over `git ls-files` | `file-names` | M1 |
| QM-204 (**Proposed**) | Escape bytes in `NO_COLOR` and no-TTY CLI transcripts, and progress text on stdout | pack CLI case tool. Own check (rust: harness with trycmd) | `cli-cases` | M1 |
| QM-205 (**Proposed**) | Incident notes: required parts, and the named regression test exists. Limit 0 missing parts | harness | `incidents` | the first release |

### 3.10 Git, pull requests and review

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-91 | Commit header matches `type(scope)!: summary`. `docs` and `chore` never touch `[commits] code_globs`. No merge commit, from the merge base to the head | git harness | fast | gate | header 72 characters. Trailer at least 8 words, 0 merge commits | `commits` |
| QM-91.trailers | The [GIT-02](git-review.md#git-02-the-body-says-why-and-carries-the-required-trailers) trailer rules of QM-91: each checked trailer value has at least 8 words and is not made of blocklist words. A checked trailer key outside the trailer block is a finding. The `commit-msg` hook prints each finding and still passes | git harness | fast | report | trailer at least 8 words, inside the trailer block | `commits` |

A missing or empty required `Harness-change:` trailer fails QM-91.
Other trailer findings appear in the `QM-91.trailers` report.
`commits` accepts a COMPAT-01 surface ID in `Api-change:`.

Reviewers read each trailer and check `fix` commits for breaking changes.
The Rust pack plans a semantic version check (QM-37).

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-92 | Pull request size | harness | `pr-size` | M1 |
| QM-93 | Pull request evidence: body rules, judgment checklist answered. Limit 0 failed rules | harness | `pr-evidence` | M1 |
| QM-94 | `CODEOWNERS` covers every protected path. No dead pattern. Limit 0 gaps | harness | `codeowners` | M1 |
| QM-95 | Review and delivery report: review coverage, veto rate, useful comments, change entropy per pull request, adapted DORA five | harness with `gh` | `review-report` | never |
| QM-160 (**Proposed**) | Reviewer output form. Check grammar, label and severity pairs, known rule ID and `Review:` SHA range. A gate rule requires blocker severity. Verify the file, lines, evidence and counts. Report part: a cited QM ID is checked at report until the QM parse has a stage field. Size parts: quote length, finding size and count | harness | `review-format` | SQ-45, then M1 (exact parts). A QM parse with a stage field (cited QM ID part). Never (size parts) |
| QM-161 (**Proposed**) | Author replies. Exact parts: one reply per blocker and major, reply grammar, `Fixed in` commit in range and not a merge, issue key not the pull request's own. Report parts: fix touches the finding's path, reason length, open blockers | harness, CI only | `review-replies` | SQ-45, then M1 (exact parts). Never (report parts) |
| QM-208 (**Proposed**) | `CHANGELOG.md` changed in a pull request that the release tool did not open. Limit 0 changed lines | harness with git, CI only | `changelog` | M1 |
| QM-209 (**Proposed**) | Tangle signal: units per commit outside the cross-cutting scopes. Limit flag above 1 unit | harness | `commits` | ADR, after the M1 baseline |
| QM-210 (**Proposed**) | Reviewer catch rate on the SQ-14 seeded diffs, rerun on each reviewer prompt change. Limit none until a baseline. ADR sets the floor | harness over the SQ-14 eval | `reviewer-eval` | SQ-14 and SQ-57, then ADR |

### 3.11 Harness and agent process

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-96 | Line counts of the root `AGENTS.md` and `CLAUDE.md`, of their Safety section and of each nested `AGENTS.md`. Sections in order. No repeated line. An `AGENTS.override.md` anywhere | harness | fast | gate | 100 lines. Safety at most 20 lines. Nested `AGENTS.md` at most 40 lines | `agents-md` |
| QM-100 | Each step reports `examined`. Zero or no count prints `UNKNOWN` and fails ([HAR-09](harness.md#har-09-a-step-that-examined-nothing-fails)) | `verify` | every tier | gate | examined above 0 | every step |
| QM-103 | Wall time per tier and per step, warm cache ([section 4.1](#41-tier-budgets-qm-103)) | `verify` | every tier | report | the tier budgets | every tier |
| QM-108 | Paths under `.worktrees/`, `.harness/` or `.artifacts/` in the diff. An ADR whose status moves to Accepted without the owner's approval of the head commit | harness with `gh`, merge-base build | full, CI | gate | 0 local-state paths, 0 ADRs moved to Accepted without approval | `protected-diff` |
| QM-108.unapproved | A path that [harness.md section 8](harness.md#8-protected-files) protects, changed with no code owner's approval of the head commit | harness with `gh`, merge-base build | full, CI | report | none. List protected changes for PR review | `protected-diff` |
| QM-108.core | A core path of [harness.md section 12.1](harness.md#121-merge-base-checks) changed in a CI pull request run with no owner approval of the head commit | harness with `gh`, merge-base build | full, CI | report | none. List core changes for PR review | `protected-diff` |
| QM-108.core-local | A protected or core path changed in a run with no approval to read, such as a local run | harness with `gh`, merge-base build | full, CI | report | none. A run with no approval to read lists protected and core changes with the next step | `protected-diff` |
| QM-108.approved | Protected-diff findings that a code owner's approval of the head commit passed | harness with `gh`, merge-base build | full, CI | report | none. Listed for the owner | `protected-diff` |

For QM-100, a narrower input glob requires a protected change to `harness/gates.toml`.
QM-108 compares Git trees for all edits. Installed projects use the pinned runner.

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-97 | Skill limits | harness | `skills` | M1 |
| QM-98 | Doc formats: ADRs, plans, research notes, placeholders, gitignore, shared agent files. Research recheck date at most 6 months after the note date | harness | `adr`, `plans`, `research`, `placeholders`, `gitignore`, `shared-agent-files` | M1 |
| QM-105 | Changed files outside the plan's `Paths:` list | harness | `scope` | ADR, after M1 |
| QM-107 | History: churn, hotspots, cross-unit change coupling, agent code no human reviewed | kimun after SQ-17, or harness over `git log` | `history` | never |

### 3.12 Single purpose proxies

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-113 | Public items per module. Limit start value 20, no evidence | pack parser and project check (rust: syn harness) | `single-purpose` | never. Ratchet after M1 |
| QM-114 | Fan-out: `use` items per module that name other project modules | pack parser and project check (rust: syn harness) | `single-purpose` | never. Ratchet after M1 |

### 3.13 Design records

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-162 (**Proposed**) | Hits of T1, T2, T5 and T6 with no resolving `Design:` trailer. Report: `Design: none` count, old-record pairings, and lines T3, T4, R1 and R2. Limit 0 unresolved. Report lines have no limit | pack package metadata. Own check (rust: harness with cargo_metadata and git) | `design-trigger` | SQ-46 (triggers). Never (report lines) |
| QM-163 (**Proposed**) | Design section parts, two or more alternatives with a reason line, Quality goals IDs that resolve. Reason line length | harness | `plans` | M1 (parts and IDs). ADR (length) |
| QM-164 (**Proposed**) | ADR driver coverage: driver IDs listed, each option's pros and cons name every driver ID, the outcome cites at least one driver ID. Limit 0 gaps | harness | `adr` | never. It proves shape only |
| QM-165 (**Proposed**) | ADR graph: two-way supersede links, no reused number, no ADR file deleted against the merge base, an Accepted ADR changed only in its status line | harness with git | `adr` | M1 |
| QM-166 (**Proposed**) | `check:` confirmations that do not resolve to a step and a fitness row with a planted-fault test. Steps removed while an Accepted ADR names them. `manual:` share. Limit 0 unresolved. Share has no limit | harness | `fitness` | M1 (resolution). Never (share) |
| QM-168 (**Proposed**) | Erosion share per unit and per pull request | pack metrics tool (rust: bca) | `complexity` | never |

### 3.14 Clarity

Packs define **Proposed** `clarity` rows QM-169 to QM-173 and their parts.
Record exceptions in `harness/architecture.toml` under `clarity_allow` ([section 1.9](#19-allow-list-schema)).

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-174 (**Proposed**) | Bare numeric literals per unit | pack parser and project check (rust: syn harness) | `clarity` | never |

### 3.15 Design patterns

Packs define **Proposed** `patterns` rows QM-175 to QM-183.

### 3.16 Data structures

Packs define **Proposed** data structure rows QM-184 to QM-186 and QM-212.

### 3.17 Algorithms

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-188 (**Proposed**) | Functions in scope with no `# Complexity` section or no `O(` token. A doc class that differs from its scaling entry. A hot-path entry with no function | pack parser and project check (rust: syn harness) | `complexity-docs` | M1 |
| QM-189 (**Proposed**) | Ir ratio r = Ir(8N) / Ir(N) per `scaling` entry, for the typical pair and the worst-case pair. A "fits a lower class" line | pack count harness (rust: Gungraun, Linux CI only) | `perf-scaling` | SQ-53, then ADR |
| QM-190 (**Proposed**) | Peak live bytes ratio and block ratio at N and 8N per `scaling` entry. Limit same class limits as QM-189 | counting allocator tests | `perf-heap` | ADR |
| QM-191 (**Proposed**) | Any `disallowed_methods` expect whose reason has no prefix from [section 1.10](#110-reason-grammar-for-disallowed-lint-expects). A `bound:` const that does not resolve. A `once:` call inside a loop in its own item. Report part: a `bound:` const that no comparison in the function uses. A `once:` helper called from a loop | pack parser and project check (rust: syn harness) | `bound-reasons` | M1 (gate part), after the owner settles the missing prefixes. SQ-54 (report part) |
| QM-192 (**Proposed**) | Loop-aware idiom findings of DES-17. Hand-written algorithm hints | pack parser and project check (rust: syn harness) | `algo-lint` | SQ-54, then ADR |
| QM-193 (**Proposed**) | Batch scenarios in `call_bounds` with no call-count test, or with a test that writes the bound as a literal | pack parser and project check (rust: syn harness) | `call-counts` | M1 |
| QM-194 (**Proposed**) | A per-item `.await` inside a loop body or an adapter closure | pack parser and project check (rust: syn harness) | `algo-lint` | SQ-54, then ADR |
| QM-195 (**Proposed**) | Algorithms modules with no model property test. Model code that names the module under test | pack parser and project check (rust: syn harness) | `input-tests` | M1 |

## 4. Tier budgets and output budgets

### 4.1 Tier budgets (QM-103)

Only this table defines where tiers run.

| Tier | Runs | Network | Budget | Report target |
| --- | --- | --- | --- | --- |
| fast | agent loop, CI on push. The pre-commit hook runs only its in-process checks and format steps | none | under 3 minutes warm | 30 seconds for a one-unit change |
| full | CI on each pull request, required to merge. A local run is optional | registry, plus pinned CI-only packages for `defer_to_ci` steps | under 15 minutes | none |
| scheduled | nightly CI, weekly jobs, release tags | yes | none | none |

QM-103 compares elapsed time per tier and step with the budgets. Excess time is report only.
A [harness timeout](harness.md#33-verify-fast-and-verify-full) fails the run. The protected file `harness/gates.toml` assigns steps to tiers.

On success, `verify` prints a summary. Notes can add lines.
On failure, it prints at most [40 lines](harness.md#33-verify-fast-and-verify-full).

### 4.2 Scheduled steps

At installation, the core pack supplies one scheduled step. For QM-82, the `links-online` step uses lychee to check external links.
Failures do not block pull requests. See [the reporting rules](harness.md#7-quality-gate).
With `--ci`, timeouts with no error give a REPORT row, because a timeout does not show a dead link. Check a repeated row by hand.

## 5. Ratchet files

Each [ratchet file](harness.md#101-how-the-ratchet-works) comes with its step.

| File | Holds | Rows |
| --- | --- | --- |
| `harness/ratchets/file-size.toml` | code-line count of each file over the QM-14 fail limit | QM-14 |
| `harness/ratchets/debt-marks.toml` | `debt:` suppression count per lint, total debt markers | QM-29, QM-27 |
| `harness/ratchets/duplication.toml` | duplicated-token share and clone count | QM-23 |
| `harness/ratchets/suppressions.toml` | escape-hatch counts per kind and unit: zero-assert tests, deny policy skip entries, and the pack's own hatches (rust: `ignore` doc examples, cargo-vet exemptions, QM-109 expects) | QM-42, QM-61, and pack rows QM-39, QM-68, QM-109 |
| `harness/ratchets/coverage.toml` | line coverage per unit | QM-53 |
| `harness/ratchets/mutation.toml` | mutation score per unit | QM-50 |
| `harness/ratchets/arch.toml` | coupling values and SDP violations per unit | QM-35 |

Heap bounds (QM-75) use `harness/perf.toml` outside the ratchets.

## 6. Quality history

From the first ratchet run, `harness ratchet update` appends one JSON line per changed value to `docs/quality/history.jsonl`.
There is no scorecard file.

### 6.1 Rules

1. Exclude report values from the agent's success signal.
2. A tool upgrade requires a protected edit to `harness/tools.toml`. The upgrade resets each ratchet whose value changes.

## 7. Rows in language packs

Pack supplements own these IDs. Never reuse them here.

| IDs | Pack |
| --- | --- |
| QM-01 to QM-09, QM-13, QM-19, QM-20, QM-25, QM-26 | rust (`packs/rust/standards/quality-measures.md`) |
| QM-33, QM-34, QM-36, QM-37, QM-39, QM-54, QM-58, QM-68 | rust |
| QM-78, QM-84, QM-85, QM-109, QM-130, QM-133, QM-137 | rust |
| QM-169 to QM-173, QM-175 to QM-186, QM-196 to QM-199, QM-201, QM-212 | rust |

## 8. Not in the template

These measures belong to the source product. Keep their IDs unused.

| ID | Why |
| --- | --- |
| QM-59 | Protocol conformance suite of one product. |
| QM-60 | Generated SDK type checks of one product. |
| QM-77 | Startup budget of one product's binary. PERF-07 asks the project for its own row. |
| QM-88 | One product's exit code table. |
| QM-131 | Shutdown order of one product's daemon and gateway. |
| QM-134 | Contract snapshots of one product's surfaces. |
| QM-136 | Target support tiers of one product. |
| QM-138 | Telemetry privacy test with one product's fixture. |
| QM-139 | Telemetry schema of one product. |
| QM-167 | One product's architecture crate block. |
| QM-206 | One product's config reference. |
