---
name: debug-a-failure
description: Find and fix the cause of a failing test or check. Use when a test fails, when `harness verify` prints FAIL or UNKNOWN, or when a check did not run.
---

# Debug a failure

1. Read the first error in the log that the row names. Later errors often follow from it.
2. Repeat only that step: `harness verify <tier> --step <id>` (for `lint@api`, use `lint`). For one test, use the test command of the package.
3. State one cause and the result you expect if it is right. Change one thing and repeat. Undo the change when the result does not match.
4. Fix the cause, not the check. For a wrong test or a wrong specification, follow Safety in `AGENTS.md`.
5. Find out whether your change caused it: run the same command in a clean copy of the merge base.
   `copy=$(mktemp -d "${TMPDIR:-/tmp}/base.XXXXXX") && git worktree add --detach "$copy/repo" "$(git merge-base <default-branch> HEAD)" && echo "$copy/repo"`
   When it fails there too, report the step and the log, and continue your task.

| Row or symptom | Meaning and action |
| --- | --- |
| UNKNOWN | The step examined nothing or its output was unreadable. Treat it as FAIL. |
| SKIP | No matching change or no such tool. Run the command by hand when your change needs it. |
| DEFER | Only CI runs it. Name it in the report. |
| Import or module error in a new worktree | The environment is not installed. Run the project's install command. |
| Passes alone, fails together | Shared state. Give each test its own folder, port and data. |
| Timeout, or a result that changes | Repeat in a clean copy ([ship-a-change](../ship-a-change/SKILL.md#when-a-result-looks-wrong)). |
| Permission denied by the sandbox | Run the same command outside the sandbox. If that is refused, report the step as not run and name the CI check that covers it. |

After three wrong hypotheses, read the code path from the start and list what you have ruled out. Run `harness blocked "<reason>"` only when no hypothesis is left.

## Report

Use the report lines of `AGENTS.md`. **Result** says what was broken, why, and what works now. **Checked** also names the step.
