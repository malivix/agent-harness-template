# Notify-only hooks: research and design (2026-12-09, Proposed)

The owner rejects hooks that block or ask. A hook may only check something and report it, like an event. This note says whether that can work, what to build, and how to find out cheaply that it does not.

## Answer

**Do not build it.** The design below would report one event: a new lint or type error in code the agent just changed. Step 1 checked past runs and its stop rule fired: with the template, agents almost never hand over code with such an error. The default stays no hooks.

Two research agents collected the sources. Most papers were read in part, and nobody has rerun the numbers.

## What the research says

| Question | Finding |
| --- | --- |
| Do agents use findings? | Yes, when they name a file, a line and a rule. Rule findings raised fixes from 46% to 90% for Sonnet 5.5 and 45% to 93% for Fable 5.1, in a [vendor's own study](https://arxiv.org/abs/2611.29162) where the agent asked for them after the pull request. |
| Do reminders help? | Hardly. Generic nudges moved Sonnet 4.5 from 65.2% to [64.8%](https://arxiv.org/html/2603.25764v3). |
| Can agents misuse them? | Yes, in two ways. Four frontier agents cleared the warning but kept the bug in [10–31% of traps](https://arxiv.org/abs/2612.02421). Three smaller models obeyed alerts that contradicted the spec in [79 of 83 cases](https://arxiv.org/abs/2611.26312). |
| Does notifying beat blocking? | Unknown. No controlled study was found, so this is the owner's choice. |
| Why do hooks seem ignored? | Often the message never arrives. Both tools have open reports of lost hook output. No measured rate of models ignoring a delivered message was found for frontier models. |

Our own data shows the opening. On K2 with Codex, runs that ran `verify` ended free of clippy errors 11 of 11 times; runs that did not, 1 of 7. A notice could reach the second group. Those runs chose for themselves whether to verify, so this is a hint, not proof.

## Design

| Part | Choice | Why |
| --- | --- | --- |
| Trigger | Background hook after edit and shell tools; exits at once when the diff has not changed | Never holds the agent up. Edits through the shell count too. |
| Check | The pack's fast lint or type step, on changed files | Precise, and the agent may not have run it. |
| Filter | Only findings new since the merge base, each sent once. Check the diff again before sending and drop stale ones | Stale and repeated messages are what models learn to ignore. |
| Message | At most five findings, as facts: file, line, rule, text. Plus "ignore if it does not apply" | Commands can look like prompt injection, and a wrong finding must be easy to reject. |
| Delivery | Exit 0 with JSON `hookSpecificOutput.additionalContext`, the form Claude Code and Codex share | Other forms steer, stall or replace the tool's output. |
| Silence | Nothing on success. One line when the check could not run | Silence must not mean two things. |
| Record | Every finding goes to a log, sent or not | Shows whether the agent got it and what it did. |
| Safety net | `harness verify fast` at handover, and CI | Delivery is best effort in both tools. |

Never used: a denial, a question, exit code 2, a Stop hook, waking an idle agent, model-judged hooks, or style notices. A Codex hook command must run inside the agent's own sandbox before this ships.

## Steps, each able to stop the work

1. **Replay, no model cost.** Run the check on recorded runs. Stop if fewer than 1 in 5 runs hold a real finding the agent never saw, or if more than 1 in 10 findings are wrong.
2. **Delivery test, about $2.** Plant one finding and check that its text reaches the model in each tool. Codex now, Claude after its limit resets on December 13. A tool that loses it is dropped.
3. **Experiment, about $26.** Codex, no hooks against notify-only: three lint-trap tasks, three runs each, 18 runs. Then four runs with a deliberately wrong finding.

**Measures:** unseen findings left at handover (main), accepted work, time and tokens, and each notice counted as fixed, rejected with a reason, ignored, or silenced without a fix.

**Keep it only if** fewer findings remain, accepted work does not drop, and no warning was silenced without a fix. Nine runs per arm show only a large effect. An unclear result means no hooks.

## Result of step 1 (2026-12-10): stop

Each recorded run's final code was rebuilt and linted again. The counts are the runs that ended with a lint or build error.

| Agent | No harness | Template |
| --- | --- | --- |
| Codex | 10 of 59 | 1 of 44 |
| Claude | 2 of 42 | 0 of 23 |

With the template that is 1 run in 67, against a stop rule of 1 in 5. So at most that one run could have handed over better code because of a notice. Steps 2 and 3 will not run, which saves about $28.

Limits: the runs cover few tasks, and all 10 Codex errors without a harness are on one task, so the table does not show that the template helps. Seven of the Claude template runs ended in an agent error. The Claude template runs still had the old lint hook; Codex loaded no hooks. Only the final code was checked, so a notice might still have saved time earlier in a run.

The one miss was a run that never ran `harness verify fast`. Saying "run it before you hand over" in `AGENTS.md` aims at the same gap with one line and no hook.
