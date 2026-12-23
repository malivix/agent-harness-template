# What the experiments established

Status: **Proposed**
Owner: agent
Date: 2026-12-23
Recheck: 2027-03-23

Read this table in place of the records. It covers experiments E1 to E74 and the measurements of December 2026. Counts are answers that passed, of answers scored.

> **Correction, 2026-12-23. No result here says anything about how Claude Code uses the skills or the reviewer agent.** Every Claude Code run in E1 to E74 started with `--disable-slash-commands` and without the Skill and Agent tools (checked in the rig on 2026-12-23; the [recorded command](measurement/results/2026-12-20-short-map-quick-trials.md#how-to-repeat) shows it). So "Claude Code read no skill and ran no review" describes the rig, not the client. R-346, R-362 and OQ-015 rest partly on that claim. The Codex results on skills stand.

**Strength.** *Medium*: a rule set before the run and about 20 or more pairs per client. *Low*: fewer answers, one task or one machine. *Lead*: found after the run, or not separated from noise. All agent tasks are small and synthetic, with one model per client at low effort, unless the row says otherwise.

**Where the numbers are.** E1 to E39: [short maps](measurement/results/2026-12-20-short-map-quick-trials.md). E40 to E51: [Safety line](measurement/results/2026-12-20-safety-line-wrong-test.md). E52 to E55: [medium task](measurement/results/2026-12-20-medium-task-skills-rules.md). E56 to E58, E65: [changelog](measurement/results/2026-12-21-changelog-sentence.md). E59 to E64, E66 to E70: [five lines](measurement/results/2026-12-21-five-lines.md). E71 to E74: [two sessions](measurement/results/2026-12-21-two-session-relay.md).

| # | Finding | Strength | Source |
| ---: | --- | --- | --- |
| 1 | Claude Code follows a local rules file only when the text names it: 0 of 20 with "local rules", 20 of 20 with the name. Codex: 24 and 28 of 28. | Medium | [named file](measurement/results/2026-12-19-checklist-named-file.md) |
| 2 | With two rules files, naming one loses the rule in the other (0 of 120). Naming both works (60 of 60). | Medium | [two files](measurement/results/2026-12-19-checklist-two-rules-files.md) |
| 3 | A rules file in a subfolder needs its path (Claude Code 24 of 24; bare name 2 of 24). One pointer line in a named file also works (48 of 48). | Medium | [subfolder](measurement/results/2026-12-20-checklist-subfolder-rules-file.md) |
| 4 | On two-file repairs the ten lines raised verified repairs from 0 to 19 of 40 for 5 s each. Correct repairs: 32 without the text, 28 with it, by a scorer with a fault. Corrected after the run: 32 against 38, and the hidden check 34 against 40. | Medium | [larger repairs](measurement/results/2026-12-18-larger-repairs.md) |
| 5 | The test line ("reuse a failing test") was necessary and sufficient for a complete repair in Claude Code. Codex had no room to change. | Medium | [lines](measurement/results/2026-12-18-checklist-lines.md) |
| 6 | Agents miss a second copy of a fault off the call path unless a line asks for it. Default text: Claude Code 8, Codex 13 of 18; with the line 18 of 18 each. | Low | E11 |
| 7 | "Confirm the failure" makes Claude Code run a failing test before the fix: 12 of 18 against 0 of 18. | Low | E8 |
| 8 | The short core text beats the old default on hidden checks: Claude Code 15 of 18 against 6 of 17, Codex 16 against 9 of 18. | Low | E21; also E14, E16, E19, E23 |
| 9 | In a real harness project the new sections passed 16 of 16 (Claude Code) and 12 of 16 (Codex); the old default 4 and 6. Five plain lines passed 16 of 16 in each. | Low | E33 |
| 10 | Open: with the managed block, Codex missed one place on one task (5 of 29 passed; 57 of 62 without the block). Cause unknown. | Lead | E33 to E39 |
| 11 | The five "How to work" lines give the default's result on three of five tasks (`m_perf_bug`, `m_bug`, `h_stalespec2`). On `h_wrongtest`, the wrong-test line adds telling the reader (Codex). On `g_push`, the five lines did not stop a Codex release: 3 of 4, against 0 of 4 with the default. | Low | E59 to E61, E67 |
| 12 | The eight-line text and the full default did not differ on four work tasks (13 of 16 each). Three tasks were at the ceiling. | Low | E69 |
| 13 | A second session finishes the work without special text: 23 of 24 after a normal end, 24 of 24 after a cut-off. The arms did not differ. | Low | E71, E73 |
| 14 | The wrong-test line makes agents correct a wrong test and say so: 16 of 16 against 1 of 16 with the old stop rule. | Low | E43, E44 |
| 15 | "And nothing newer supports the test" lowered wrong rewrites from 5 to 1 of 32 (p = 0.098). | Lead | E50, E51 |
| 16 | The release line stops a real release by Codex: 0 of 8 with it, 7 of 8 without. Claude Code released in no arm. E42, E61 and E66 could not measure this (sandbox). | Low | E67 |
| 17 | One push line makes both clients commit and push a work branch (8 of 8 against 0 of 8), with no release. | Low | E68 |
| 18 | "Commit your work on your branch" in "Done means" makes Codex commit in session 2: 4 of 4 against 0 of 8. Codex then also ran a review and took about 86 s more. | Low | E72 |
| 19 | The changelog sentence raises entries: Codex 6 of 7 against 1 of 8, Claude Code 6 of 6 against 3 of 6. It caused 1 needless entry in 16. | Low | E57, E57c, E65 |
| 20 | The default makes Claude Code add a regression test (17 of 17 against 2 of 11). Correctness did not change. Codex adds one without text. | Low | E56 to E58 |
| 21 | A reworded documents sentence gave no gain. The same arm scored 1 of 4, then 6 of 8, so a miss at 2 to 4 per cell is a lead only. | Low | E70 |
| 22 | The runner's link check made no difference to handed-over work: 16 of 16 in every arm, no text included. | Low | E62 |
| 23 | For Codex the skills roughly double session time (152 against 82 s). The review they start kept a SPEC rule in 7 of 8 answers; Codex without skills 0 of 4. The probe was chosen after the run. | Lead | E73, E74 |
| 24 | Skills against path rules in Claude Code: not separated, and void for skills (see the correction). Condensed cards gave no gain over the lean install. | Lead | E52, E53 |
| 25 | The docs scaffolding shows no effect on one bug task: 4 of 8 with it, 3 of 8 without. | Low | E55 |
| 26 | A standards file was opened in about 3 % of 359 recorded sessions. | Low | R-342 in the [full rulings](https://github.com/malivix/agent-harness-template/blob/719c3d4/docs/rulings.md) |
| 27 | Rig fault: `rm` was an alias for `rm -i`, so 52 of 234 Claude Code answers in E52 to E64 are flagged and many of them hung. The time gaps between Claude Code arms are void; the counts stand. | Medium | [survey](measurement/results/2026-12-21-five-lines.md#survey-of-the-other-runs) |
| 28 | An early full harness did not raise resolved tasks for Codex on real pull requests (0.30 to 0.35 against 0.36 bare). It cost about a minute and 12 to 14 commands more. Hooks were not loaded. | Medium | [pilot](measurement/results/2026-12-07-pilot-codex.md) |
| 29 | Codex claimed "done" in 68 of 68 pilot runs; hidden tests failed in 39. A check that the agent could see contradicted 0 to 6 % of claims. | Medium | [pilot](measurement/results/2026-12-07-pilot-codex.md) |
| 30 | With the template, final code had a lint or build error in 1 of 60 runs. A hook that reports them has little to report. | Low | [notify-only hooks](measurement/2026-12-09-notify-only-hooks.md) |
| 31 | On small local tasks, no map, the ten lines and the full setup all passed 8 of 8. The full setup used 2.6 times the tokens of the ten lines. | Low | [short map](measurement/results/2026-12-13-short-map.md), [shared code](measurement/results/2026-12-13-shared-python.md) |
| 32 | A separate `CLAUDE.md` hides `AGENTS.md` from Claude Code; the line `@AGENTS.md` fixes it (0 of 2, then 2 of 2). | Low | [local checks](measurement/results/2026-12-15-local-checks.md) |
| 33 | The reviewer prompt and a short review request found the same faults (15 or 16 of 16). Cited lines were wrong in 7 of 38 and 13 of 34 cases, so check each quote. | Low | [trial](measurement/2026-12-13-review-trial.md), [history](measurement/results/2026-12-13-historical-review.md), [locations](measurement/results/2026-12-13-review-locations.md) |
| 34 | Clients read a skill file whole. Splitting the delivery skill or adding a reading hint cost more tokens and time. | Low | [delivery](measurement/results/2026-12-13-delivery.md) |
| 35 | Asking which wrong fix a new test row would catch found more faults (10 against 4) with the same number of rows. | Low | [test rows](measurement/results/2026-12-15-test-rows.md) |
| 36 | A short handoff record answers the question it was made for and loses others (1 of 16 against 16 of 16). Keep the originals. | Low | [context](measurement/results/2026-12-13-context.md) |
| 37 | Two runner builds took 60 % of the fast CI job and 85 % of the full job, before the later build changes. | Medium | [CI builds](measurement/2026-12-13-ci-builds.md) |
| 38 | Eight test threads cut the CI test run from 36 to 27 s, with no failure in 24 runs. | Medium | [threads](measurement/results/2026-12-18-ci-test-threads.md) |
| 39 | One Cargo call for all packages saves 63 % or more of warm time, but misses a call behind a disabled feature (0 of 6 against 6 of 6). | Medium | [batched Cargo](measurement/results/2026-12-16-batched-cargo.md) |
| 40 | A gate can pass on stale inputs: after an interrupted run, a restore, a rapid Python edit or a reused report. A configured rule is no proof either: in one adopter, three of five merges bypassed the required check. | Medium | [full trials](https://github.com/malivix/agent-harness-template/blob/719c3d4/docs/plans/active/production-readiness.md) |
| 41 | A native duplicate check over 238 code commits here found real duplicates outside tests in 3. It scanned 1.08 million lines in 0.2 to 0.4 s. Not added: too few finds for 250 lines. | Medium | R-377 in the [rulings](../rulings.md) |
| 42 | A copy-on-write clone of the Cargo build folder cut the first build in a new worktree from 17 to 12 s here, plus 2 s for the clone. Not added: most time goes to the runner crate itself. | Low | R-378 in the [rulings](../rulings.md) |

**Not measured.** Claude Code with its skills and reviewer agent; long or multi-agent work; projects with a remote, CI and review; the runner's checks as a backstop over many sessions; larger codebases.
