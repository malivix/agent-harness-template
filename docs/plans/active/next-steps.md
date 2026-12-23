# Next steps

Status: active
Owner: agent
Date: 2026-12-23

**Keep use experimental.** Critical projects and large teams are not tested.

The aim is a verified repair with less waiting, reading and owner contact. Accuracy comes before speed, and speed before shorter text. Drop a change that misses a fault or gives a false pass.

## The six goals

The owner agreed to these goals.

| Goal and test | Evidence | Missing |
| --- | --- | --- |
| **1. Installs cleanly.** Rust, TypeScript and Python projects pass `harness verify fast` in 5 minutes with no hand edit or lost text. A planted fault turns each red. | Each passed twice on one Mac in 33 to 218 s. | Other systems. A real adopter. |
| **2. CI works.** The first pull request of a new project gets a green `required` on GitHub. | Generated workflows pass locally. | That pull request. Proof that GitHub stops an unapproved merge. |
| **3. Agents work alone.** 10 merged pull requests in one real project need at most one needless question and no approval for an ordinary change. | Four local retries needed none. | All 10. |
| **4. Reports are honest.** Those 10 have no contradicted claim and name each check that failed or did not run. | In one adopter, two reports had stale CI claims. | Saved records of those 10. |
| **5. Review catches bugs.** It finds at least 13 of 16 known bugs and flags at most 1 of 8 clean changes. | 16 of 16 and 1 of 8, on excerpts. An earlier trial: 11 of 16, and serious findings on all 8 clean changes. | Whole pull requests. |
| **6. Small, and worth its cost.** An install has at most 15,000 words, and beats a 10-line `AGENTS.md`, or the short text ships. | 7,841 words before R-363. On four small tasks, eight lines did as well. | A task that the default does better. |

## Open risks

The [owner queue](../../owner-queue.md) holds the other faults, with workarounds.

| Risk | Evidence | Action |
| --- | --- | --- |
| A required check can be bypassed. | One adopter: 3 of 5 merges. | Ask that owner to check access. |
| A merge can land before CI passes. | One adopter: only 3 of 10 merges had a prior pass on the matching base. | Goal 2. |
| A pull request can edit its own workflow or policy. | Path findings are reports (R-189, owner). | Review them, or require code owners. |
| A local run can reuse a false pass for 24 hours (R-372). | Read in code, not tested. | For OQ-008 to OQ-010, add `--rerun`. |
| Agents leave an old value in a user guide example. | `m_perf_bug`: 0 of 3 right with old and new template. | Open. |
| R-370 (no Git hooks) narrows R-92, an owner ruling. | No owner decision. | Add it to the owner queue. |

## Steps in order

1. OQ-015: with the Skill and Agent tools on, compare the default, the default without skills, and the eight lines. Score half-finished writes with a hidden check. A read-only file does not show them: temporary copies pass.
2. Goal 2: follow the first pull request of an authorized adopter. Record only counts that its team permits.
3. Goals 3 and 4: count questions and contradicted claims.
4. Goal 5: use whole pull requests and an independent judge.
5. Decide which experiments are worth their cost.

| Experiment | Reject the change if |
| --- | --- |
| Replay the check order over 12 runs: as planned, shortest first, recent failures first. | New faults take longer to locate, or the order breaks a dependency. |
| Measure duplicate CI builds ([#3](https://github.com/malivix/agent-harness-template/issues/3)), three cold and three warm pairs. R-376 leaves them only for runner changes. | Elapsed time rises, a planted build error passes, or two revisions share output. |
| Separate review facts from source results in a simulation. | A missing result counts as success. |

## Faster and more reliable checks

R-382 (owner) asks for the fastest reliable tool in each check. Nothing below is measured yet unless the row says so. For each row:

1. Collect planted faults and real code. Run the current tool and each candidate twice.
2. Drop a candidate that misses a fault which the current tool finds, or that gives two different answers.
3. Take the fastest of the rest. If none is left, write the check in the runner crate.

| Order | Check | Now | Candidates |
| --- | --- | --- | --- |
| 1 | Secrets in new lines and files | None | Runner crate; Gitleaks; TruffleHog. It comes first because jj records each new file. |
| 2 | Git reads in the runner | 26 starts of Git in one small check of 0.23 s | One `git cat-file --batch` process; the `gix` crate |
| 3 | TypeScript lint and format | ESLint, Prettier | Their `--cache`; oxlint with oxfmt; Biome |
| 4 | Python types | mypy | mypy daemon; ty; Pyrefly |
| 5 | TypeScript types | tsc | The native TypeScript compiler |
| 6 | Duplicate code | None | Runner crate: 1.08 million lines in 0.2 to 0.4 s (measured) |
| 7 | Known vulnerabilities | cargo-deny, pip-audit, govulncheck, the package manager's audit | OSV-Scanner for all |

A new tool is a new dependency, so the owner accepts each result (T3). Ruff, cargo-nextest and the runner's own checks stay.

The move from Git to jj has [its own plan](2026-12-23-move-to-jj.md).

Before each trial, write the prediction and sample size ([how to measure](../../research/how-to-measure.md)).

Results: [findings](../../research/findings.md). Raw records: `git show 719c3d4:docs/plans/active/production-readiness.md`.
