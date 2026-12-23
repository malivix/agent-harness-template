# Quality measures

Status: **Decided**
Owner: the owner
Date: 2026-12-05

This file defines every number that a check enforces. Only the owner changes a row. Pack supplements add rows under the section 3 headings.

## 1. How to read a row

### 1.1 Columns

- **ID**: a suffix names a part, such as `QM-40.early-exit`.
- **Measure**: what the check counts. A planned row gives its limit here.
- **Threshold**: the limit. A "start value" is a first guess that a baseline replaces.
- **Step**: the step ID in `harness/gates.toml`.
- **Gate trigger**: what moves a planned row to `gate`: a milestone (`M1` is the project's first), an event, a spike `SQ-NN` that the project runs, `ADR` or `never`.

### 1.2 Stages

- `planned`: no check exists yet. Every row with a Gate trigger is planned.
- `report`: the step writes a number and never fails.
- `baseline`: the number is recorded on real code.
- `ratchet`: the number may not get worse than its stored value.
- `gate`: a breach fails the tier.

### 1.3 Tools by role

"harness" is an own check in the runner, and "parser" one on the pack's parser. For the other roles, Rust uses clippy (lint), bca (metrics), cargo-nextest (tests), cargo-llvm-cov (coverage), cargo-mutants (mutation), trycmd (CLI cases), cargo-deny (deny) and Gungraun on Linux CI (counts).

### 1.4 Order of stages

[HAR-07](harness.md#har-07-a-new-measure-starts-at-report) sets the order and [HAR-08](harness.md#har-08-only-a-verified-tool-or-a-tested-own-check-can-gate) says which row can gate.

### 1.5 Rows that run from `harness init`

Every row with a Stage column runs from the start. The packs add rows, such as QM-01, QM-05, QM-33 and QM-39 in Rust.

### 1.6 Proposed row changes

These changes are **Proposed**. The current rows apply.

| Row | Proposed change |
| --- | --- |
| QM-87 | Check each subcommand that takes a path with a non-UTF-8 path on Unix and a non-ASCII name. |
| QM-79 | Also report estimated cycles and cache hits from `perf-counts`. |
| QM-96.generated | New row: each file that `harness sync` writes equals what sync would write now. Tier fast, stage gate, threshold 0, step `generated-drift`. |
| QM-22 | Report each new copy in function bodies of non-test code, also with new names. At least 60 tokens and 5 lines (`[duplicates]` in `harness/project.toml`). Step `duplicates`, fast tier, report. |
| QM-40 | Also count a test that the pack's lister (`[[test_list]]` in `harness/project.toml`) shows only at the merge base. Step `test-lists`, full tier, report. |
| QM-05 | Count type-checker errors (mypy, tsc) in the python and typescript packs. |
| QM-82 | Check web links in the scheduled step `links-online` (lychee), report only. |

### 1.7 Changing a row

A change of threshold, stage or tool is [tier T3](agent-conduct.md#autonomy-tiers).

1. Open an issue with the row, the old value and the new value.
2. In one commit, change the row, its `harness/quality.toml` key and the tool settings.
3. For a move to `gate`, write the HAR-07 ADR.

### 1.8 Approved gates

The owner approved these gates, each at its trigger: QM-01 to QM-08, QM-10, QM-11, QM-13, QM-14, QM-29, QM-33, QM-37, QM-38, QM-49, QM-57, QM-58, QM-61, QM-64, QM-66, QM-80 to QM-82, QM-91 (header rules), QM-96 to QM-98.

### 1.9 Allow list schema

**Proposed**. An entry under a new allow list key has `path` or `name` (never both), `part` (the exempt part letter or lint), `reason` and `owner`.

### 1.10 Reason grammar for disallowed lint expects

**Proposed**. The `reason` of a disallowed-method or disallowed-type suppression starts with one of these prefixes.

- `internal keys:` a hasher for keys the project makes, with a `bench:<id>` or `ADR NNNN` (DES-13, QM-184).
- `bound:` a linear call in a loop, with the constant that bounds the loop (DES-17, QM-191).
- `once:` a single linear call outside every loop and adapter closure (DES-17, QM-191).
- `adapter:` a call in the one module that a ban excepts (ASYNC-05, ASYNC-06, CODE-41, QM-191).

## 3. Catalogue

Packs use the same headings, so never rename one. IDs 115 to 129 and 187 are unused.

| Retired IDs | What replaces them |
| --- | --- |
| QM-30, QM-83, QM-110, QM-111, QM-112, QM-154 to QM-159, QM-207 | review |
| QM-31, QM-32, QM-62 | `deps-policy` and each pure unit's lint config |
| QM-101 | the planted-fault tests in `test` |
| QM-102 | HAR-13 |
| QM-108.listed | the full-tier `protected-diff` step |
| QM-99, QM-104, QM-106 | nothing |

### 3.1 Format, build and lints

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-211 (**Proposed**) | `.gitattributes` holds `* text=auto eol=lf` and no later `eol=crlf` | harness | `gitattributes` | M1 |

### 3.2 Size and complexity

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-10 | Function length in code lines | lint | fast | gate | 80 | `clippy` |
| QM-11 | Arguments per function, bool parameters per function, bool fields per struct | lint | fast | gate | 5, 1, 2 | `clippy` |
| QM-12 | Block nesting, with `impl`, `trait` and inline `mod` items | lint | fast | gate | 5 | `clippy` |

These limits lack evidence. After SQ-22, an ADR can lower QM-10 to 60 and QM-12 to 4.

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-14 | File length in code lines, without test modules. Warn 500, fail 600 | harness | `file-size` | M1 |
| QM-15 | Cyclomatic complexity per function, `?` not counted. Limit 10 | metrics | `complexity` | SQ-01 |
| QM-16 | Cognitive complexity per function. Limit 15, hint at 10 | metrics | `complexity` | SQ-01 |
| QM-17 | Functions per impl, methods and summed complexity (WMC) per type. Limit 20, 40 | metrics, parser | `complexity` | SQ-01 |
| QM-18 | Halstead, ABC, maintainability index, exits, tokens per function, LOC kinds | metrics | `metrics` | never |
| QM-21 | CRAP per function: complexity squared times missing coverage cubed, plus complexity. Limit 30 | CRAP tool | `crap` | SQ-18, then after 4 weekly runs |

### 3.3 Duplication, dead code and debt

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-22 | New exact clones in non-test code, from 50 tokens and 6 lines. Limit 0 | jscpd or a pack tool | `dupes` | SQ-02 |
| QM-23 | Duplicated token share. Ceiling 3 percent | same | `dupes` | ADR |
| QM-24 | Near-miss clones. Similarity 0.8 | same | `dupes-near` | never |
| QM-27 | TODO without an issue key (limit 0), total debt markers | harness | `todo-comments` | M1 |
| QM-28 | Commented-out code on changed lines | parser | `commented-code` | SQ-13 |
| QM-29 | Debt marks per lint. The count only falls | harness | `debt-marks` | M1 |

### 3.4 Structure and API

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-35 | Unit coupling, instability, abstractness, distance, dependencies on less stable units, propagation cost, graph depth | harness | `arch-metrics` | never. Ratchet after 12 weekly runs |
| QM-200 (**Proposed**) | `if`, `match` and loops in bin units outside `fn main`. Start value 0, no evidence | parser | `bin-wiring` | ADR, after the M1 baseline |

### 3.5 Tests: pass, integrity and hygiene

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-38 | Failed tests in one run with zero retries. A test past its kill limit fails | tests | fast (changed units), full (all units) | gate | 0 | `test`, `test-all` |
| QM-40 | Test weakening since the merge base: a removed or skipped test, fewer assertions, a changed `assert_eq!` expected side, a changed `.snap` or trycmd file, or `test`, `doctest` or `autotests = false` in a manifest | parser, git | full (CI) | report | 0 without a `Test-change:` trailer | `test-integrity` |
| QM-40.early-exit | A `return` or `?` before the first assertion | parser, git | full (CI) | report | 0 | `test-integrity` |
| QM-40.disclosed | QM-40 findings with a trailer | parser, git | full | report | none | `test-integrity` |
| QM-40.approved | QM-40 findings that a code owner's approval of the head commit passed | parser, git | full (CI) | report | none | `test-integrity` |
| QM-40.unapproved | QM-40 findings with a trailer and no such approval | parser, git | full (CI) | report | none | `test-integrity` |

QM-40 findings never fail the run. The trailer discloses a weakened test and never approves it. The independent review decides.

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

### 3.6 Test strength and input space

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-52 | Covered share of the executable lines among added or changed lines. Unmapped lines are counted apart | coverage | full (CI) | report | 90 percent | `diff-coverage` |

QM-52 gates for core units after M1 and SQ-05, and never for other units. Total coverage has no minimum.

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

### 3.7 Supply chain and security

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-61 | Licence, ban, duplicate, wildcard and source findings under the deny policy, offline | deny | full | gate | 0. Unmaintained and unsound `all`. Yanked `deny`. Licence confidence 0.93. Database staleness 7 days | `deps-policy` |
| QM-214 (**Proposed**) | New secrets since the merge base: a private key, a provider token, or a new key or environment file. Git-ignored files do not count. QM-65 adds the history | harness | fast | gate | 0 | `secrets` |
| QM-214.disclosed (**Proposed**) | QM-214 findings in a file that a `Not-a-secret:` trailer names | harness | fast | report | none | `secrets` |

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

### 3.8 Performance and size

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-73 | Instructions per benchmark against the default branch. Start value 3 percent, set from noise | counts | `perf-counts` | SQ-09 |
| QM-74 | Benchmarks of `harness/perf.toml` present, limit 100 percent. Drops over 20 percent flagged | harness | `perf-counts` | SQ-09 |
| QM-75 | Heap blocks and bytes per scenario, zero in hot paths | allocator tests | `perf-heap` | ADR |
| QM-76 | Stripped binary size per target, default and full features | harness | `binary-size` | ADR |
| QM-79 | Wall time, latency percentiles, peak RSS, build times, generated code size, size by unit | timing tools | `perf-wall` | never |

### 3.9 Docs, prose, CLI output and logs

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-82 | Broken local links, heading anchors and backticked paths, paths that differ only by case. Outside links in the scheduled tier | harness, lychee | fast (local), scheduled (outside) | gate | 0 | `links` |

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

### 3.10 Git, pull requests and review

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-91 | Commit header `type(scope)!: summary`, no `docs` or `chore` commit on `[commits] code_globs`, no merge commit, required `Harness-change:` trailer present | git harness | fast | gate | header 72 characters, trailer at least 8 words, 0 merge commits | `commits` |
| QM-91.trailers | Other [GIT-02](git-review.md#git-02-the-body-says-why-and-carries-the-required-trailers) trailer values that are too short, made of blocklist words or outside the trailer block | git harness | fast | report | trailer at least 8 words, inside the trailer block | `commits` |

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

### 3.11 Harness and agent process

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-96 | Lines of the root `AGENTS.md` and `CLAUDE.md`, of Safety and of each nested `AGENTS.md`. Section order, repeated lines, an `AGENTS.override.md` | harness | fast | gate | 100 lines. Safety at most 20 lines. Nested `AGENTS.md` at most 40 lines | `agents-md` |
| QM-100 | The `examined` count of each step (HAR-09) | `verify` | every tier | gate | above 0 | every step |
| QM-103 | Wall time per tier and per step, warm cache | `verify` | every tier | report | [section 4.1](#41-tier-budgets-qm-103) | every tier |
| QM-108 | Committed `.worktrees/`, `.harness/` or `.artifacts/` paths. An ADR moved to Accepted without the owner's approval of the head commit | harness | full, CI | gate | 0 paths, 0 ADRs | `protected-diff` |
| QM-108.unapproved | A [protected path](harness.md#8-protected-files) changed with no code owner's approval of the head commit | harness | full, CI | report | none | `protected-diff` |
| QM-108.core | A [core path](harness.md#121-merge-base-checks) changed in a CI pull request run with no such approval | harness | full, CI | report | none | `protected-diff` |
| QM-108.core-local | A protected or core path changed in a run with no approval to read | harness | full, CI | report | none | `protected-diff` |
| QM-108.approved | Findings that such an approval passed | harness | full, CI | report | none | `protected-diff` |

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-97 | Skill limits | harness | `skills` | M1 |
| QM-98 | Formats of the files that the steps name. Research recheck date at most 6 months after the note date | harness | `adr`, `plans`, `research`, `placeholders`, `gitignore`, `shared-agent-files` | M1 |
| QM-105 | Changed files outside the plan's `Paths:` list | harness | `scope` | ADR, after M1 |
| QM-107 | Churn, hotspots, cross-unit change coupling, agent code no human reviewed | kimun after SQ-17, or harness | `history` | never |

### 3.12 Single purpose proxies

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-113 | Public items per module. Start value 20, no evidence | parser | `single-purpose` | never. Ratchet after M1 |
| QM-114 | `use` items per module that name other project modules | parser | `single-purpose` | never. Ratchet after M1 |

### 3.13 Design records

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-162 (**Proposed**) | Hits of a [design trigger](design.md#11-design-triggers) with no resolving `Design:` trailer. Limit 0 | harness | `design-trigger` | SQ-46 (triggers). Never (report lines) |
| QM-163 (**Proposed**) | Design section parts, two or more alternatives with a reason, resolving goal IDs | harness | `plans` | M1 (parts, IDs). ADR (reason length) |
| QM-164 (**Proposed**) | ADR driver IDs that an option or the outcome does not name. Limit 0 | harness | `adr` | never. It proves shape only |
| QM-165 (**Proposed**) | ADR graph: two-way supersede links, no reused number or deleted file, an Accepted ADR changed only in its status line | git harness | `adr` | M1 |
| QM-166 (**Proposed**) | ADR `check:` confirmations without a live step and planted-fault test (limit 0), `manual:` share | harness | `fitness` | M1. Never (share) |
| QM-168 (**Proposed**) | Erosion share per unit and per pull request | metrics | `complexity` | never |

### 3.14 Clarity

Packs hold the **Proposed** rows QM-169 to QM-173, with exceptions in `harness/architecture.toml` under `clarity_allow` (section 1.9).

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-174 (**Proposed**) | Bare numeric literals per unit | parser | `clarity` | never |

### 3.15 Design patterns

Packs hold the **Proposed** rows QM-175 to QM-183.

### 3.16 Data structures

Packs hold the **Proposed** rows QM-184 to QM-186 and QM-212.

### 3.17 Algorithms

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-188 (**Proposed**) | Functions in scope without a `# Complexity` section and `O(` class that agree with the scaling entry | parser | `complexity-docs` | M1 |
| QM-189 (**Proposed**) | Instructions at 8N over N per `scaling` entry, typical and worst case | counts | `perf-scaling` | SQ-53, then ADR |
| QM-190 (**Proposed**) | Peak live bytes and blocks at 8N over N, with the class limits of QM-189 | allocator tests | `perf-heap` | ADR |
| QM-191 (**Proposed**) | A `disallowed_methods` expect without a [prefix](#110-reason-grammar-for-disallowed-lint-expects), an unresolved or unused `bound:` constant, a `once:` call in a loop | parser | `bound-reasons` | M1 (gate part), after the owner settles the missing prefixes. SQ-54 (report part) |
| QM-192 (**Proposed**) | Loop-aware idiom findings of DES-17, hand-written algorithm hints | parser | `algo-lint` | SQ-54, then ADR |
| QM-193 (**Proposed**) | Batch scenarios in `call_bounds` with no call-count test or a literal bound | parser | `call-counts` | M1 |
| QM-194 (**Proposed**) | A per-item `.await` in a loop or an adapter closure | parser | `algo-lint` | SQ-54, then ADR |
| QM-195 (**Proposed**) | Algorithms modules with no independent model property test | parser | `input-tests` | M1 |

## 4. Tiers

### 4.1 Tier budgets (QM-103)

Only this table defines where tiers run.

| Tier | Runs | Network | Budget |
| --- | --- | --- | --- |
| fast | agent loop, CI on push | none | under 3 minutes warm, target 30 seconds for a one-unit change |
| full | CI on each pull request, required to merge | registry, pinned CI-only packages for `defer_to_ci` steps | under 15 minutes |
| scheduled | nightly CI, weekly jobs, release tags | yes | none |

Only a [timeout](harness.md#33-verify-fast-and-verify-full) fails the run, never a missed budget.

### 4.2 Scheduled steps

The core pack supplies `links-online` (QM-82). With `--ci`, timeouts and no error give a REPORT row.

## 5. Ratchet files

Each [ratchet file](harness.md#10-debt-ratchet) in `harness/ratchets/` comes with its step: `file-size.toml` (QM-14), `debt-marks.toml` (QM-27, QM-29), `duplication.toml` (QM-23), `suppressions.toml` (QM-42, QM-61, pack QM-39, QM-68, QM-109), `coverage.toml` (QM-53), `mutation.toml` (QM-50) and `arch.toml` (QM-35).

The project's ratchet step adds one JSON line per changed value to `docs/quality/history.jsonl`. A tool upgrade resets each ratchet whose value changes.

## 6. Rows in language packs

| IDs | Pack |
| --- | --- |
| QM-01 to QM-09, QM-13, QM-19, QM-20, QM-25, QM-26, QM-33, QM-34, QM-36, QM-37, QM-39, QM-54, QM-58, QM-68, QM-78, QM-84, QM-85, QM-109, QM-130, QM-133, QM-137, QM-169 to QM-173, QM-175 to QM-186, QM-196 to QM-199, QM-201, QM-212 | rust (`packs/rust/standards/quality-measures.md`) |

## 7. Not in the template

| IDs | Why |
| --- | --- |
| QM-59, QM-60, QM-77, QM-88, QM-131, QM-134, QM-136, QM-138, QM-139, QM-167, QM-206 | Each measured one product. |
