# Quality measures

Status: **Decided**
Owner: the owner
Date: 2026-12-05

This file owns every number that a machine check enforces ([STD-04](README.md#std-04-a-checked-number-lives-in-quality-measuresmd)). Only the owner changes a row. `harness/quality.toml` is the machine copy of the rows whose step runs, and review keeps the two equal ([HAR-10](harness.md#har-10-every-step-has-one-qm-row)). Harness mechanics live in [harness.md](harness.md). Open spikes (`SQ-NN`) live in [open-spikes.md](../research/open-spikes.md). Each language pack adds rows in its supplement; a row keeps its ID wherever it lives.

## 1. How to read a row

Each QM row counts as a rule for review. Its Step column plays the part of `Checked by` ([STD-02](README.md#std-02-checked-by-is-true-at-the-stage-its-row-names)).

### 1.1 Columns

| Column | Meaning |
| --- | --- |
| ID | `QM-NN`, never reused. A part of a row has a suffix, such as `QM-40.early-exit`. Retired IDs are listed in [section 3](#3-catalogue). |
| Measure | What the check counts or compares, and its formula. A Rust construct in a measure is an example; the pack supplement gives each language's form. |
| Tool | The program that produces the number. A role such as "pack lint" means the tool the language pack names for that role; the Rust tool follows in brackets. "harness" means an own check in the runner. Versions live in `harness/tools.toml` only. |
| Tier | `fast`, `full` or `scheduled` ([section 4.1](#41-tier-budgets-qm-103)). |
| Stage | The stage now ([section 1.2](#12-stages)). |
| Threshold | The limit the check applies. A "start value" is a first guess that a baseline replaces. |
| Step | The step ID in `harness/gates.toml`. |
| Gate trigger | What moves a planned row to `gate`: a milestone, an event such as the first release, a spike `SQ-NN`, `ADR`, or `never`. `M1` means the project's first product milestone, `M2` and `M3` the next ones ([roadmap](../product/roadmap.md)). An `SQ-NN` names a spike of the background research; the project runs it again or replaces it before the row gates. |
| Counter | How an agent could fake a good number, and what stops it. Rows with a running step only. |

Planned rows, whose step does not exist yet, show only ID, Measure, Tool, Step and Gate trigger. A planned row marked **Proposed** joins on the owner's yes.

### 1.2 Stages

| Stage | Meaning |
| --- | --- |
| `planned` | No check exists yet. |
| `report` | The step writes a number and never fails. |
| `baseline` | The number is recorded on real code, M1 at the earliest. |
| `ratchet` | The number may not get worse than its stored value. |
| `gate` | A breach fails the tier. |

A report number never feeds the agent's success signal.

### 1.3 Abbreviations

| Term | Meaning |
| --- | --- |
| Ca, Ce, SDP | afferent and efferent unit coupling; the Stable Dependencies Principle |
| WMC | weighted methods per class: the sum of cyclomatic complexity over a type's methods |
| CRAP | complexity squared times missing coverage cubed, plus complexity |
| Ir | instructions executed, counted by the pack's count harness |

A mutant is a small change the tool makes to the code; a test that fails on it "catches" it. A clone is a run of code that appears twice.

### 1.4 Source names

The research behind each row lives in [docs/research/background/](../research/background/), with the file names `quality-*.md`.

### 1.5 How other files link a row

Link a row through its group anchor and name the ID in the link text, as in `[QM-10](quality-measures.md#32-size-and-complexity)`. The group headings of section 3 never change. A pack supplement uses the same group names.

### 1.6 Proposed row changes

These changes are **Proposed** and wait for the owner. The row text stays in force until then.

| Row | Proposed change |
| --- | --- |
| QM-87 | For each subcommand that takes a path, the cases add a non-UTF-8 path on Unix and a non-ASCII name, and the output names the path without a lossy change. Until the owner settles the print form, the case checks only that output does not fail. |
| QM-79 | Also reports estimated cycles and cache hits from the count harness summary that `perf-counts` writes for QM-73, report only. |
| QM-96.generated | New row: each file that `harness sync` writes (the managed part of `AGENTS.md`, `CLAUDE.md`, the agent settings, the `.codex` files, `CODEOWNERS`, the CI workflows, the git hooks) equals what sync would write now. Tool harness; tier fast; stage gate; threshold 0 differing files; step `generated-drift`. |
| QM-40 | Also counts a test that the pack's test lister (`[[test_list]]` of `harness/project.toml`) reports at the merge base and not at the head. Step `test-lists`, full tier, report. |
| QM-05 | In the python and typescript packs, type-checker errors (mypy, tsc) count under QM-05 too, as the rust pack's compiler diagnostics do under clippy. |
| QM-82 | Web links run as the scheduled step `links-online` (lychee), report only. |

### 1.7 Changing a row

A threshold, stage or tool change is a protected edit, at tier T3 ([autonomy tiers](agent-conduct.md#autonomy-tiers)):

1. Open an issue that names the row, the old value and the new value.
2. Edit the row here, its key in `harness/quality.toml` and the tool config it names (such as the pack's lint or deny config) in one commit.
3. For a promotion to `gate`, write the ADR that [HAR-07](harness.md#har-07-a-new-measure-starts-at-report) asks for. Only the owner accepts it.

A lower ratchet number is no row change. `harness ratchet update` writes it in the same commit as the fix.

### 1.8 Approved gates

The owner approved these rows as gates ([HAR-08](harness.md#har-08-only-a-verified-tool-or-a-tested-own-check-can-gate), item E3). Each one still gates only from its Gate trigger. Pack rows on this list are in the pack supplement.

| Group | Approved gates |
| --- | --- |
| 3.1, 3.2 | QM-01 to QM-08, QM-10, QM-11, QM-13, QM-14 |
| 3.3, 3.4 | QM-29, QM-33, QM-37 |
| 3.5, 3.6 | QM-38, QM-49, QM-57, QM-58 |
| 3.7 | QM-61, QM-64, QM-66 |
| 3.9 to 3.11 | QM-80 to QM-82, QM-91 (header rules), QM-96, QM-97, QM-98 |

### 1.9 Allow list schema

**Proposed**. A new allow list key in a harness file uses entries with `path` or `name` (never both), `part` (the part letter or lint skipped), `reason` and `owner`. Existing allow lists keep their form.

### 1.10 Reason grammar for disallowed lint expects

**Proposed**. The `reason` of a suppression of the pack's disallowed-method or disallowed-type lint is a prefix, a colon and a reason. Until the owner approves it, the pack's suppression rule (HAR-04 in the rust pack) governs every reason.

| Prefix | Meaning | Owner |
| --- | --- | --- |
| `internal keys:` | A hasher suppression in its collection module; the map holds only keys the project makes. Names a `bench:<id>` or `ADR NNNN`. | DES-13, QM-184 |
| `bound:` | A linear call inside a loop. The first word names the project constant that bounds the loop. | DES-17, QM-191 |
| `once:` | A single linear call that no loop or adapter closure in its item encloses. | DES-17, QM-191 |
| `adapter:` | A call inside the one module that a code.md ban names as its exception. | ASYNC-05, ASYNC-06, CODE-41, QM-191 |

## 2. Lifecycle and eligibility

- [HAR-07](harness.md#har-07-a-new-measure-starts-at-report) sets the path: `planned`, `report`, `baseline`, `ratchet`, then `gate` through an ADR the owner accepts. A rule by definition can skip to `gate`.
- [HAR-08](harness.md#har-08-only-a-verified-tool-or-a-tested-own-check-can-gate) sets who may gate: a third-party tool the research verified, or an own harness check with passing planted-fault tests ([HAR-12](harness.md#har-12-each-check-proves-it-can-fail)).
- A Gate trigger of `never` means the row stays at report for good.
- A tool outside the pack's own ecosystem runs only as a pinned CI-only step.

### 2.1 The starting gate set

These steps run from `harness init` on. Every other row is `planned` and names its Gate trigger. The core steps come from the template; the pack steps come from each language pack (the rust pack's are named here).

| Step | Rows | What fails at the start |
| --- | --- | --- |
| `commits` | QM-91 | a malformed header, a merge commit, or a `docs` or `chore` commit that touches `[commits] code_globs`; trailers report as `QM-91.trailers` |
| `agents-md`, `links` | QM-96, QM-82 | all findings |
| `protected-diff` | QM-108 | committed `.worktrees/`, `.harness/` or `.artifacts/` paths, and an ADR moved to Accepted without the owner's approval of the head commit |
| `test-integrity` | QM-40 | nothing; every finding is a report row |
| `fails-first` | QM-213 | nothing; report only, and CI skips |
| `verify` itself | QM-100 | a step that examined nothing |
| pack: format (rust `fmt`) | QM-01 | any format diff |
| pack: lint (rust `clippy`) | QM-05, QM-10 to QM-13, QM-109 | the lint table and the size limits |
| pack: tests (rust `test`, `test-all`, `doctest`) | QM-38, QM-39 | failing tests and doc tests |
| pack: rust `unsafe-scope` | QM-33 | `unsafe` outside unsafe crates |
| pack: `deps-policy` | QM-61 | licences, bans and sources under the deny policy, which also bans upward layer edges |
| pack: `diff-coverage` | QM-52 | nothing; report only |

On a pull request, `verify --ci` runs the core checks (`commits`, `test-integrity`, `test-lists`, `protected-diff`) in their default-branch form ([harness.md section 12.1](harness.md#121-merge-base-checks)). The QM-91 findings, local-state paths, an ADR moved to Accepted without approval, and a protected or core path changed without the owner's approval of the head commit (`QM-108.unapproved`, `QM-108.core`) fail. `QM-40.*` findings are report rows.

The fast-tier program steps have `timeout_s` values that sum to at most 480 seconds.

## 3. Catalogue

Retired IDs, never reused. The source project's git history holds their text. The numbers 115 to 129 and 187 were never used and stay unused. Rows that a language pack owns keep their IDs in the pack supplement (section 7); rows dropped as product rules are listed in section 8.

| IDs | Reason |
| --- | --- |
| QM-30, QM-110 | review: review reads each escape hatch and each code change without a test |
| QM-31, QM-32, QM-62 | config: the pack's dependency layer rules in `deps-policy` and each pure unit's lint config replace them |
| QM-83, QM-154 to QM-159 | style: the `prose` step and the STE writing rules are retired; writing rules are review only |
| QM-99, QM-104 | scorecard: the `measures-sync`, `scorecard` and `quality-report` commands were removed |
| QM-101 | tests: the planted-fault tests run in `test` |
| QM-102 | output: `verify` keeps its output cut ([section 4.1](#41-tier-budgets-qm-103)) |
| QM-106 | hooks: the `session-report` and Stop hooks were removed |
| QM-108.listed | merged: only the full-tier `protected-diff` step remains |
| QM-111, QM-112, QM-207 | review: their steps (`single-purpose` names and types, `branch-name`) are removed; review reads names, files and branches |

### 3.1 Format, build and lints


The format, build and lint rows are pack rows (QM-01 to QM-09, QM-109 in the rust pack). Each pack supplement lists its counters.

Rules these rows check: COMPAT-10 (QM-211), CODE-41 (through the pack's lint row).

Planned rows:

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-211 (**Proposed**) | `.gitattributes` holds `* text=auto eol=lf` and no later `eol=crlf` | harness | `gitattributes` | M1 |

### 3.2 Size and complexity

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-10 | Function length: lines of the span that hold code; blank and comment-only lines skipped | pack lint (rust: clippy `too_many_lines`) | fast | gate | 80 | `clippy` |
| QM-11 | Interface size: arguments per function; bool parameters per function; bool fields per struct | pack lint (rust: clippy) | fast | gate | 5; 1; 2 | `clippy` |
| QM-12 | Block nesting: enclosing blocks plus `impl`, `trait` and inline `mod` items | pack lint (rust: clippy `excessive_nesting`) | fast | gate | 5 (changed from 4) | `clippy` |

The limits are start values with no evidence; SQ-22 may lower QM-10 to 60 and QM-12 to 4 by ADR. Counters: one-caller helpers and context structs that bundle unrelated inputs (QM-10, QM-11), and an alias that hides a type score (QM-13, a pack row), are caught in review.

Rules these rows check: CODE-02, CODE-45, CODE-46.

Planned rows:

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-14 | File length in code lines, test modules excluded; limit warn 500, fail 600 | harness | `file-size` | M1 |
| QM-15 | Cyclomatic complexity per function, `?` not counted; limit 10 | pack metrics tool (rust: bca) | `complexity` | SQ-01 |
| QM-16 | Cognitive complexity per function; limit 15; 10 printed as an agent hint | pack metrics tool (rust: bca) | `complexity` | SQ-01 |
| QM-17 | Impl and type size: functions per impl, WMC, methods per type across impl blocks; limit 20; 40 | pack metrics tool, pack parser; own check (rust: bca and syn harness) | `complexity` | SQ-01 |
| QM-18 | Derived measures: Halstead volume and effort, ABC, maintainability index, exits, tokens per function, LOC kinds | pack metrics tool (rust: bca, tokei) | `metrics` | never |
| QM-21 | CRAP per function; limit 30 | pack coverage tool, pack CRAP tool (rust: cargo-crap with llvm-cov LCOV) | `crap` | SQ-18, then after 4 weekly runs |

### 3.3 Duplication, dead code and debt

Rules these rows check: CODE-09, CODE-10, HAR-03, [HAR-14](harness.md#har-14-every-escape-hatch-has-a-reason-and-is-counted), DOC-11, SEC-08, AGT-06, TEST-12.

Planned rows:

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-22 | New exact clones in non-test code; limit 0 new; block 50 tokens and 6 lines | jscpd or a pack clone tool (rust: cargo-dupes), chosen by SQ-02 | `dupes` | SQ-02 |
| QM-23 | Duplicated token share; limit ceiling 3 percent | same tool | `dupes` | ADR |
| QM-24 | Renamed and near-miss clones; limit similarity 0.8 | same tool, identifier and similarity modes | `dupes-near` | never |
| QM-27 | TODO without an issue key; total debt markers; limit 0 without key | harness | `todo-comments` | M1 |
| QM-28 | Commented-out code on changed lines | pack parser; own check (rust: syn harness) | `commented-code` | SQ-13 |
| QM-29 | Debt marks per lint; the count only falls | harness | `debt-marks` | M1 |

### 3.4 Structure and API


Counter: a dependency that does the unsafe work shows in the allowlist's unsafe column and QM-67. Layer edges are banned by the pack's dependency rules in `deps-policy` (QM-61).

Rules these rows check: the layer and unit flags of [code.md](code.md), GIT-12. The unsafe-scope, cycle and public API rows (QM-33, QM-34, QM-36, QM-37) are pack rows.

Planned rows:

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-35 | Unit coupling: Ca, Ce, instability, abstractness, distance, SDP violations, propagation cost, graph depth | pack package metadata; own check (rust: harness over cargo metadata) | `arch-metrics` | never; ratchet after 12 weekly runs |
| QM-200 (**Proposed**) | `if`, `match` and loop expressions in bin units; limit start value 0 outside `fn main`, no evidence | pack parser; own check (rust: syn harness) | `bin-wiring` | ADR, after the M1 baseline |

### 3.5 Tests: pass, integrity and hygiene

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-38 | Failed tests in one nextest run with zero retries; a test past its kill limit fails | pack test runner (rust: cargo-nextest) | fast (changed units), full (all units) | gate | 0 | `test`, `test-all` |
| QM-40 | Test weakening against the merge base: tests gone by path, name and body hash; fewer assertions per test; new skip attributes; changed `assert_eq!` expected sides; in CI, tests that `cargo nextest list` shows at the merge base and not at the head; `test = false`, `doctest = false` or `autotests = false` in a member manifest; a changed `.snap` or trycmd case file | pack parser; own check (rust: syn and git harness) | full (CI) | report | 0 without a `Test-change:` trailer, which discloses only | `test-integrity` |
| QM-40.early-exit | A `return` or `?` before the first assertion | pack parser; own check (rust: syn and git harness) | full (CI) | report | 0 | `test-integrity` |
| QM-40.disclosed | QM-40 findings that a `Test-change:` trailer disclosed in the full tier, kept for the evidence list | pack parser; own check (rust: syn and git harness) | full | report | none; listed for the owner | `test-integrity` |
| QM-40.approved | QM-40 findings that a code owner's approval of the head commit passed in CI | pack parser; own check (rust: syn and git harness) | full (CI) | report | none; listed for the owner | `test-integrity` |
| QM-40.unapproved | QM-40 findings that a trailer disclosed in CI with no code owner's approval of the head commit | pack parser; own check (rust: syn and git harness) | full, CI | report | none; listed for the record | `test-integrity` |
| QM-213 | New tests in the changed source files against the merge base that never failed in a run of the same checkout that the `test-runs` hook recorded; skips with no record, and the harness installs no hook that makes one | pack parser; own check (rust: syn and git harness) | fast | report | none; listed for the agent and the review | `fails-first` |

How a weakened test is disclosed (other files link here):

1. The agent adds a `Test-change: <why>` trailer to the commit. The trailer discloses a weakening and never approves it.
2. `test-integrity` records each finding as a report row. No QM-40 finding fails a run.
3. In CI, `test-integrity` runs from the merge-base build ([harness.md section 12.1](harness.md#121-merge-base-checks)).
4. The independent agent review before each merge is the stop for a weakened test.

Counters: QM-213, a recorded failure is any earlier failing run of the name, so review still reads the `Fails-first:` trailer and the test. QM-38, deleting or ignoring a failing test is a QM-40 finding. QM-40, body-hash matching catches a renamed test; asserting helpers count; the test-list compare catches tests switched off by build config and filters.

Rules these rows check: CODE-28, TEST-02, TEST-03, TEST-04, TEST-05, TEST-08, TEST-10, TEST-11, AGT-04.

Planned rows:

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-41 | Test-aware production code: `cfg(test)` logic outside test modules, test-name literals, CI variable reads, `eq` bodies that return a constant | pack parser; own check (rust: syn harness) | `test-integrity` | SQ-03 |
| QM-42 | Zero-assert tests, banned asserts, smell rules (empty test, sleep, `#[ignore]` without reason, print); limit 0 new | pack lint, pack parser; own check (rust: syn harness and clippy) | `test-integrity` | SQ-03 |
| QM-43 | Pending and unreferenced snapshots | pack snapshot tool (rust: cargo-insta, check mode) | `snapshots` | M1 |
| QM-44 | Flaky tests: stress runs of new and changed tests; scheduled hunt | pack test runner (rust: cargo-nextest stress and retry profile) | `stress`, `flaky-hunt` | M1 |
| QM-45 | Quarantine entries: age and share | pack test runner; own check (rust: harness with nextest overrides) | `quarantine` | M1 |
| QM-46 | Test time: kill limits; p50 and p95 per kind | pack test runner (rust: nextest slow-timeout) | `test`, `test-all` | ADR |
| QM-47 | Test names in behavior form, no `test_` prefix; limit 100 percent of new tests | pack lint; own check (rust: clippy `redundant_test_prefix`, harness) | `test-integrity` | M1 (prefix part); never (behavior form) |
| QM-48 | Test pyramid shape: count and time by kind | pack test runner (rust: nextest list and JUnit) | `test-shape` | never |
| QM-135 | On-disk state and config formats: each format version in `harness/formats.toml` has a fixture under `tests/fixtures/formats/` and a passing read or migration test; limit 0 missing fixtures or tests | pack test runner; own check (rust: harness with nextest) | `state-fixtures` | the first release that writes a format |
| QM-142 (**Proposed**) | Oracle smells per test: only test-local operands; identical operands; every assert under a condition, a closure or a non-literal loop; limit 0 new | pack parser; own check (rust: syn harness) | `test-integrity` | M1 (exact parts), SQ-37 (condition part) |
| QM-143 (**Proposed**) | `assert_eq!` and `assert_ne!` calls whose both sides are computed, without an `// oracle:` comment; limit 0 new | pack parser; own check (rust: syn harness with source spans) | `test-integrity` | SQ-37 and SQ-42 |
| QM-145 (**Proposed**) | Exact duplicate test bodies; limit 0 new groups | pack parser; own check (rust: syn harness, the QM-40 body hash) | `test-integrity` | M1 |
| QM-146 (**Proposed**) | Mock framework crates in the crate graph, dev-dependencies included | pack deny-policy tool (rust: cargo-deny `[bans] deny`) | `deps-policy` | M1 (ban list); SQ-60 (`exclude-dev` part) |
| QM-202 (**Proposed**) | Error enum variants that reach the binary and that no test names; limit 0 untested variants | pack parser; own check (rust: syn harness) | `error-tests` | M1, after the owner defines which enums count |

### 3.6 Test strength and input space

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-52 | Diff coverage: covered executable lines among added or changed lines, divided by executable lines among them; unmapped lines left out | pack coverage tool; own check (rust: own harness over llvm-cov JSON) | full (CI) | report | 90 percent | `diff-coverage` |

Core units gate after M1 and SQ-05; other units never gate. Coverage has no floor; mutants on changed lines carry the weight. Counter: the exclusion list is protected, and unmapped lines are counted and shown.

Rules these rows check: TEST-09, TEST-12, TEST-13.

Planned rows:

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-49 | Missed mutants on changed lines of core units; for test-only diffs, in the files those tests cover; changed lines of other units as a report; limit 0 missed; timeouts reported | pack mutation tool (rust: cargo-mutants, diff mode, explicit timeout) | `mutants` | M1 (core crates), SQ-04 (test-only diffs), ADR after SQ-04 (other crates) |
| QM-50 | Mutation score per unit, full sharded run | pack mutation tool (rust: cargo-mutants) | `mutants-all` | never |
| QM-51 | Pseudo-tested functions; unviable and timeout share; limit investigate unviable over 30 percent | pack mutation tool (rust: from mutants outcomes) | `mutants`, `mutants-all` | never |
| QM-53 | Line, region and function coverage per unit | pack coverage tool (rust: cargo-llvm-cov) | `coverage` | never |
| QM-55 | Property tests in listed modules; regression files append-only | pack parser; own check (rust: syn harness) | `input-tests` | M1 |
| QM-56 | Fuzz target per listed parser; corpus replay as a stable test | harness; plain tests | `input-tests`, `test-all` | M1 |
| QM-57 | Fuzz crashes; limit 0 in 300 s per target | pack fuzzer (rust: cargo-fuzz, nightly) | `fuzz` | M1 |
| QM-144 (**Proposed**) | Tests that fail on no caught mutant of their package; blast radius per caught mutant | pack test runner, pack mutation tool; own check (rust: harness over cargo-mutants logs and `cargo nextest list`) | `mutants-all` | never (gate); SQ-38 (ratchet) |
| QM-147 (**Proposed**) | Fail-first replay: the added or changed tests of a `fix` pull request, run against the merge-base sources; limit none at report | pack test runner; own check (rust: git and nextest harness) | `fail-first` | SQ-39 (report), ADR after 4 weeks of report (gate; the 4 weeks is a start value, **unverified**) |

### 3.7 Supply chain and security

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-61 | Licence, ban, duplicate, wildcard and source findings under `deny.toml`; advisories wait for a networked CI run | pack deny-policy tool (rust: cargo-deny, `--offline`) | full | gate | 0; unmaintained and unsound `all`; yanked `deny`; licence confidence 0.93; database staleness 7 days | `deps-policy` |

The deny policy's licence allow list follows LIC-03; unpublished project packages are exempt. Counter: an `ignore`, `skip` or `skip-tree` entry, or a lowered level, is a protected edit that review reads.

Rules these rows check: SEC-01, SEC-03, SEC-05, SEC-06, SEC-07, SEC-09, SEC-11; the pack rows add SEC-12 (QM-68).

Planned rows:

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-63 | Cooldown: config value; age of new lockfile entries; override variable in no committed file; limit 7 days | pack package manager; own check (rust: Cargo, harness) | `cooldown` | M1 (config), SQ-08 and SQ-26 (age) |
| QM-64 | Advisories on a fresh database | pack advisory tool (rust: cargo-audit) | `audit` | M1 |
| QM-65 | Secrets in staged changes and in history; limit 0 outside the allowlist | Kingfisher, validation off | `secrets` | SQ-07 |
| QM-66 | Workflow security; actions pinned by full SHA; no stored registry token; limit 0 at the regular persona; 100 percent pinned | zizmor offline, harness | `workflows` | M1 |
| QM-67 | Dependency health: unsafe in dependencies, unmaintained crates, libyears, name distance of new crates, dependency counts; limit name distance 2 or less is flagged | pack dependency health tools; own check (rust: cargo-geiger, cargo-unmaintained, cargo-outdated, harness) | `deps-health` | never |
| QM-69 | Release artifacts: embedded dependency list clean, SBOM complete, attestation verifies with the signer workflow | pack advisory tool, pack release tools (rust: cargo-auditable, cargo-audit, cargo-cyclonedx, GitHub attestation (CI only)) | `release-verify` | the first release |
| QM-70 | Reproducible release build; limit identical SHA-256 | harness | `repro` | SQ-20 |
| QM-71 | Threat model currency: a change in a trust-boundary path changes its `THREATS.md` entry; named enforcing tests exist | harness | `threats` | M1 |
| QM-72 | Secret canary in logs, traces and errors; limit 0 hits | integration test | `test`, `test-all` | M1 |
| QM-140 | Licence statement: root `LICENSE` files match the workspace SPDX expression; every manifest inherits `license`; `REUSE.toml` covers every tracked file; vendored and generated paths have their own annotation | harness | `licensing` | ADR |
| QM-141 | Third-party notices: each release archive holds a notices file generated from the locked graph of that binary, target and feature set, plus each bundled component outside the pack; limit 0 crates or components missing | pack notices tool; own check (rust: cargo-about, harness) | `notices` | SQ-33 |

### 3.8 Performance and size

Counts gate and wall time reports, because counts stay stable on shared runners.

Rules these rows check: PERF-02, PERF-04, PERF-05, PERF-06, PERF-07. The startup budget of PERF-07 is a project row the owner adds.

Planned rows:

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-73 | Instruction count per benchmark against the default branch, same runner; limit start 3 percent, set from noise | pack count harness (rust: Gungraun, Linux CI only) | `perf-counts` | SQ-09 |
| QM-74 | Required benchmarks present; drops over 20 percent flagged; limit 100 percent of `harness/perf.toml` IDs | harness | `perf-counts` | SQ-09 |
| QM-75 | Heap blocks and bytes per scenario; zero allocations in hot paths | counting allocator tests | `perf-heap` | ADR |
| QM-76 | Stripped binary size per shipped target, default and full feature builds | harness | `binary-size` | ADR |
| QM-79 | Wall-time benchmarks, request latency percentiles, peak RSS, build times, generated code size, size by unit | pack timing harness, pack size tools, pack build timings, pack package manager; own check (rust: Criterion, harness driver, hyperfine, Cargo timings, cargo-llvm-lines, cargo-bloat) | `perf-wall` | never |

### 3.9 Docs, prose, CLI output and logs

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-82 | Local links, heading anchors and backticked paths resolve; no two paths differ only by case; no file named `agents.md` in another case. lychee fetches outside links in the scheduled tier | harness; lychee | fast (local), scheduled (outside, opens an issue) | gate | 0 | `links` |

Counter: deleting a link instead of fixing it shows in review.

Planned rows:

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-80 | Markdown lint | rumdl | `markdown` | M1 |
| QM-81 | Spelling | typos-cli | `spelling` | M1 |
| QM-86 | Freshness: overdue research recheck dates, plans with no progress entry, stale doc symbols, untouched mapped docs; limit plans 14 days | harness | `freshness` | ADR (doc-map part, after M1); never (dates) |
| QM-87 | CLI cases: each subcommand has a help case, an error case and a `--json` case; `NO_COLOR` and no-TTY cases exist; limit 100 percent of subcommands | pack CLI case tool; own check (rust: harness with trycmd) | `cli-cases` | M1 |
| QM-89 | Error message style | pack parser; own check (rust: syn harness) | `error-style` | SQ-10 |
| QM-90 | Log event schema | pack parser; own check (rust: syn harness) | `log-schema` | SQ-10 |
| QM-132 | Error-code registry: every code string in source is in `contracts/error-codes.toml`; no entry removed, renamed or given a new kind; retired codes stay | pack parser; own check (rust: syn harness) | `error-codes` | ADR |
| QM-148 (**Proposed**) | Narration phrases in added comment lines | harness over the SQ-42 comment scanner | `comments` | the comment calibration spike (SQ-56) |
| QM-149 (**Proposed**) | Banners and block comments in source files | harness over the SQ-42 comment scanner | `comments` | M1 |
| QM-150 (**Proposed**) | Echo comments and two-word comments | harness over the SQ-42 comment scanner | `comments` | the comment calibration spike (SQ-56) |
| QM-151 (**Proposed**) | Plain comment density per function; comment lines removed where code stayed; limit start value 0.25, no evidence | harness over the SQ-42 comment scanner | `comments` | never |
| QM-152 (**Proposed**) | Doc summary shape: one sentence, ends with a period, plural heading names, exact echo of the item name, length | harness over the SQ-42 comment scanner | `doc-shape` | M1 (sentence, period, headings); the comment calibration spike, SQ-56 (exact echo); ADR after the M1 baseline (length) |
| QM-153 (**Proposed**) | Doc summary echo ratio and imperative first word; limit echo ratio above 0.5 | harness over the SQ-42 comment scanner | `doc-shape` | the comment calibration spike, SQ-56 (echo); never (first word) |
| QM-203 (**Proposed**) | Doc and harness data file names that break the name rule; limit 0 outside the fixed names | harness over `git ls-files` | `file-names` | M1 |
| QM-204 (**Proposed**) | Escape bytes in `NO_COLOR` and no-TTY CLI transcripts, and progress text on stdout | pack CLI case tool; own check (rust: harness with trycmd) | `cli-cases` | M1 |
| QM-205 (**Proposed**) | Incident notes: required parts, and the named regression test exists; limit 0 missing parts | harness | `incidents` | the first release |

### 3.10 Git, pull requests and review

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-91 | Commit header matches `type(scope)!: summary`; `docs` and `chore` never touch `[commits] code_globs`; no merge commit, from the merge base to the head | git harness | fast | gate | header 72 characters; trailer at least 8 words; 0 merge commits | `commits` |
| QM-91.trailers | The [GIT-02](git-review.md#git-02-the-body-says-why-and-carries-the-required-trailers) trailer rules of QM-91: each checked trailer value has at least 8 words and is not made of blocklist words; a checked trailer key outside the trailer block is a finding. The `commit-msg` hook prints each finding and still passes | git harness | fast | report | trailer at least 8 words, inside the trailer block | `commits` |

The QM-91 gate row keeps the trailer limit in its threshold, but its trailer findings report under `QM-91.trailers`. `commits` accepts an `Api-change:` value that names a COMPAT-01 surface ID.

Counter: a `fix` header for a break is caught by the pack's semver row (QM-37 in the rust pack); review reads each trailer.

Planned rows:

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-92 | Pull request size | harness | `pr-size` | M1 |
| QM-93 | Pull request evidence: body rules, judgment checklist answered; limit 0 failed rules | harness | `pr-evidence` | M1 |
| QM-94 | `CODEOWNERS` covers every protected path; no dead pattern; limit 0 gaps | harness | `codeowners` | M1 |
| QM-95 | Review and delivery report: review coverage, veto rate, useful comments, change entropy per pull request, adapted DORA five | harness with `gh` | `review-report` | never |
| QM-160 (**Proposed**) | Reviewer output form. Exact parts: grammar, label and severity pairs, known rule ID, gate-owned rule ID only at blocker, `Review:` SHA in range, file and lines exist, evidence found, counts match. Report part: a cited QM ID is checked at report until the QM parse has a stage field. Size parts: quote length, finding size and count | harness | `review-format` | SQ-45, then M1 (exact parts); a QM parse with a stage field (cited QM ID part); never (size parts) |
| QM-161 (**Proposed**) | Author replies. Exact parts: one reply per blocker and major, reply grammar, `Fixed in` commit in range and not a merge, issue key not the pull request's own. Report parts: fix touches the finding's path, reason length, open blockers | harness, CI only | `review-replies` | SQ-45, then M1 (exact parts); never (report parts) |
| QM-208 (**Proposed**) | `CHANGELOG.md` changed in a pull request that the release tool did not open; limit 0 changed lines | harness with git, CI only | `changelog` | M1 |
| QM-209 (**Proposed**) | Tangle signal: units per commit outside the cross-cutting scopes; limit flag above 1 unit | harness | `commits` | ADR, after the M1 baseline |
| QM-210 (**Proposed**) | Reviewer catch rate on the SQ-14 seeded diffs, rerun on each reviewer prompt change; limit none until a baseline; ADR sets the floor | harness over the SQ-14 eval | `reviewer-eval` | SQ-14 and SQ-57, then ADR |

### 3.11 Harness and agent process

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-96 | Line counts of the root `AGENTS.md` and `CLAUDE.md`, of their Safety section and of each nested `AGENTS.md`; sections in order; no repeated line; an `AGENTS.override.md` anywhere | harness | fast | gate | 100 lines; Safety at most 20 lines; nested `AGENTS.md` at most 40 lines | `agents-md` |
| QM-100 | Each step reports `examined`; zero or no count prints `UNKNOWN` and fails ([HAR-09](harness.md#har-09-a-step-that-examined-nothing-fails)) | `verify` | every tier | gate | examined above 0 | every step |
| QM-103 | Wall time per tier and per step, warm cache ([section 4.1](#41-tier-budgets-qm-103)) | `verify` | every tier | report | the tier budgets | every tier |
| QM-108 | Paths under `.worktrees/`, `.harness/` or `.artifacts/` in the diff; an ADR whose status moves to Accepted without the owner's approval of the head commit | harness with `gh`, merge-base build | full, CI | gate | 0 local-state paths; 0 ADRs moved to Accepted without approval | `protected-diff` |
| QM-108.unapproved | A path that [harness.md section 8](harness.md#8-protected-files) protects, changed with no code owner's approval of the head commit | harness with `gh`, merge-base build | full, CI | gate | 0 protected paths changed without the owner's approval of the head commit in CI (design D-6) | `protected-diff` |
| QM-108.core | A core path of [harness.md section 12.1](harness.md#121-merge-base-checks) changed in a CI pull request run with no owner approval of the head commit | harness with `gh`, merge-base build | full, CI | gate | 0 core changes without the owner's approval of the head commit in CI | `protected-diff` |
| QM-108.core-local | A protected or core path changed in a run with no approval to read, such as a local run | harness with `gh`, merge-base build | full, CI | report | none; a run with no approval to read lists protected and core changes with the next step | `protected-diff` |
| QM-108.approved | Protected-diff findings that a code owner's approval of the head commit passed | harness with `gh`, merge-base build | full, CI | report | none; listed for the owner | `protected-diff` |

Counters: QM-100, narrowing a step's input glob is a protected edit to `harness/gates.toml`. QM-108, the diff reads the tree, not the tool used, and runs from the merge-base build.

Planned rows:

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-97 | Skill limits | harness | `skills` | M1 |
| QM-98 | Doc formats: ADRs, plans, research notes, placeholders, gitignore, shared agent files; research recheck date at most 6 months after the note date | harness | `adr`, `plans`, `research`, `placeholders`, `gitignore`, `shared-agent-files` | M1 |
| QM-105 | Changed files outside the plan's `Paths:` list | harness | `scope` | ADR, after M1 |
| QM-107 | History: churn, hotspots, cross-unit change coupling, agent code no human reviewed | kimun after SQ-17, or harness over `git log` | `history` | never |

### 3.12 Single purpose proxies

Planned rows:

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-113 | Public items per module; limit start value 20, no evidence | pack parser; own check (rust: syn harness) | `single-purpose` | never; ratchet after M1 |
| QM-114 | Fan-out: `use` items per module that name other project modules | pack parser; own check (rust: syn harness) | `single-purpose` | never; ratchet after M1 |

### 3.13 Design records

Planned rows:

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-162 (**Proposed**) | Hits of T1, T2, T5 and T6 with no resolving `Design:` trailer. Report: `Design: none` count, old-record pairings, and lines T3, T4, R1 and R2; limit 0 unresolved; report lines have no limit | pack package metadata; own check (rust: harness with cargo_metadata and git) | `design-trigger` | SQ-46 (triggers); never (report lines) |
| QM-163 (**Proposed**) | Design section parts, two or more alternatives with a reason line, Quality goals IDs that resolve; reason line length | harness | `plans` | M1 (parts and IDs); ADR (length) |
| QM-164 (**Proposed**) | ADR driver coverage: driver IDs listed, each option's pros and cons name every driver ID, the outcome cites at least one driver ID; limit 0 gaps | harness | `adr` | never; it proves shape only |
| QM-165 (**Proposed**) | ADR graph: two-way supersede links, no reused number, no ADR file deleted against the merge base, an Accepted ADR changed only in its status line | harness with git | `adr` | M1 |
| QM-166 (**Proposed**) | `check:` confirmations that do not resolve to a step and a fitness row with a planted-fault test; steps removed while an Accepted ADR names them; `manual:` share; limit 0 unresolved; share has no limit | harness | `fitness` | M1 (resolution); never (share) |
| QM-168 (**Proposed**) | Erosion share per unit and per pull request | pack metrics tool (rust: bca) | `complexity` | never |

### 3.14 Clarity

Parts of the **Proposed** `clarity` rows. Exceptions go in the `clarity_allow` key of `harness/architecture.toml` ([section 1.9](#19-allow-list-schema) schema). QM-169 to QM-173 and their parts are pack rows.


Planned rows:

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-174 (**Proposed**) | Bare numeric literals per unit | pack parser; own check (rust: syn harness) | `clarity` | never |

### 3.15 Design patterns

The **Proposed** `patterns` rows (QM-175 to QM-183) are pack rows.



### 3.16 Data structures

The **Proposed** data structure rows (QM-184 to QM-186, QM-212) are pack rows.


### 3.17 Algorithms

Planned rows:

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-188 (**Proposed**) | Functions in scope with no `# Complexity` section or no `O(` token; a doc class that differs from its scaling entry; a hot-path entry with no function | pack parser; own check (rust: syn harness) | `complexity-docs` | M1 |
| QM-189 (**Proposed**) | Ir ratio r = Ir(8N) / Ir(N) per `scaling` entry, for the typical pair and the worst-case pair; a "fits a lower class" line | pack count harness (rust: Gungraun, Linux CI only) | `perf-scaling` | SQ-53, then ADR |
| QM-190 (**Proposed**) | Peak live bytes ratio and block ratio at N and 8N per `scaling` entry; limit same class limits as QM-189 | counting allocator tests | `perf-heap` | ADR |
| QM-191 (**Proposed**) | Any `disallowed_methods` expect whose reason has no prefix from [section 1.10](#110-reason-grammar-for-disallowed-lint-expects); a `bound:` const that does not resolve; a `once:` call inside a loop in its own item. Report part: a `bound:` const that no comparison in the function uses; a `once:` helper called from a loop | pack parser; own check (rust: syn harness) | `bound-reasons` | M1 (gate part), after the owner settles the missing prefixes; SQ-54 (report part) |
| QM-192 (**Proposed**) | Loop-aware idiom findings of DES-17; hand-written algorithm hints | pack parser; own check (rust: syn harness) | `algo-lint` | SQ-54, then ADR |
| QM-193 (**Proposed**) | Batch scenarios in `call_bounds` with no call-count test, or with a test that writes the bound as a literal | pack parser; own check (rust: syn harness) | `call-counts` | M1 |
| QM-194 (**Proposed**) | A per-item `.await` inside a loop body or an adapter closure | pack parser; own check (rust: syn harness) | `algo-lint` | SQ-54, then ADR |
| QM-195 (**Proposed**) | Algorithms modules with no model property test; model code that names the module under test | pack parser; own check (rust: syn harness) | `input-tests` | M1 |

## 4. Tier budgets and output budgets

### 4.1 Tier budgets (QM-103)

This table is the one place that says where each tier runs.

| Tier | Runs | Network | Budget | Report target |
| --- | --- | --- | --- | --- |
| fast | agent loop, pre-commit, CI on push | none | under 3 minutes warm | 30 seconds for a one-unit change |
| full | CI on each pull request, required to merge; a local run is optional | registry, plus pinned CI-only packages for `defer_to_ci` steps | under 15 minutes | none |
| scheduled | nightly CI, weekly jobs, release tags | yes | none | none |

QM-103 reports wall time per tier and per step against these budgets and never fails on them. A slow tier fails on the harness kill limits of [harness.md section 3.3](harness.md#33-verify-fast-and-verify-full). Counter: tier membership lives in the protected `harness/gates.toml`.

A passing `verify` prints its last line only, and a failing run prints at most 40 lines ([harness.md section 3.3](harness.md#33-verify-fast-and-verify-full)).

### 4.2 Scheduled steps

The core pack ships one scheduled step: `links` with outside link fetching (lychee), so the scheduled half of QM-82 runs from the start. It opens an issue on failure and never blocks a pull request.

## 5. Ratchet files

[harness.md section 10.1](harness.md#101-how-the-ratchet-works) defines how a ratchet works. Each ratchet file arrives with its step.

| File | Holds | Rows |
| --- | --- | --- |
| `harness/ratchets/file-size.toml` | code-line count of each file over the QM-14 fail limit | QM-14 |
| `harness/ratchets/debt-marks.toml` | `debt:` suppression count per lint, total debt markers | QM-29, QM-27 |
| `harness/ratchets/duplication.toml` | duplicated-token share and clone count | QM-23 |
| `harness/ratchets/suppressions.toml` | escape-hatch counts per kind and unit: zero-assert tests, deny policy skip entries, and the pack's own hatches (rust: `ignore` doc examples, cargo-vet exemptions, QM-109 expects) | QM-42, QM-61, and pack rows QM-39, QM-68, QM-109 |
| `harness/ratchets/coverage.toml` | line coverage per unit | QM-53 |
| `harness/ratchets/mutation.toml` | mutation score per unit | QM-50 |
| `harness/ratchets/arch.toml` | coupling values and SDP violations per unit | QM-35 |

Heap bounds (QM-75) live in `harness/perf.toml`, not a ratchet file.

## 6. Quality history

`harness ratchet update` appends one JSON line per changed ratchet number to `docs/quality/history.jsonl`, from the first ratchet run on. No scorecard file exists.

### 6.1 Rules

1. Report numbers never feed the agent's success signal.
2. A tool upgrade that changes a number resets that ratchet. The upgrade is a protected edit to `harness/tools.toml`.

## 7. Rows in language packs

These IDs live in a pack supplement and are never reused here.

| IDs | Pack |
| --- | --- |
| QM-01 to QM-09, QM-13, QM-19, QM-20, QM-25, QM-26 | rust (`packs/rust/standards/quality-measures.md`) |
| QM-33, QM-34, QM-36, QM-37, QM-39, QM-54, QM-58, QM-68 | rust |
| QM-78, QM-84, QM-85, QM-109, QM-130, QM-133, QM-137 | rust |
| QM-169 to QM-173, QM-175 to QM-186, QM-196 to QM-199, QM-201, QM-212 | rust |

## 8. Not in the template

Rows of the source project's product, dropped. Their IDs stay unused.

| ID | Why |
| --- | --- |
| QM-59 | Protocol conformance suite of one product. |
| QM-60 | Generated SDK type checks of one product. |
| QM-77 | Startup budget of one product's binary; PERF-07 asks the project for its own row. |
| QM-88 | One product's exit code table. |
| QM-131 | Shutdown order of one product's daemon and gateway. |
| QM-134 | Contract snapshots of one product's surfaces. |
| QM-136 | Target support tiers of one product. |
| QM-138 | Telemetry privacy test with one product's fixture. |
| QM-139 | Telemetry schema of one product. |
| QM-167 | One product's architecture crate block. |
| QM-206 | One product's config reference. |
