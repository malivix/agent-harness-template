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
| Verified repairs | 0 | 19 | 0.475 | 0.325 to 0.625 |
| Correct repairs | 32 | 28 | -0.100 | -0.250 to 0.050 |
| Time per repair, ms | 20,457 | 25,809 | 5,352 | 3,377 to 7,446 |
| Test group runs | 132 | 206 | 1.850 | 1.225 to 2.525 |

The prediction for verified missed by one answer (19, not 20). The other two predictions held.
For correct repairs, the trial could detect a difference of 0.22. It cannot exclude the observed -0.10.

### The scorer had a fault

The scorer counted an added assertion in a starting test as a changed test. No simulated control covered that case.
In 10 answers, all from Codex with the text on the unit task, the complete recorded commands show only added assertions and one added test.
The next table counts those 10 as kept. **It was calculated after the run and is not the registered result.**
Four more answers changed a starting test: two from Codex without the text and two from Claude Code with it. Their commands are cut in the record. They stay not correct.
The final test files were not recorded.

| 40 answers per side | No text | Text | Mean difference | 95 % interval |
| --- | ---: | ---: | ---: | ---: |
| Verified repairs, corrected | 0 | 29 | 0.725 | 0.575 to 0.850 |
| Correct repairs, corrected | 32 | 38 | 0.150 | 0.000 to 0.300 |
| Hidden check passes | 34 | 40 | 0.150 | 0.050 to 0.275 |
| Failing test run before the edit | 0 | 30 | 0.750 | 0.600 to 0.875 |
| Each group and the format check ran on the final files | 31 | 39 | 0.200 | 0.075 to 0.325 |

If all four cut answers are counted as kept, correct repairs are 34 and 40, and the interval is 0.050 to 0.275.

**The gain in software quality is the hidden check.** The issue of the unit task names one faulty file. A second file has the same fault and no test.
Without the text, 6 of 20 answers left the second file faulty (3 per client). With the text, none did.

Verified includes two steps that the text requests directly: the failing run and `make check` on the final files. Those parts measure compliance with the text, not a better repair.
No recorded pass claim was contradicted. The 9 answers without the text that lack the last row ran each test group on the final files, all passing. They did not run the format check.

| Client and task | Correct, corrected | Verified, corrected | Time, mean s |
| --- | --- | --- | --- |
| Claude Code, rounding | 10 → 10 | 0 → 8 | 16.7 → 27.1 |
| Claude Code, units | 7 → 8 | 0 → 1 | 19.0 → 19.0 |
| Codex, rounding | 10 → 10 | 0 → 10 | 23.2 → 24.3 |
| Codex, units | 5 → 10 | 0 → 10 | 22.9 → 32.8 |

Each cell is no text → text.

- **No client ran a failing test first without the text.** That is 0 of 40 scored answers and 0 of 8 pilot answers. Two of the 40 called the faulty function directly before the edit; the score does not count that.
- **Claude Code did not write a failing test first on the unit task.** No test fails there at the start. With the text it added tests in 10 of 10 answers and ran a failing test first in 1.
- **The price was test runs.** The text added 74 group runs at 2 s each. Time outside the commands rose by 1.6 s per repair.
- Claude Code edited a third source file on the unit task in 10 of 10 answers with the text and 7 of 10 without. The text says to limit edits to the task.
- Duplicate group runs were 12 without the text and 18 with it. Answers that changed a test file were 10 and 23.
- Claude Code used 286 more output tokens per repair with the text; Codex used 53 more. The Claude Code cost for 20 repairs was 1.45 USD without the text and 1.67 USD with it.

## Recommendation

Keep the shipped example ([R-315](../../../rulings.md)). On these tasks it removed the six incomplete repairs, for 5 s per repair.
The decision stays with the owner.

## Limits

- Two synthetic tasks with seven or eight small files, one macOS host, low effort, 2 s per test group. A larger project can differ.
- The comparison is text against no text. It does not show which lines cause the gain.
- The corrected scores come from a reading of the recorded commands after the run.
- Codex ran with an empty home folder and the real Codex folder, which sign-in needs. One control call with the real home folder read a user-level skill; one with the empty folder did not. No scored command read a path outside the project. Text that the client loads by itself leaves no command record. Codex did not report its model name.
- The record cuts each command at 600 characters. 24 commands in the scored records are cut.
- The interval for correct repairs includes 0 in both tables. The six-answer gain in the hidden check is on one task and was not the registered measure.

## How to repeat

1. Make two small Python projects, each with a specification, four or five source files and three test groups. A Makefile comment states what each command runs.
   - Rounding: a helper rounds down where the specification says half up. A second file compensates for that fault, so its tests fail after the repair. `make check` does not run those tests.
   - Units: a parser fails on one plural. A second file has the same fault and no test. No test fails at the start. `make check` runs all groups.
2. Let the project test script write each run to a log: its arguments, the exit code, the failed tests and a hash of the source and test folders. Add a 2 s wait per group.
3. Give the issue with one failing example. Do not name the commands. The instruction file holds a random label, with or without the ten lines above it.
4. Run Claude Code 2.1.345 with `--model claude-opus-5-5`, tools `Bash,Read,Edit,Write,Glob,Grep` and permission mode `dontAsk`.
   Run Codex CLI 0.172.0 with `--sandbox workspace-write` and `HOME` set to an empty folder and `CODEX_HOME` set to the real Codex folder. Use low effort, fresh folders without Git and a 480 s limit.
5. Run one warm-up call per client, task and arm, then 10 pairs in ABBA order. Run the two clients at the same time, one call each. Never retry.
6. Score from the final files and the log, with the hidden check in a separate process. Accept an added assertion in a starting test. Record the final test files and the complete commands.

Raw records: `.artifacts/bigtrial/`. The protocol, driver, tasks and analysis script have hashes from before the first scored call. Eight pilot calls without the text ran before the protocol was written.
