# Next steps

Status: active
Owner: agent
Date: 2026-12-24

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
| A local run can reuse a false pass for 24 hours (R-372). | It compares every changed and every ignored file (`reuse-reads-every-file`). A fault outside the checkout still passes. | Add `--rerun` for OQ-008 to OQ-010 and after an update outside the checkout. CI reuses no pass. |
| A branch can loosen a linter setting that the policy does not list, and no row says so. | One tester case (finding 63). A list of all build inputs would report each lockfile change. | Add the lint settings of a project to `[[protected]]` in its `harness/policy.toml`. |
| Agents leave an old value in a user guide example. | `m_perf_bug`: 0 of 6 right, and 5 of 14 with "run the examples" (E91 to E93). | Open. |
| A fix that follows the one review gets no second look (`review-once`). | 28 of 28 answers kept the data whole after a failed write, but none of 14 started the second review that the text asks for when a fix adds behavior (E108, E110). | Count faults in fix commits on real pull requests. |
| R-370 (no Git hooks) narrows R-92, an owner ruling. | No owner decision. | Add it to the owner queue. |

## Steps in order

1. Test the promises. Give an agent only the documentation of one feature and let it write probes. It found what tests and reviews had missed in each of the six features tried so far (findings 59, 62 and 63). Let a second agent repeat each failure. Repair what ordinary work meets, and name the rest in the ruling. The smaller default (OQ-015) is answered: two real changes gave no reason for a further cut (findings 58 and 60).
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

R-382 (owner) asks for the fastest reliable tool in each check. Two agents searched for candidates and a third tried to refute the results (2026-12-23). **Almost every fast tool missed errors that the slow one finds.** So the fast tool gives quick feedback, and the exact tool still decides in the full tier.

For each candidate:

1. Collect planted faults and real code. Run the current tool and the candidate twice.
2. Fast tier: accept a tool that gives the same answer twice and no false alarm on the real code. It may miss a fault that the full tier finds.
3. Full tier: replace the exact tool only if the candidate misses nothing.
4. If no tool fits, write the check in the runner crate.

| Order | Check | Now | Candidate | Reported speed | Plant these misses |
| --- | --- | --- | --- | --- | --- |
| 1 | TypeScript types, fast tier | `tsc` 6 | `tsc` 7.1 with a fixed `--checkers`, without `--incremental` | 50 s to 5.7 s | Generic types that refer to each other; `for-of` over a union; circular project references |
| 2 | TypeScript format | Prettier | oxfmt; `bun fmt` | 73 s to 7 s in CI | Svelte files; a type changed by the format |
| 3 | TypeScript lint | ESLint | oxlint first, ESLint for the other rules | 9.6 s to 0.1 s | Templates of Svelte and Vue; inline settings; rules that need types |
| 4 | Python types, fast tier | mypy | Pyrefly; zuban for projects without mypy plug-ins | 15 to 25 s to under 1 s | Empty list filled later; generic callback |
| 5 | Known vulnerabilities, all languages | cargo-deny, pip-audit, govulncheck, the package manager's audit | osv-scanner 2.8 or later, offline, each lockfile named | not compared here | A lockfile that `.gitignore` matches |
| 6 | Security patterns in all languages | Ruff rules for Python (R-388) | Opengrep with a few own rules, on changed files | 3.0 s to 0.45 s | A file over the time limit |
| 7 | Copied code, all languages | `duplicates` in the runner, a report (R-385) | None. Count useful findings in real use before a gate. | about 50 ms for 1 million lines | A copy with other names; test tables that look alike |

Speeds come from makers and users of the tools, not from us. Bun belongs to Anthropic, which also makes the agent that wrote this page. Do not use `eslint --cache` or `prettier --cache` with typed rules, or `fsModuleCache` of Vitest 5: they can give old results. Wait with ty, tsrs, kache and Biome.

A small check starts Git 26 times, about 0.18 s in all, so faster Git reads can wait. A new tool is a new dependency, so the owner accepts each result (T3). Ruff, cargo-nextest and the runner's own checks stay.

The move from Git to jj has [its own plan](2026-12-23-move-to-jj.md).

Before each trial, write the prediction and sample size ([how to measure](../../research/how-to-measure.md)).

Results: [findings](../../research/findings.md). Raw records: `git show 719c3d4:docs/plans/active/production-readiness.md`.
