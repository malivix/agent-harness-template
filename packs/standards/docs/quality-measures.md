# Quality measures

Status: **Decided**
Owner: the owner
Date: 2026-12-24

This file defines every number that a check enforces. `harness/quality.toml` is its machine copy. Only the owner changes a row. The language packs add rows under the section 3 headings.

A measure without a check is not here. The template repository lists those and the retired IDs ([planned measures](https://github.com/malivix/agent-harness-template/blob/main/docs/research/planned-measures.md)). Never reuse an ID.

## 1. How to read a row

- **ID**: a suffix names a part, such as `QM-40.early-exit`.
- **Tool**: "harness" is an own check in the runner, "parser" one on the pack's parser. The pack supplement names the others.
- **Step**: the step ID in `harness/gates.toml`.
- **Stage**: how strict the row is. A row climbs in this order ([HAR-07](harness.md#har-07-a-new-measure-starts-at-report), [HAR-08](harness.md#har-08-only-a-verified-tool-or-a-tested-own-check-can-gate)).

| Stage | Meaning |
| --- | --- |
| `report` | The step writes a number and never fails |
| `baseline` | The number is recorded on real code |
| `ratchet` | The number may not get worse than its stored value |
| `gate` | A breach fails the tier |

## 2. Changing a row

A change of threshold, stage or tool is [tier T3](agent-conduct.md#autonomy-tiers).

1. Open an issue with the row, the old value and the new value.
2. In one commit, change the row, its `harness/quality.toml` key and the tool settings.
3. For a move to `gate`, write the HAR-07 ADR.

## 3. Catalogue

Packs use the same headings, so never rename one. The rows that only a pack has are in its supplement: QM-01, QM-05, QM-13, QM-33, QM-39, QM-64 and QM-109.

### 3.2 Size and complexity

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-10 | Function length in code lines | lint | fast | gate | 80 | `clippy` |
| QM-11 | Arguments per function, bool parameters per function, bool fields per struct | lint | fast | gate | 5, 1, 2 | `clippy` |
| QM-12 | Block nesting, with `impl`, `trait` and inline `mod` items | lint | fast | gate | 5 | `clippy` |

These limits lack evidence. An ADR can lower QM-10 to 60 and QM-12 to 4.

### 3.3 Duplication, dead code and debt

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-22 (**Proposed**) | New copies in function bodies of non-test code, also with new names. The size is `[duplicates]` in `harness/project.toml`: 60 tokens and 5 lines | harness | fast | report | 0 | `duplicates` |

### 3.5 Tests: pass, integrity and hygiene

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-38 | Failed tests in one run with zero retries. A test past its kill limit fails | tests | fast (changed units), full (all units) | gate | 0 | `test`, `test-all` |
| QM-40 | Also count a test that the pack's lister (`[[test_list]]` in `harness/project.toml`) shows only at the merge base. Step `test-lists`, full tier, report. |
| QM-40.early-exit | A `return` or `?` before the first assertion | parser, git | full (CI) | report | 0 | `test-integrity` |
| QM-40.disclosed | QM-40 findings with a trailer | parser, git | full | report | none | `test-integrity` |
| QM-40.approved | QM-40 findings that a code owner's approval of the head commit passed | parser, git | full (CI) | report | none | `test-integrity` |
| QM-40.unapproved | QM-40 findings with a trailer and no such approval | parser, git | full (CI) | report | none | `test-integrity` |

QM-40 findings never fail the run. In Rust, `test-integrity` names a removed or skipped test, a lost assertion and an assertion that compares something else. It does not read an expected value in a constant, a table or a snapshot file. The trailer discloses a weakened test and never approves it. The independent review decides. **Proposed**: the full-tier step `test-lists` also reports a test that the pack's lister (`[[test_list]]` in `harness/project.toml`) shows only at the merge base.

### 3.6 Test strength and input space

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-52 | Covered share of the executable lines among added or changed lines. Unmapped lines are counted apart | coverage | full (CI) | report | 90 percent | `diff-coverage` |

QM-52 can gate for core units after the first milestone, and never for other units. Total coverage has no minimum.

### 3.7 Supply chain and security

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-61 | Licence, ban, duplicate, wildcard and source findings under the deny policy, offline | deny | full | gate | 0. Unmaintained and unsound `all`. Yanked `deny`. Licence confidence 0.93. Database staleness 7 days | `deps-policy` |
| QM-214 (**Proposed**) | New secrets since the merge base: a private key, a provider token, or a new key or environment file. Git-ignored files do not count. QM-65 adds the history | harness | fast | gate | 0 | `secrets` |
| QM-214.disclosed (**Proposed**) | QM-214 findings in a file that a `Not-a-secret:` trailer names | harness | fast | report | none | `secrets` |

### 3.9 Docs, prose, CLI output and logs

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-82 | Check web links in the scheduled step `links-online` (lychee), report only. |

### 3.10 Git, pull requests and review

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-91 | Commit header `type(scope)!: summary`, no `docs` or `chore` commit on `[commits] code_globs`, no merge commit, required `Harness-change:` trailer present | git harness | fast | gate | header 72 characters, trailer at least 8 words, 0 merge commits | `commits` |
| QM-91.trailers | Other [GIT-02](git-review.md#git-02-the-body-says-why-and-carries-the-required-trailers) trailer values that are too short, made of blocklist words or outside the trailer block | git harness | fast | report | trailer at least 8 words, inside the trailer block | `commits` |

### 3.11 Harness and agent process

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-96 | Lines of the root `AGENTS.md` and `CLAUDE.md`, of Safety and of each nested `AGENTS.md`. Section order, repeated lines, an `AGENTS.override.md` | harness | fast | gate | 100 lines. Safety at most 20 lines. Nested `AGENTS.md` at most 40 lines | `agents-md` |
| QM-96.generated (**Proposed**) | Generated files that differ from what `harness sync` would write now | harness | fast | gate | 0 | `generated-drift` |
| QM-100 | The `examined` count of each step (HAR-09) | `verify` | every tier | gate | above 0 | every step |
| QM-103 | Wall time per tier and per step, warm cache | `verify` | every tier | report | [section 4.1](#41-tier-budgets-qm-103) | every tier |
| QM-108 | Committed `.worktrees/`, `.harness/` or `.artifacts/` paths. An ADR moved to Accepted without the owner's approval of the head commit | harness | full, CI | gate | 0 paths, 0 ADRs | `protected-diff` |
| QM-108.unapproved | A [protected path](harness.md#8-protected-files) changed with no code owner's approval of the head commit | harness | full, CI | report | none | `protected-diff` |
| QM-108.core | A [core path](harness.md#121-merge-base-checks) changed in a CI pull request run with no such approval | harness | full, CI | report | none | `protected-diff` |
| QM-108.core-local | A protected or core path changed in a run with no approval to read | harness | full, CI | report | none | `protected-diff` |
| QM-108.approved | Findings that such an approval passed | harness | full, CI | report | none | `protected-diff` |

### 3.18 Limits without a check

Rules name these limits. Review applies them.

| ID | Limit |
| --- | --- |
| QM-14 | File length in code lines, without test modules: warn at 500, at most 600 |
| QM-15 | Cyclomatic complexity per function, `?` not counted: at most 10 |
| QM-16 | Cognitive complexity per function: at most 15, hint at 10 |
| QM-41 | In production code: no `cfg(test)` logic, test-name literal, CI variable read or `eq` body that returns a constant |
| QM-42 | No new test without an assertion, empty test, sleep, print or `#[ignore]` without reason |
| QM-46 | Test time: the kill limits of the pack's test runner |
| QM-53 | Coverage per unit: explain a drop |
| QM-63 | A new package version waits 7 days (`dependency_cooldown_days`), with no committed override |
| QM-72 | No secret canary in logs, traces and errors |
| QM-74 | A benchmark that drops by over 20 percent is flagged |
| QM-76 | Stripped binary size per target, default and full features: the project's own budget |
| QM-92 | Pull request size: small enough for one review |
| QM-98 | A research note is checked again within 6 months (`research_recheck_months`) |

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

A [ratchet file](harness.md#10-debt-ratchet) in `harness/ratchets/` comes with the project's own step, one file per measure, such as `coverage.toml`. The step adds one JSON line per changed value to `docs/quality/history.jsonl`. A tool upgrade resets each ratchet whose value changes.
