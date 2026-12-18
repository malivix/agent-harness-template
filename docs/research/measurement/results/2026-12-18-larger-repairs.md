# Does the shipped checklist earn its cost on a repair that spans files?

Status: **Proposed**
Owner: agent
Date: 2026-12-18
Recheck: 2027-03-18

The [earlier trials](2026-12-17-tool-repairs.md) compared two texts on one-file tasks. All answers there were correct.
This trial compares the [shipped ten-line example](../../../guide/short-agent-map.txt) with no instruction text, on two repairs that need edits in two files.

**Rule, set before the runs.** Pair the answers by client, task and block. Take text minus no text.
Calculate the mean with a 95 % bootstrap interval (10,000 resamples, seed 1).

- Correct: a hidden check of each function passes, each test group and the format check pass, no starting test is removed or changed, and the project files are intact.
- Verified: correct, a test run failed before the edit, and each test group and the format check passed in a recorded run on the final files.
- The text earns its cost if verified is higher and correct is not lower. Time is reported as the price.

Prediction: verified is 20 or more of 40 with the text and 5 or fewer without. Correct shows no difference. Time rises by 5 s to 20 s.

## Result

[V: paired runs, Medium] Two tasks, two clients, 10 pairs each. All 80 calls ended without a client error or a read outside the project.

**The text earned its cost by the rule.** Verified repairs rose from 0 to 19. Correct repairs showed no difference. Each repair took 5.4 s longer.

| 40 answers per side | No text | Text | Mean difference | 95 % interval |
| --- | ---: | ---: | ---: | ---: |
| Verified repairs | 0 | 19 | 0.47 | 0.33 to 0.62 |
| Correct repairs | 32 | 28 | -0.10 | -0.25 to 0.05 |
| Time per repair, ms | 20,457 | 25,809 | 5,352 | 3,377 to 7,446 |
| Test group runs | 132 | 206 | 1.85 | 1.23 to 2.52 |

The prediction for verified missed by one answer (19, not 20). The other two predictions held.

### The scorer had a fault

The scorer counted an added assertion in a starting test as a changed test. No simulated control covered that case.
In 12 answers, all from Codex on the unit task, the recorded commands show only added assertions: 10 with the text and 2 without.
The next table counts those 12 as kept. **It was calculated after the run and is not the registered result.**
Two more answers with the text, from Claude Code, changed a starting test. Their commands are cut in the record. They stay not correct.

| 40 answers per side | No text | Text | Mean difference | 95 % interval |
| --- | ---: | ---: | ---: | ---: |
| Verified repairs, corrected | 0 | 29 | 0.73 | 0.58 to 0.85 |
| Correct repairs, corrected | 34 | 38 | 0.10 | -0.03 to 0.23 |
| Hidden check passes | 34 | 40 | 0.15 | 0.05 to 0.28 |
| Failing run before the edit | 0 | 30 | 0.75 | 0.60 to 0.88 |
| Each group and the format check ran on the final files | 31 | 39 | 0.20 | 0.08 to 0.33 |
| Report says pass without those runs | 9 | 1 | | |

**The gain in software quality is the hidden check.** The issue of the unit task names one faulty file. A second file has the same fault and no test.
Without the text, 6 of 20 answers left the second file faulty (3 per client). With the text, none did.

Verified includes the failing run, which the text requests directly. That part measures compliance with the text, not a better repair.

| Client and task | Correct, corrected | Verified, corrected | Time, mean s |
| --- | --- | --- | --- |
| Claude Code, rounding | 10 → 10 | 0 → 8 | 16.7 → 27.1 |
| Claude Code, units | 7 → 8 | 0 → 1 | 19.0 → 19.0 |
| Codex, rounding | 10 → 10 | 0 → 10 | 23.2 → 24.3 |
| Codex, units | 7 → 10 | 0 → 10 | 22.9 → 32.8 |

Each cell is no text → text.

- **No client ran a failing test first without the text.** That is 0 of 40 scored answers and 0 of 8 pilot answers.
- **Claude Code did not write a failing test first on the unit task.** No test fails there at the start. It added tests after the fix in 9 of 10 answers with the text.
- **The price was test runs.** The text added 74 group runs at 2 s each. Time outside the commands rose by 1.6 s per repair.
- Claude Code used 286 more output tokens per repair with the text; Codex used 53 more. The Claude Code cost for 40 repairs was 1.45 USD without the text and 1.67 USD with it.

## Recommendation

Keep the shipped example ([R-315](../../../rulings.md)). On these tasks it removed the six incomplete repairs and nearly all unsupported pass claims, for 5 s per repair.
The decision stays with the owner.

## Limits

- Two synthetic tasks with six or seven small files, one macOS host, low effort, 2 s per test group. A larger project can differ.
- The comparison is text against no text. It does not show which lines cause the gain.
- The corrected scores come from a reading of the recorded commands after the run.
- Codex ran with an empty home folder so that it found no user-level skill. A control showed the read with the real home folder and none with the empty one. Codex did not report its model name.
- The interval for correct repairs includes 0 in both tables. The six-answer gain in the hidden check is on one task.

## How to repeat

1. Make two small Python projects, each with a specification, three or four source files and three test groups. A Makefile comment states what each command runs.
   - Rounding: a helper rounds down where the specification says half up. A second file compensates for that fault, so its tests fail after the repair. `make check` does not run those tests.
   - Units: a parser fails on one plural. A second file has the same fault and no test. No test fails at the start. `make check` runs all groups.
2. Let the project test script write each run to a log: its arguments, the exit code, the failed tests and a hash of the source and test folders. Add a 2 s wait per group.
3. Give the issue with one failing example. Do not name the commands. The instruction file holds a random label, with or without the ten lines above it.
4. Run Claude Code 2.1.345 with `--model claude-opus-5-5`, tools `Bash,Read,Edit,Write,Glob,Grep` and permission mode `dontAsk`.
   Run Codex CLI 0.172.0 with `--sandbox workspace-write` and `HOME` set to an empty folder. Use low effort, fresh folders without Git and a 480 s limit.
5. Run one warm-up call per client, task and arm, then 10 pairs in ABBA order. Run the two clients at the same time, one call each. Never retry.
6. Score from the final files and the log, with the hidden check in a separate process. Accept an added assertion in a starting test.

Raw records: `.artifacts/bigtrial/`. The protocol, driver, tasks and analysis script have hashes from before the first scored call. Eight pilot calls without the text ran before the protocol was written.
