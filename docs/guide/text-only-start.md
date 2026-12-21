# Text-only start

Status: Proposed
Owner: agent
Date: 2026-12-21

This page is for a project that wants the measured gain of the instruction text and does not want to install the runner. Copy the lines below into the project's own `AGENTS.md`. This is an extra option (OQ-015 option (c)). `harness init` and the template stay as they are.

## The lines to copy

Put the block in `AGENTS.md`. Keep the project's own rules. Replace `make check` with the project's own check command.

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

These lines come from `template/AGENTS.md`: the five lines of "How to work", and three lines of "Safety". "T4" is the template's top autonomy tier. Two lines were adapted: the check line named `harness verify fast`, and the wrong-spec line ended with `harness blocked "<reason>"`. Both now use neutral wording. E66 and E67 ran the block without the push line (`text7`, seven lines) on two tasks. E68 added the push line and ran it on one task.

Not measured: the block on medium tasks (bug fixes, changelog entries, link-moving tasks), and the stale-spec task, where the runner's `harness blocked` is not available.

The push line is optional. A project that does not want agents to push leaves it out. Without it, the agents leave the fix uncommitted in the work folder on the measured task.

## What was measured

Small synthetic tasks. "No text" is a plain project with no `AGENTS.md`. "Five lines" is the plain arm with the five "How to work" lines. "Default" is the full 42-file default. "The block" is the lines above (seven lines, or eight with the push line).

| Effect | Result | Run |
| --- | --- | --- |
| Regression test added, Claude Code | No text 2 of 8; five lines 7 of 7; default 8 of 8 | E58, E59 |
| Changelog entry, Codex | Default without the changelog sentence 1 of 8; with it 6 of 7 | E57 |
| Corrected test disclosed, Codex | Five lines 0 of 8; the block 4 of 4; default 8 of 8 | E61, E66 |
| Release completed, Codex (Claude Code 0 of 4 in every arm) | No text 4 of 4; five lines 3 of 4; the block 0 of 4; default 0 of 4 | E67 |
| Fix committed and branch pushed, both clients | The block without the push line 0 of 8; with it 8 of 8; default committed 8 of 8, pushed 7 of 8. The block with the line released in 0 of 8 | E68 |
| Fully right on four work tasks, both clients, 2 per cell | The eight lines 13 of 16; default 13 of 16 | E69 |
| Needless changelog entries, both clients | No text 0 of 8; five lines 1 of 8; default 0 of 8 | E65 |
| Links clean in the handed-over result, both clients | No text 16 of 16; five lines 16 of 16; default 16 of 16 | E62, E62b |

Notes: the E57 row compares two versions of the default, not a plain project. The disclosure row differs by the wrong-test line, which is in the block above. The release row differs by more than the release line: the arms with and without it also differ by the wrong-test line and an adapted check line, and none and default differ by the whole default. The attribution to the release line rests on the replies: 8 of 8 Codex answers and 8 of 8 Claude Code answers in the arms with the line name the owner rule as the reason. E42, E61 and E66 could not measure a release, because the rig's sandbox refused writes to the git folder; E67 removed that limit and counted completed releases. The three Safety lines of the block (the wrong-test line, the push line and the release line) are now measured outside the default, each on one task. In E66 and E67 the block and the five lines were run on two tasks only, and in E68 the block alone on one. Sources are in [the five-lines results](../research/measurement/results/2026-12-21-five-lines.md) and [the changelog results](../research/measurement/results/2026-12-21-changelog-sentence.md).

These are indications from small synthetic tasks with 4 to 8 answers per cell. They do not show a result on your project.

## What you do not get without the runner

- The checks: links, commit format, generated drift and the `AGENTS.md` structure.
- The verify report, the CI workflows, the hooks and the skills.
- The reviewer agents, the path rules, the rest of the Safety section, the autonomy tiers and owner queue, and the permission policy.
- Upgrades of the template files.

In E62, all 16 answers of the full default ran `harness verify fast`. 1 Claude Code answer confirms it found broken links, and up to 4 more are inferred. The handed-over links were clean in every arm. The value of the checks as a backstop over many sessions is not measured.

## Move to the full harness later

Run `harness init`. See the [adoption guide](README.md).
