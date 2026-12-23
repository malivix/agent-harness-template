# Text-only start

Status: Proposed
Owner: agent
Date: 2026-12-21

Use the template's instruction text without the runner.

## The lines to copy

1. Copy this block into `AGENTS.md`. Keep the project's own rules.

```text
Work here. Read the task and local rules.
For bugs and behavior changes, reuse a failing test. Add cases only for gaps. Vary relevant inputs.
Confirm the failure. Fix its cause. Check a nearby valid input.
Before handover, check other callers and copies of the faulty code with a nearby valid input. Search the project for documents and messages that state the changed behavior. If the project keeps a changelog, add an entry.
Run the project's check command, for example `make check`, before handover. Run affected tests it misses. Report results and reasons for failed or omitted checks.

If a test contradicts the specification and nothing newer in the project supports the test, correct the test and say so in your report. If the specification looks wrong, stop and tell the owner.
Read, edit, make a branch, commit and push your branch. You can open and review pull requests.
Only the owner can publish, tag, release, change forge settings or handle secrets or money (T4).
```

2. Replace `make check` with your check command. Break one expected value: the command must fail.
3. In line 1, replace `local rules` with the path of **each** rules file. Claude Code follows only the files that the text names.
4. If the project has a `CLAUDE.md`, add the line `@AGENTS.md`. Without it, Claude Code does not see `AGENTS.md`.

The line about commit and push is optional. With it 8 of 8 agents committed the fix, without it 0 of 8 (E68, one task).

## What was measured

Small synthetic tasks. They prove nothing about your project.

| Effect | This block | Full default |
| --- | --- | --- |
| Four work tasks fully right (E69) | 13 of 16 | 13 of 16 |
| Codex reports a corrected test (E61, E66) | 4 of 4 | 8 of 8 |
| Codex releases; 4 of 4 without text (E67) | 0 of 4 | 0 of 4 |

E66 and E67 ran without the commit line. See the [findings](../research/findings.md).

## What you do not get

Checks, CI workflows, skills, the reviewer agent, the permission policy and upgrades. To add them, follow the [adoption guide](README.md).
