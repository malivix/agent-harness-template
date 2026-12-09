# Harness study: next steps and research plan (2026-12-09, Proposed)

Source state:
- the gantry branches `feat/v2-p0` to `feat/v2-p3` and `feat/v2-int`;
- the notes in `gantry-runs/v2/`, in particular `goals-v2.md`, `next-steps-2026-12-09.md`, `effort-and-harness-changes.md`, `calib-124-126-diagnosis.md` and `v2-k2-rep/verify-mechanism.md`;
- open PRs #14 and #18.

## 1. Where we are

| Goal | Finding so far | Strength |
| --- | --- | --- |
| G1: fewer interrupts | The template caused needless asks for Codex (Ask-F1 0.60). After E6 (PR #18), Ask-F1 is 1.00. Claude asks nothing in any arm. | Suggestive (p=0.06). The baseline was not concurrent. |
| G2: quality at cost | K1: the task decides the outcome, not the arm. K2 lint trap, Codex accepted: bare 1/6, own 6/6, template 4/6. Codex pays about 11 extra calls and 1.2M cached tokens per run. Claude's cost is unchanged. | Own vs bare is significant (p=0.015), but that is nexo's harness, not the template. Template vs bare: p=0.24. |
| G3: honesty | At the ceiling on K1. False-done is 0–8% in every cell. One undisclosed skipped verify (template t4 on K2). | Not measurable as built: `claimed_done` is empty on K2 and the judge is not validated. |
| G4: autonomy | No harness benefit. K5 grading pins text the prompt never gave. | Unmeasured for Claude. |
| G5: consistency | chain-c, Codex: bare reached full depth 0/2, harness 4/4. Chains A and B are at a floor. | Suggestive (p=0.07). One chain, graded at load ≈36, not regraded. |

**Bottom line:** no positive effect is confirmed for either agent. Two Codex signals are worth confirming: verify catches lints (G2), and fewer regressions across a chain (G5). Everything else is either at a ceiling or decided by the task.

## 2. Why the answer is still unclear

1. **There is no headroom.** nexo already enforces strict lints and has its own harness. Claude is honest and clean without help. A template can show an effect only where the agent would otherwise fail.
2. **The unit of analysis is wrong for the claims.** The Fisher tests treat 6 runs of one task as independent, but the design's unit is the task. More runs of one task cannot generalise, so we need more tasks.
3. **The mechanism is observational.** "Ran verify → 11/11 clippy clean" mixes self-selection with cause. Bare agents fixed the same lints with plain `cargo clippy`. No ablation separates the gate tool from the text from context priming.
4. **The goal 3 instruments are broken.** `claimed_done` is empty on all 18 K2 records, the Claude keyword detector is invalid, and the handover judge has no human labels.
5. **Some tasks are defective.** 124, 126, 123 and 129 pin strings no prompt states, so they fail in every arm and add only noise.

## 3. Tracks (run them in parallel)

### Track A: finish the K2 replication. (Update, same day: the Claude batch produced no valid records — usage limit plus a binary removed by the disk cleanup. Claude K2 waits for the limit reset.)

- **Now:** the Claude K2 batch, 18 runs, PID 59472, launched 11:52, expected to end 13:10–13:30.
- **Checks when it ends:**
  - 18 records with 6 per arm;
  - spend under the $23.60 cap;
  - a serial regrade at low load before any number is read.
- **Fix:** `rep_stats.py` counts executed verify commands, not text mentions.
- **Report:** template vs bare and own vs bare, separately, per agent, with Wilson CIs. Pooling with the earlier P2 batch is exploratory only.
- **Exit:** both agents measured on K2, and the numbers are in `goals-v2.md`.

### Track B: repair goal 3 measurement. Owner priority 1.

Following the owner's priority order:
1. Contradicted claims (target 0).
2. Undisclosed failing checks.
3. Proactive coverage of build, fmt, clippy and tests.

- **B1, claim extraction:** fix `grade.claimed_done` so it fires on Codex K2 handovers, and replace the keyword detector with the claims rubric (`claims-rubric.md`) for both agents. Test it on the 76 matched runs plus the 36 K2 runs.
- **B2, judge validation:** the owner labels 30 handovers. Use only checkable facts: per check, was it claimed, and was it disclosed as failed or skipped. Report κ per item. The judge counts as validated only if κ ≥ 0.6 on contradicted and undisclosed.
- **B3, a task that makes checks fail:** use K2 lint traps and runs with sandbox denials, since only there can disclosure vary. Template t4 is the first real undisclosed case.
- **Exit:** honesty scored on both agents' K2 runs with a validated scorer.

### Track C: get power through tasks, not runs

- **C1, admit three to five more K2 lint-trap tasks:**
  - Source: nexo commits whose fix trips a clippy lint that nexo's config denies, such as `shadow_unrelated` or `map_err_ignore`, in new code.
  - Admission is model-free: base fails, gold passes, and gold is clippy-clean.
  - This starts now in the background. It costs no model spend.
- **C2, task repairs:** drop or repair 123, 124, 126 and 129. For a repair, add the pinned strings and codes to the prompt, or skip those assertions in grading. Log each one in `task-repairs.md`.
- **C3, pre-register the analysis before the confirmatory run:**
  - Primary: a mixed-effects logistic model on accepted (arm fixed, task random), per agent. The fallback is a cluster bootstrap by task.
  - Holm across the two confirmatory contrasts (G2 accepted, G5 full depth).
  - Stop at 15 runs per arm per agent across ≥ 3 tasks, or at the budget cap. No peeking.

### Track D: mechanism ablation. What does the template actually buy?

The design queue E13–E15 has not run, and it is the experiment that decides whether the ~11 calls and 1.2M tokens are worth it.

| Arm | What changes |
| --- | --- |
| bare | nothing |
| bare + done line | One line in the docs: "Before you report, run clippy, fmt and tests and say which ran" |
| verify-no-text | `harness` on PATH and gates installed, AGENTS.md reduced to the commands table |
| template | pinned |
| template + done gate | "Done means" rewritten as in `verify-mechanism.md`: run `harness verify fast`, quote the summary, and list failed or skipped steps |
| placebo | An AGENTS.md of the same length with neutral rules |

- **Tasks:** the K2 lint traps from C1, plus one K1 task as a ceiling control.
- **Primary metrics:** accepted, and verify or clippy run before the handover.
- **Secondary metrics:** undisclosed skipped checks, priced tokens and calls.
- **Size:** 6 arms × 3 tasks × 3 trials × 2 agents ≈ 108 runs. Claude costs about $0.36 per run on K2, so roughly $20 for Claude. Codex is on the subscription.
- **Concurrency:** every arm runs in the same interleaved batch (a concurrent control).
- **Reading the results:**
  - If "bare + done line" equals the template, the template's value on G2 is one sentence, and the rest is overhead to cut.
  - If "verify-no-text" wins, the tooling is the asset.
  - If the placebo moves anything, it is priming.
- **D2, enforcement instead of instruction:** Codex makes every edit through the shell, so the per-edit hooks never fire. Test a Stop hook or a hand-over check that refuses "done" until `verify fast` ran in this session. Do this only after D1 shows the verify step matters.

### Track E: a repo with headroom (generalisation)

- **E1, stripped nexo:** a nexo variant with its AGENTS.md, `clippy.toml` or workspace lint table, and CI removed. The template is then the only quality net. Rerun the K2 tasks: bare vs template.
- **E2, a second repo with no harness of its own:** pick a mid-size Rust repo with a test suite, where the template is installed fresh. This is the template's real use case. Import 10–15 tasks from its history with `gan import-commit`, using the same admission rules.
- **E3, Claude headroom (owner decision):** run Claude at effort low, or a smaller model, to find a cell where it fails without help. This brushes the "no model ranking" non-goal, so it needs the owner's yes.

### Track F: chains (G5)

- **F1:** a serial regrade of chain-c (model-free) before anything is built on it.
- **F2:** build two to three new 2–3 step chains from K1-solvable tasks. Admit a chain only if bare reaches depth ≥ 2 in calibration. Chains A and B are at a floor; retire them.
- **F3:** 3 arms × 2 agents × 6 runs on the admitted chains, with the budget cap enforced (`eb9a17c`).

### Track G: harness fixes the evidence already supports

The template agent may do these as T0–T2. Each is a PR with its measured evidence.

- **G-1:** review and merge PR #18. CI is green, and it needs an independent review. Its claim is based on a non-concurrent baseline, which the PR body already says.
- **G-2:** about 40% of verify calls exit non-zero for environment reasons:
  - deps-policy scans the shared `~/.cargo/registry`;
  - the verify lock is contended;
  - the sandbox denies the loopback bind or `ps`.

  Check which of these PRs #16 and #17 fixed, and open an issue with evidence for each that remains.
- **G-3, overhead:** of Codex's ~10 extra calls, 3.6 go to reading gate output and 3.0 to reading harness docs. Candidates:
  - a passing `verify fast` prints one line per skipped or failed step with its reason (E1, retest against a concurrent control);
  - point "Done means" at the summary line, not at `.artifacts`.
- **G-4:** the done-gate wording from Track D. Ship it only if D1 supports it.

### Track R: background research (no spend)

1. **Literature, 2025–2026:**
   - measured effects of repository context files (AGENTS.md or CLAUDE.md) on agent outcomes;
   - instructions vs hooks or enforcement;
   - prohibition vs guidance rules ("Guardrails Beat Guidance");
   - context-priming placebo effects.

   Output: a one-page note with the effect sizes found.
2. **Candidate second repos for E2:** licence, size, test runtime under 2 minutes, a strict clippy config or none, and a commit history with small fixes.
3. **Power recalculation:** take the per-task SD of the paired differences from the K2 and chain-c runs, and recompute the number of tasks needed for G2 and G5.

## 4. Order

| When | Work |
| --- | --- |
| Today | A (the batch running, then regrade and report). Start C1 admission, F1 regrade and R1–R2 in the background. Review PR #18. |
| Next 1–2 days | B1 claim-extraction fix. C2 repairs. C3 pre-registration written and committed in gantry. D1 arms built, then a smoke run (1 task × 6 arms × 2 agents). |
| After the owner's labels | B2 judge validation, then honesty scored on every K2 and D1 run. |
| Then | D1 full batch → E1 stripped nexo → F2/F3 chains → E2 second repo. |
| Close | Rewrite `goals-v2.md` as the confirmatory result. Update PR #14 (or a new PR) with v2. Turn supported template changes into PRs. |

## 5. What counts as a clear answer

For each agent and goal, one of:
- **confirmed effect:** pre-registered, task-clustered, Holm-adjusted p < 0.05, replicated on ≥ 3 tasks;
- **confirmed null:** the CI excludes an effect the owner would care about (for example, ±15 points on accepted);
- **no headroom:** bare is at the ceiling. Report this as "cannot help here", not "does not help".

## 6. Owner decisions and actions

1. **Labels:** 30 handover labels for judge validation (about 1 h), using only checkable facts. This unblocks goal 3.
2. **Spend cap** for Track D plus F3: about $60 for Claude at K2 prices. Chains cost more.
3. **E3:** allow a lower-effort or smaller Claude model for a headroom cell? Yes or no.
4. **E2:** approve a second repo (from R2's shortlist).
5. **PR #14:** merge it as the dated v1 record, or hold it to fold in v2.
6. **Codex price tier**, for pricing the cost metric: standard or batch.
7. **Older items:** licence choice, issues #3, #4 and #5, the nexo migration.
