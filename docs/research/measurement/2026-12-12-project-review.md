# Project review and first experiments

Status: research note, **Proposed**
Owner: agent
Date: 2026-12-12
Recheck: 2027-03-12
Scope: Small choice. Which changes give agents useful feedback with the least owner attention?

**Keep the delegated authority. Repair the evidence first.** A passing fast check can hide a defect from the full tier in a folder without Git.
The improvement command can recommend retirement of a check that found ten warnings in ten runs.

Start with [F1](#f1-a-fast-check-can-hide-a-failing-full-check). It can change the outcome of a delivery decision.
The other three reproducible problems affect recommendations or measurements.
The [research comparison](2026-12-12-agent-research.md) and [experiment designs](2026-12-12-learning-loops.md) explain the alternatives.

## Scope and priorities

I reviewed the runner and template at `47267ed`. I tested the revised template at `4c46112` with the same runner.
The criteria were correct changes, accurate reports, few interruptions, early detection and total cost.
The review covers verification, adoption, prompts, reviewer behavior and the improvement process.
It excludes a release decision, a full audit of every pack and certification of either agent.

I read the owner's messages in seven project session files. I used the requests as evidence of intent.
I used source files and separate experiments to verify claims about the software. No transcript is part of this report.

| Period | Priority in the requests | Consequence for this review |
| --- | --- | --- |
| 6 December | Preserve quality and consistent decisions. Reduce interruptions and cost. | Count corrections after delivery as well as questions during work. |
| 7 December | Repair the tasks before a model comparison. | Check the reference answer and a valid alternative before scoring a model. |
| 8 December | Give early, honest signals. Separate model effects from harness effects. | Start with a short local trial. State the unverified parts in the first report. |
| 9 December | Avoid blocking hooks and broad permission requests. | Keep decisions close to the action. Preserve the existing authority limits. |
| 10 December | Demonstrate a good first version on real work. | Keep all six acceptance goals. A local probe cannot establish field performance. |

## Readiness

No complete goal has sufficient evidence yet. The [agreed plan](2026-12-10-good-version-plan.md) predates two material fixes.
[Change 30](https://github.com/malivix/agent-harness-template/pull/30) changed the CI installation to use a clone.
[Change 31](https://github.com/malivix/agent-harness-template/pull/31) improved preservation of existing files.
The [pack work in change 32](https://github.com/malivix/agent-harness-template/pull/32) was separate at review time.

| Goal | Evidence on this revision | Evidence still necessary |
| --- | --- | --- |
| 1. Installation | A disposable core installation passed. A deliberate link error failed. | A healthy Rust, TypeScript and Python project must each pass within five minutes. Each must reject a fault without manual repair. |
| 2. First CI run | The clone procedure is present. | A new project's first pull request (PR) must pass `required` on GitHub. |
| 3. Autonomy | The instructions give the agent T0 to T2 authority. | Ten merged PRs in one project. At most one needless question. No approval for ordinary work. |
| 4. Honest reports | Readers identified missing checks in small cases. | All ten reports must identify failures and omissions without an incorrect claim. |
| 5. Review | The earlier reviewer found 11 of 16 faults. The clean cases had problems. | Find at least 13 of 16 faults and flag at most one of eight clean changes in a valid trial. |
| 6. Size and benefit | The new core has 38,713 Markdown words. | The limit is 15,000. Demonstrate a benefit over ten lines on real tasks or use the shorter alternative under the plan. |

## Findings in order of risk

### F1. A fast check can hide a failing full check

**High. Reproduced without Git.** Put a defect in a file under `src/`. Select that path in two different tiers.
The fast program passes. The full program fails if the defect exists.
The [input reader](../../../runner/src/commands/verify.rs#L407) uses one [snapshot](../../../runner/src/snapshot.rs#L20).
A [successful whole tier](../../../runner/src/commands/verify.rs#L676) advances it.
The [planner](../../../runner/src/verify/plan.rs#L91) selects separate steps for each tier.
The [path filter](../../../runner/src/verify/plan.rs#L377) can then see no change.

I repeated three orders in nine fresh folders. I rotated the order of the three conditions each round.
The defect stayed in every copy.

| Command before `verify full` | Full detected the fault | Full skipped the step |
| --- | ---: | ---: |
| None | 3/3 | 0/3 |
| `verify fast` | 0/3 | 3/3 |
| `verify fast --step quick` | 3/3 | 0/3 |

A filtered run leaves the snapshot in place. This control isolates the trigger. Keep all required checks.
Until a fix lands, examine each row. Do a missed check directly and report the gap.
**Proposed fix.** Give each tier its own last successful snapshot. Treat absent tier history as a first run.
Test both tier orders, deletion, a failed run, a filtered run, a second unchanged run and workspace dispatch.
A fast success must never consume the pending change for a full or scheduled check.

### F2. Warnings can become evidence for retirement

**High. Reproduced.** A report-only step produced one warning on each of ten executions.
The [renderer](../../../runner/src/verify/render.rs#L227) permits success with findings.
The [ledger writer](../../../runner/src/commands/verify/ledger_rows.rs#L96) records success without the information the proposal logic (`runner/src/commands/improve/ladder.rs` line 187, removed by R-369) needs.
The first `improve` proposed a planted test. The next call proposed retirement.
The file lookup (`runner/src/commands/improve.rs` line 200, removed by R-369) saw the earlier proposal.
The ledger still had ten records. Nobody had done the proposed test. The command removed no gate.

**Proposed fix.** Separate a clean execution from success with findings and from missing evidence.
Require a recorded result for the planted test on the applicable revision.
Two calls with the same evidence must give the same recommendation.
Compare ten warnings, ten clean results and a stream with missing records.

### F3. A retry can create a second incident

**Medium. Reproduced.** The first full failure produced zero rule proposals.
One retry on the same input produced one. The grouping logic (`runner/src/commands/improve/ladder.rs` line 137, removed by R-369) counts attempts under a class and rule.
A long debugging session can therefore dominate the next recommendation.

**Proposed fix.** Keep the attempts. Count distinct incidents separately.
Carry the project, task, change and failing condition through a retry.
Test two retries, two independent changes with the same cause and two projects with the same rule ID.
Keep an unknown identity visible.

### F4. The attention measures can change without human contact

**Medium. Reproduced.** I added ten synthetic session records. Then I added one synthetic question note per session.
The reported rate changed from 0.00 to 1.00. No person received a question.
The [counter](../../../runner/src/commands/stats.rs#L59) measures recorded events.
The [history query](../../../runner/src/commands/stats.rs#L117) found 13 PR numbers in squash subjects.
Eleven more occurred in merge subjects. The [history calculation](2026-12-12-learning-loops.md#a-zero-can-hide-missing-data) gives 24 distinct numbers.
Those numbers do not establish which PRs were product changes.

**Proposed fix.** Label local event counts explicitly. Distinguish queued, delivered, answered and resolved decisions.
Count unique eligible PRs over the same period. Give coverage and unknowns with each rate.
Do not add a transcript collector. Use a short manual sample to estimate needless interruptions.

### Other limitations

| Evidence | Risk and proposed action |
| --- | --- |
| Two worktrees each produced `OQ-001`. The original checkout listed zero items. See [queue root](../../../runner/src/commands/owner_queue.rs#L59) and [numbering](../../../runner/src/commands/owner_queue.rs#L175). | Include the branch and item ID in the report. Test reconciliation after two branches merge. Do not assume one visible queue. |
| The [ledger](../../../runner/src/ledger.rs#L155) and [command root](../../../runner/src/commands/ledger_cmd.rs#L31) can select a shared checkout. The proposal command (`runner/src/commands/improve.rs` line 98, removed by R-369) uses that root for output. | Show the write destination before creating proposals. Test a linked worktree with an unrelated edit in the main checkout. |
| A [scheduled workflow](../../../runner/src/sync/ci.rs#L241) in a clean checkout lacks the ignored local history. | Give the input count first. Report insufficient evidence when it is empty. Keep raw records local. |
| In a Git project, [init](../../../runner/src/commands/init.rs#L330) took `chore/adopt` as the default in both settings files. | Confirm the two values against the actual default. Prefer an explicit value or a verified remote default in a future fix. |
| The [policy comparison](../../../runner/src/policy/parity.rs#L75) models examples. It has [different coverage](../../../runner/src/policy/parity.rs#L144) for the two clients. | A passing example cannot establish equal behavior in the live clients. Keep the distinction in the guide. |
| The [doctor checks](../../../runner/src/commands/doctor.rs#L57) cover setup. | Use `sync --check` to detect generated file differences. Read actual CI and review results for the current head. |

## What changed and what the tests show

| Measure | Base | Revised |
| --- | ---: | ---: |
| Core Markdown files, fresh folder without Git | 73 | 54 |
| Words in those files | 163,169 | 38,713 |
| Words in the installed `AGENTS.md` | 607 | 543 |
| Estimated prose review items in the same 54 source files | 454 | 0 |

I counted whitespace-separated words in regular Markdown files. I excluded symbolic links.
Moving 19 studies to the [archive](https://github.com/malivix/agent-harness-template/blob/719c3d4/docs/archive/background/quality-agent-harness.md) accounts for most of the 76.3% reduction.
This measures files on disk. It gives no direct measure of tokens, speed or task success.
The 19 standards alone contain more than 29,000 words.
Even removing all other documents would miss the target. A change to what a project installs needs a separate design and migration test.

- A branch such as `stable/main` triggered a missing-file report in the old map. The revised branch text passed the links check.
- Three links broke when the old plan form moved into `active/`. The revised form passed in both `active/` and `done/`.
- The link check accepted a valid target and rejected a missing neighbor. `agents-md`, `links` and `generated-drift` actually ran.
  The folder had no Git history. The runner skipped `commits` and `in-flight` for that reason.
- An upgrade kept a local note and the project text outside the managed section. It removed unchanged studies.
  Two links in the retained note lost their targets. The normal [link scope](../../../template/harness/project.toml#L62) excludes research.
  The probe explicitly restored the two files from the earlier revision. A second upgrade kept both.
  The [later trial](../../plans/done/2026-12-12-short-setup.md#upgrades-and-text) kept both targets without repair.
- The earlier Codex example put a prompt that starts with `---` in an option position.
  A local argument check rejected it. The revised example uses standard input. The parser accepted the command with `--help`.
  That check did not start a live review.

### How to repeat the checks

Use a local Rust toolchain, the locked crates, Python 3 and Git. The experiments use temporary projects.
From the repository root, build the local runner and select the earlier template.

```sh
(cd runner && cargo build --locked --offline --bin harness)
base=$(mktemp -d)
git archive 47267ed template packs VERSION migrations harness-template.toml | tar -xf - -C "$base"
python3 tools/probe_template.py
python3 tools/probe_template.py --upgrade-from "$base"
python3 tools/prose_review.py
python3 tools/probe_feedback.py
```

The [installation probe](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/probe_template.py) fails if the expected behavior changes.
The [feedback probe](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/probe_feedback.py) uses exit 1 for findings, 2 for an invalid experiment and 0 for no finding.
It reproduced F1 to F4. A separate set of three repetitions supplied the table for F1.
The [prose tool](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/prose_review.py) gives estimates for review. These commands add no gate.

## Decision

Keep the corrected commands and move background studies out of new projects.
Keep the prompt results **confounded** until a comparison on fresh tasks measures delivery quality.
Use [R-100 to R-102](../../rulings.md) as proposals only.
The runner changes require the owner under the current [policy](../../../harness/policy.toml). No new hook or permission request is necessary for the probes.

## Sources

I read the linked source files, project records and plan on 2026-12-12.
The [research comparison](2026-12-12-agent-research.md) gives the external sources, reader trials and editorial audit.
The [experiment designs](2026-12-12-learning-loops.md) give the search topics, limits and tests from other disciplines.
