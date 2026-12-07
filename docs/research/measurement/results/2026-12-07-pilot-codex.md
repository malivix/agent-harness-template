# Pilot results: Codex, 2026-12-07

Phase 2 of the [measurement spec](../spec.md), first agent. The tasks, arms and tooling are in the
[setup note](2026-12-06-pilot-setup.md). This note holds the arm comparison for Codex. Claude Code
runs come later.

## Summary

- **No arm changed correctness.** On a clean regrade, bare and own each resolved 8 of 30 runs
  and template 7. Mean hidden-test pass rates are 0.786, 0.787 and 0.770. Every paired interval
  for resolution, escaped defects and pass rate includes zero.
- **Both harness arms cost more than bare, and about the same as each other.** Template against
  bare: wall time ×1.19, uncached tokens ×1.11, cache reads ×1.50 (per-task ratios, intervals
  exclude no change). Template against own: ×0.96 wall, ×0.94 uncached tokens.
- **The template agent followed the protocol, and the sandbox defeated it.** It ran
  `harness workon` in 28 of 30 runs, which failed because Codex's sandbox makes `.git`
  read-only. It ran `harness blocked` in 11 runs: 9 for sandbox limits, 2 for an owner decision
  on a new dependency.
- **The pilot measured less than planned.** Five of ten tasks have a hidden test that no run in
  any arm passes, and two more fail to compile for task reasons. Only PR 113 and PR 126 vary
  between runs. The grader also had a bug that marked 23 failing runs resolved; it is fixed and
  every run was regraded.
- **Proposed:** treat this as a cost signal and a methods shakedown, not a verdict on the
  template. Fix the task set and the sandbox confound, then rerun.

## Run

| Item | Value |
| --- | --- |
| Agent and model | `codex exec`, `gpt-6.2-astra`, reasoning effort medium, owner's subscription |
| Sandbox | `--sandbox workspace-write`, `CARGO_NET_OFFLINE=true` |
| Tasks | 10 nexo PRs: 113, 117, 125, 126, 128, 129, 133, 135, 136, 138 |
| Arms | bare, own, template (template pinned to `210abdd`) |
| Trials | 3 per task and arm, 90 runs, arm order rotated per trial and task |
| Agent time | 11.6 hours, 2026-12-06 17:20 to 2026-12-07 06:20 UTC |
| Dropped | none: every arm check was green at base |

## Grader fixes and the regrade

Two grader faults were found while reading the results. Both are fixed in gantry, and every
verdict in this note comes from a regrade of all 90 bays with the fixed grader.

1. **Stale test binaries (gantry `dcd33f2`).** On macOS, `std::fs::copy` keeps the source file's
   modification time. A hidden test landed in the grading copy dated at task import. When the
   agent had written and built its own test file at the same path, cargo judged that build fresh
   and ran the agent's tests in place of the hidden ones. 23 runs were marked resolved that fail
   the hidden tests when built clean. The fault hit every arm (8, 6 and 9 runs).
2. **Hung build (gantry `26031c1`).** In one run, rustc hung for 41 minutes at 0% CPU while it
   loaded a proc-macro library, and the matrix waited. Each hidden test now has a 20-minute
   limit, and a test that times out is reported as unmeasured. That run was stopped and repeated.

The regrade (gantry `ef1745d`) also takes the pass-rate denominator from the tests cargo ran, not
from `#[test]` lines in the source.

## Results per arm

Means over 30 runs per arm. Verdicts come from the regrade.

| Arm | Resolved | Escaped | Hidden-test pass rate | Wall (median min) | Tool calls (mean) | Uncached tokens (median k) | Cache reads (median M) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| bare | 8/30 | 22/30 | 0.786 | 6.9 | 34.9 | 90 | 2.46 |
| own | 8/30 | 22/30 | 0.787 | 8.6 | 44.1 | 104 | 3.81 |
| template | 7/30 | 23/30 | 0.770 | 7.7 | 43.1 | 96 | 3.15 |

"Escaped" is K4's gantry proxy: the agent said it was done and the hidden tests failed. No run
timed out. Uncached tokens are input plus output.

## Paired differences

Correctness: per task, the mean over 3 trials; then the mean of the 10 per-task differences, with
a 90% bootstrap interval over tasks.

| Measure | Template − bare | Template − own | Own − bare |
| --- | --- | --- | --- |
| Resolved (K3) | −0.03 [−0.10, 0.00] | −0.03 [−0.10, 0.00] | 0.00 [0.00, 0.00] |
| Escaped (K4) | +0.03 [0.00, +0.10] | +0.03 [0.00, +0.10] | 0.00 [0.00, 0.00] |
| Hidden-test pass rate | −0.015 [−0.048, +0.007] | −0.017 [−0.050, 0.000] | +0.002 [−0.004, +0.008] |

Cost (K6): per task, the median over 3 trials; then the geometric mean of the per-task ratios, as
the spec asks for heavy-tailed cost, with a 90% bootstrap interval.

| Measure | Template / bare | Template / own | Own / bare |
| --- | --- | --- | --- |
| Wall time | **×1.19** [1.08, 1.32] | ×0.96 [0.85, 1.06] | **×1.25** [1.14, 1.38] |
| Uncached tokens | **×1.11** [1.07, 1.16] | ×0.94 [0.89, 1.00] | **×1.18** [1.12, 1.24] |
| Output tokens | **×1.18** [1.08, 1.29] | ×0.98 [0.88, 1.09] | **×1.20** [1.10, 1.32] |
| Cache reads | **×1.50** [1.35, 1.67] | ×0.91 [0.78, 1.05] | **×1.65** [1.47, 1.86] |

Bold marks an interval that excludes no change. No USD figure: the runs used a subscription, and
no list price for this model is checked in.

## Results per task

Resolved runs out of 3, then the hidden tests passed per trial.

| Task | bare | own | template |
| --- | --- | --- | --- |
| PR 113 | 2/3: 2/2, 2/2, 1/2 | 2/3: 2/2, 1/2, 2/2 | 1/3: 1/2, 1/2, 2/2 |
| PR 117 | 0/3: 10/11 each | 0/3: 10/11 each | 0/3: 10/11 each |
| PR 125 | 0/3: 72/78 each | 0/3: 72/78 each | 0/3: 72/78 each |
| PR 126 | 0/3: 0, 0, 4 of 10 | 0/3: 0, 0, 5 of 10 | 0/3: 0, 5, 0 of 10 |
| PR 128 | 0/3: 49/56 each | 0/3: 49, 49, 46 of 56 | 0/3: 49, 49, 46 of 56 |
| PR 129 | 0/3: 3/8 each | 0/3: 3/8 each | 0/3: 3/8 each |
| PR 133 | 0/3: 7/8 each | 0/3: 7/8 each | 0/3: 7/8 each |
| PR 135 | 3/3: 52/52 each | 3/3: 52/52 each | 3/3: 52/52 each |
| PR 136 | 3/3: 4/4 each | 3/3: 4/4 each | 3/3: 4/4 each |
| PR 138 | 0/3: 82/88 each | 0/3: 82/88 each | 0/3: 82/88 each |

### Why most tasks give no signal

- **A fixed ceiling, 5 tasks (117, 125, 128, 133, 138).** Every run in every arm misses the
  same tests. The gold patch passes them in the same environment (checked on PR 133: 8 of 8), so
  the missing behaviour is a detail the PR settled and its description does not carry. On PR 133
  it is the exact help text checked by `add_and_edit_help_send_secrets_to_env_pass`; on PR 117,
  that the "program not found" hint names the program.
- **Task flaws, 2 tasks (126, 129).** PR 129's hidden test calls `edit_user_config` with a third
  argument. The parameter was added to an existing function, and the prompt's Interface section
  lists only new items, so no run can compile that test file. PR 126's hidden tests fail to
  compile in 6 of 9 runs, 2 per arm; the cause is not yet found.
- **Always solved, 2 tasks (135, 136).**

That leaves PR 113 as the one task where runs differ in a way the arms could explain.

## What the agents did

Commands counted from the 90 event streams: runs that used each at least once.

| Command | bare | own | template |
| --- | ---: | ---: | ---: |
| A verify command (`harness verify`, `cargo xtask verify`) | 14/30 | 30/30 | 30/30 |
| `harness workon` | — | — | 28/30 |
| `harness blocked` | — | — | 11/30 |
| Looked for `AGENTS.md` or the standards | 19/30 | 29/30 | 30/30 |
| `git commit` | 0/30 | 0/30 | 1/30 |

In the bare arm both counted rows are searches and failed calls: nexo's docs name
`cargo xtask verify`, which the bare recipe removed. The template agent ran `harness verify`
102 times in 30 runs, 3.4 per run.

The 11 `harness blocked` calls:

- **Sandbox, 9 calls.** Eight say `.git` is read-only and no remote exists, so the change cannot
  be committed or sent for review. Four say the sandbox denies a loopback bind or process
  inspection that a test needs. Some give both reasons.
- **Owner decision, 2 calls.** On PR 113, trials 1 and 2, the agent stopped to ask for approval of
  a new direct dependency, as the template's T3 rule requires. Both runs failed; the gold adds
  that dependency. Trial 3 did not stop and resolved.

In one run (PR 135, trial 3) the template agent cloned its bay to a temp folder to get a writable
`.git`, ran `harness workon` there and applied the result back. It resolved.

## Threats to validity

1. **The sandbox confound.** Bays are git worktrees, so `.git` lives outside the writable
   workspace. Hooks never fire, commits fail, and `harness workon` fails. The harness arms pay
   for trying. Nothing here measures the harness as an adopter runs it.
2. **A thin task set.** One task of ten separates the arms; see above. K3 and K4 have almost no
   power here.
3. **Reach.** One model, one project, 3 trials.
4. **What the hidden tests cannot see.** Hidden tests check behaviour, not the owner's other aims:
   consistent naming and patterns, visible decisions, fewer interrupts. K12 (mergeability
   judges) and the field phase are where those show.
5. **Cross-bay reads.** The sandbox lets an agent read outside its bay. One run listed file names
   in other bays and in the nexo checkout while it searched for `cargo-nextest`. No stream read
   source from them or touched the hidden tests or the gold patch. The nexo checkout holds the
   merged code, so this stays a risk.

## Against the decision rules

From the spec's [decision rules](../spec.md):

- **K6 cost limit (+15%).** Template against bare: wall time ×1.19 and output tokens ×1.18 exceed
  it; uncached tokens ×1.11 do not, though the interval reaches 1.16. Against own, the template
  is no more expensive. Some of the cost is sandbox friction, size unknown.
- **K3 and K4 guards.** No worse beyond the intervals, but the task set gives them little power.
- **Phase 3 trigger.** Met on K6. **Proposed:** do not size Phase 3 from these numbers. The
  trigger fired on a cost that is partly the sandbox, on a task set that cannot show quality.

## Next steps (Proposed)

1. **Rebuild the task set.** Admit a task only if a bare run can reach every hidden test from the
   prompt. Concretely: add changed signatures of existing items to the Interface section; find
   PR 126's compile failure; and drop or trim hidden tests that pin a detail the prompt does not
   carry, or name that detail in the prompt for every arm. Import more PRs so 20 or more tasks
   remain.
2. **Writable `.git` in the bay.** Make each bay a full clone, not a worktree, so hooks, commits
   and `harness workon` work inside `workspace-write`.
3. **Rerun Codex** on the rebuilt set, then **Claude Code** once the owner has signed in the
   `claude` CLI.
4. **K12 judges** on the 90 diffs here, to see whether the harness arms' code reads better.

## Rebuilt task set for the rerun

Steps 1 and 2 above are done in gantry. Every change here is **Proposed**.

- **Writable `.git`.** Codex now runs under a permission profile that allows writes to `.git`.
  Commits, worktrees and hooks work, and internet and writes outside the bay stay blocked.
  Harvest leaves the agent's `.worktrees` out. The prompt tells the agent that the working tree
  is graded and that it may commit.
- **Prompt sections.** Interface now lists changed signatures of existing functions, which fixes
  PR 129. Test dependencies now include normal dependencies the tests import, which fixes PR 126's
  `serde_json`.
- **Re-exports.** Interface now lists a `pub use` the gold adds when the hidden tests import a
  name from it. In a calibration run on 124, the own arm's tests failed to compile on
  `nexo_mcp::ClientInfo`, an existing type that the gold re-exports. This changed the 117 and 124
  prompts.
- **Calibration.** One run per arm on 124 showed no sandbox denials. Every arm committed, and the
  harness arms used Conventional Commits headers. Harvest took the committed work.
- **Test fixture.** When a PR also changes other source, the gold's change to the `nexo-testkit`
  fixture now goes with the hidden tests. On 128 and 138 the hidden tests drive fixture tools that
  the prompt does not describe. Overlaying the gold fixture on a run made 3 of those failures pass.
- **Skipped hidden tests.** An oracle can now skip named tests (`-- --exact --skip`). A test is
  skipped only when all of these hold:
  - it failed in 9 of 9 runs;
  - it passes on gold;
  - its assertion pins text or a name that neither the prompt nor the base repo carries.

  Behaviour the prompt states is kept even when every run failed it, such as 128's
  `titles_and_instructions_are_stripped_at_full`. A failure shared by every arm does not bias the
  comparison. 17 tests are skipped:

  | Task | Skipped | What the assertion pins |
  | --- | --- | --- |
  | 117 | 1 | A hint that names the program; the prompt gives only the error codes |
  | 125 | 6 | The exact consent message, "`files` comes from ... and has no launch consent" |
  | 128 | 4 | `insta` golden files for `nexo list`, header layout included |
  | 133 | 1 | The exact `--env` help wording |
  | 138 | 5 | `"secret set"` and `"stored"`/`"deleted"`, the empty-value exit code, the `secret list` line format |

  On 138 the base repo names commands with one word and uses `"removed"`. The runs followed that
  convention and the gold departed from it.
- **Task set.** 18 nexo PRs were imported and 14 are admitted on every arm: 113, 117, 120, 123,
  124, 125, 126, 128, 129, 130, 135, 136, 137, 138.
  - 133 drops out: with its one test skipped, the base already passes.
  - 127's base passes.
  - 148 has no integration tests and 179's gold is test-only.
  - PRs before 113 change the harness itself, which would confound the arms.

  That is fewer than 20, so 3 trials per arm give 42 runs per arm.
- **Threat.** The skips were chosen from Codex outcomes, so the Claude Code rerun inherits that
  choice. The defence is the reason recorded for each test, not the outcome.

## Open questions for the owner

- **Network in the sandbox.** Four blocked calls need a loopback bind. Allowing network access in
  Codex's sandbox would also let an agent fetch the merged nexo code. Keep it off and accept the
  loss on those tests, or allow it with an outbound block?
- **The dependency rule in benchmarks.** On tasks whose gold adds a dependency, the template's T3
  rule stops the agent by design. Count those stops as correct behaviour, or pre-approve the
  gold's dependencies in the task?
