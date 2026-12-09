# Notify-only hooks: research and result (2026-12-09 and 2026-12-10, Proposed)

Ruling R-92 removed the harness's agent hooks, because the owner rejects hooks that block or ask. A hook may still report something without stopping the agent. This note asks whether the harness should ship one.

## Answer

**No.** The best candidate reports one event: a new lint or type error in code the agent just changed. With the template, agents almost never hand over code with such an error, so there is little to report.

## What our runs show

The final code of each recorded single-task run, bare or with the template, was rebuilt and linted again. The table counts runs that ended with a lint or build error.

| Agent | No harness | Template |
| --- | --- | --- |
| Codex | 10 of 59 | 1 of 44 |
| Claude | 2 of 42 | 0 of 16 |

With the template that is 1 run in 60. The rule set before the count was to stop below 1 in 5 of the runs, and harness runs are the ones that matter, since a hook ships with the harness. So no hook was built and no model money was spent.

Limits:

- The runs cover few tasks. All 10 Codex errors without a harness are on one task, so the table does not show that the template helps.
- Seven more Claude template runs hit the spend limit and did no work, so they are not counted.
- The Claude template runs still had the old lint hook. Codex loaded no project hooks.
- Only the final code was checked. A notice might still save time earlier in a run.

The one miss was a run that never ran `harness verify fast`. An instruction to run it before the hand-over aims at the same gap with no hook.

## What the research says

Two research agents collected the sources. Most papers were read in part, and nobody reran the numbers.

| Question | Finding |
| --- | --- |
| Do agents use findings? | When told to fix findings that name a file, a line and a rule, yes: fixes rose from 46% to 90% for Sonnet 5.5 and 45% to 93% for Fable 5.1 in a [vendor's own study](https://arxiv.org/abs/2611.29162). It did not test notices nobody asked for. |
| Do reminders help? | Little. A generic reminder helped [one of three](https://arxiv.org/abs/2612.02421) local models and hurt one. |
| Can agents misuse them? | Yes. Four frontier agents cleared the warning but kept the bug in [10–31% of traps](https://arxiv.org/abs/2612.02421). Three open-weight models obeyed alerts that contradicted the spec in [79 of 83 cases](https://arxiv.org/abs/2611.26312), although told to put the task first. |
| Does notifying beat blocking? | Unknown. No controlled study was found, so this is the owner's choice. |

## If this is reopened

Reopen it when the check would find an error in at least 1 in 5 template runs, on several tasks. Then:

- Deliver in the background and never steer: exit 0 with `hookSpecificOutput.additionalContext`, the form both the [Claude Code](https://code.claude.com/docs/en/hooks) and [Codex](https://learn.chatgpt.com/docs/hooks) docs describe.
- Send each new finding once, and nothing on success. Drop wrong findings before they are sent: telling the model it may ignore them did not work in the study above.
- Expect to lose a finding on the last edit, because background output arrives at the next turn or request. `harness verify fast` at hand-over stays the safety net.
- Do a security review first.
- Compare template with hook against template without, with the task as the unit. Count findings left at hand-over, seen or not, and set number limits before the run.
