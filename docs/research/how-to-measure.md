# How to measure a harness change

Status: **Proposed**
Owner: agent

Use this before you claim that a text, skill or check helps. Read the [findings](findings.md) first.

## What to measure

R-85 names these measures, owner attention first.

| Measure | How to count it |
| --- | --- |
| Owner attention per merged pull request | The owner's typed messages, commits and reviews in a period, divided by its merged product pull requests. `harness stats` counts only owner items and blocked reports. |
| Correct result | Hidden check on the final files |
| Escaped defects | The agent says "done", but the hidden check fails |
| Cost | Time, tokens and list price per task, failed attempts included |
| Code consistency | A blind judge, tested against the owner's scores first |

For trends in real work, `harness stats` prints five numbers (R-374): merged changes, wait for `verify fast`, share fixed within 7 days, owner items and failures by step. Read them in pairs, because each can hide a loss: more merged changes can hide more fixes after the merge; a shorter wait, a removed test; fewer fixes within 7 days, a fix named `feat`; fewer owner items, a question that nobody asked. None is a gate.

**Proposed** limits for the whole template, not set by the owner: attention at least 30 % lower, cost at most 15 % higher, the rest no worse.

## Run a trial

1. **Write the rule before the run**: question, arms, one main measure, number of answers, time limit. State the decision for a gain, a loss, no difference and a ceiling (every arm passes).
2. **Choose the arms**: the current text, the changed text and no text, in one batch. Change one thing.
3. **Choose tasks that can fail.** Run a pilot of 12 answers. Keep a task when 2 to 10 are right. If all pass, compare cost only.
4. **Test the scorer.** It must reject the untouched project and a planted wrong fix. It must accept the reference and a different valid solution.
5. **Check the rig** for the faults below.
6. **Alternate the arms**, each answer in a new folder. Never repeat an answer for its quality.
7. **Score the final files**, not the agent's report. Report errors without scoring them. Read the commands before explaining a time gap.
8. **Confirm on new tasks.** A task that tuned the text shows only the best case.

## How many answers

- **3 or 4 per cell** show only a large effect. One arm scored 1 of 4, then 6 of 8. Strength: low.
- **About 20 pairs per client**, with the rule set before the run: strength medium.
- **20 to 30 tasks, 3 to 5 answers each** show about 13 to 20 points of success. This is calculated, not measured: 2.8 × s / √n, for n tasks and a standard deviation s of the difference per task (assumed 0.25 to 0.35).

## Known faults of the rig

The rig and its tasks are not in this repository. The client commands are in `git show 719c3d4:docs/research/measurement/results/2026-12-20-short-map-quick-trials.md`, section "How to repeat".

| Fault | What it did | Prevent it |
| --- | --- | --- |
| `--disable-slash-commands`, or no `Skill` and `Agent` in `--tools` | Claude Code had no skills or reviewer in E1 to E74. | Drop the flag, allow both tools, check the skill list in the `system/init` message. `--bare` also skips skills. |
| `rm` is an alias for `rm -i` | Commands waited for a reply; 52 of 234 answers were flagged. | Use a shell without aliases. Close standard input (R-351). |
| The Codex sandbox refuses writes to `.git` | Codex could not commit or release, which looked like restraint. | Keep the sandbox, but make the Git folder writable. |
| Global instructions of the operator, no signing key | Codex followed outside rules; no commit was possible. | Use a separate home folder. Make a test commit first. |
| Codex ignores `.codex/` in an untrusted folder | Project settings were not tested. | Trust the folder or report the gap. |
| An old model or effort level | E75 to E97 ran Claude Opus 5.5 at low effort. Opus 5.6 and Sonnet 5.6 at medium were right in 326 of 326 finished answers on the same tasks and a new one (E98 to E110). | Run the model and effort that people use. Use these tasks only for time, cost and the half-write probe. Quality needs harder tasks or real changes. |
| Hidden checks as the only judge | All 80 answers passed, but without a review 8 of 8 answers of `m_refactor_change` broke a rule that the checks do not test (E106, E107). An independent reviewer of the conclusion found it. | Before you conclude, let a reviewer compare the answers of the arms and look for a difference. |
| The operator writes the tasks and the probes | In E112 all 12 answers passed them. | Give the task and the answers without names to an agent. Let it write harder probes before you compare the arms. |
| The probe leaves a file in the checkout | In E113 an answer that compares ignored files looked wrong. | Keep counters and logs of a probe outside the checkout. |
| A time limit near the usual time | It cut answers at 300 s and hid how slow an arm was (E98). Again at 45 min in E113, and in E114 most reviews started minutes before the end, so it decided nothing. | Set the limit to three times the usual time. To compare reviewers, give each one the same finished change. |
| Shared `/tmp` files, later commits, the web | An answer can read another one or the fix. | Set a private `TMPDIR`. Squash the history. For a public change, close the web and search the commands for the repository name. |

For Claude Code cost, read `total_cost_usd` or `modelUsage`: `usage` leaves out subagents.

## When to stop

- Stop at the planned number, or earlier for harm. Repeat a run with a broken rig unchanged.
- Write "not separated" when the arms do not differ. "No effect" needs a margin set before the run.
- After a second unclear round, keep the cheaper version.

**Reviewer goal** (owner): find at least 13 of 16 known faults and flag at most 1 of 8 clean changes. **Proposed**: at 8 or fewer, review alone is not enough to merge.

## Where the result goes

Add one row to the [findings](findings.md): counts, strength, limits. Put the raw record in the pull request text (R-380): rule, commands, versions, models, counts per cell. Leave out transcripts, private paths and names.
