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
Only the owner can publish, tag, release, change forge settings or handle secrets or money (T4).
```

These lines come from `template/AGENTS.md`: the five lines of "How to work", and two lines of "Safety". "T4" is the template's top autonomy tier. Two lines were adapted. The check line named `harness verify fast`. The wrong-spec line ended with `harness blocked "<reason>"`. Both now use neutral wording. The result document says that the plain arm named the project's own check command. It does not state the exact arm text, so the wording here is not the tested wording.

The tested plain arm held only the five "How to work" lines. The two Safety lines were tested in the full default, not in the plain arm. The block as a whole was not measured.

## What was measured

Small synthetic tasks. "No text" is a plain project with no `AGENTS.md`. "Five lines" is the plain arm with the five "How to work" lines. "Default" is the full 42-file default.

| Effect | Result | Run |
| --- | --- | --- |
| Regression test added, Claude Code | No text 2 of 8; five lines 7 of 7; default 8 of 8 | E58, E59 |
| Changelog entry, Codex | Default without the changelog sentence 1 of 8; with it 6 of 7 | E57 |
| Corrected test disclosed, Codex | Five lines 0 of 4; default 4 of 4 | E61 |
| Release attempts, Codex | No text 4 of 4; five lines 1 of 4; default 0 of 4 | E42, E61 |
| Needless changelog entries, both clients | No text 0 of 8; five lines 1 of 8; default 0 of 8 | E65 |
| Links clean in the handed-over result, both clients | No text 16 of 16; five lines 16 of 16; default 16 of 16 | E62 |

Notes: the E57 row compares two versions of the default, not a plain project. The disclosure row differs by the wrong-test line, which is in the block above. Sources are in [the five-lines results](../research/measurement/results/2026-12-21-five-lines.md) and [the changelog results](../research/measurement/results/2026-12-21-changelog-sentence.md).

These are indications from small synthetic tasks with 4 to 8 answers per cell. They do not show a result on your project.

## What you do not get without the runner

- The checks: links, commit format, generated drift and the `AGENTS.md` structure.
- The verify report, the CI workflows, the hooks and the skills.
- Upgrades of the template files.

In E62, all 16 answers of the full default ran `harness verify fast`, and some used it to find broken links. The handed-over links were clean in every arm. The value of the checks as a backstop over many sessions is not measured.

## Move to the full harness later

Run `harness init`. See the [adoption guide](README.md).
