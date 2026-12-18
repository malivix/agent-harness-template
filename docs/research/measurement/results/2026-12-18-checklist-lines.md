# Which lines of the checklist cause the complete repair?

Status: **Proposed**
Owner: agent
Date: 2026-12-18
Recheck: 2027-03-18

The [larger-repair trial](2026-12-18-larger-repairs.md) found one quality gain: on the units task, the [shipped text](../../../guide/short-agent-map.txt) made each answer repair a second faulty file that the issue does not name. That gain was found after the run.
This trial repeats it and removes or isolates three lines.

- Line 4: For bugs and behavior changes, reuse a failing test. Add cases only for gaps. Vary relevant inputs.
- Line 5: Confirm the failure. Fix its cause. Check a nearby valid input.
- Line 9: Run make check before handover. Run affected tests it misses. Fix regressions.

**Not tested: lines 1, 2, 3, 6, 7, 8 and 10.** The task holds no dependency, no test to weaken, no outside instruction and no policy change. This trial gives no evidence for or against those lines.

**Rule, set before the runs.** The measure is the hidden check of each function against the specification. Pair the answers by client and block.
Calculate the mean difference with a 95 % bootstrap interval (10,000 resamples, seed 1). A failed call counts as a failed check.

- Gate: the full text is higher than no text. If not, the line results are not interpreted.
- A line is necessary if the text without it is lower than the full text. It is sufficient if the line alone is higher than no text.
- Six line comparisons have no correction for their number.

Prediction: the gate holds. Line 5 is necessary and sufficient. Lines 4 and 9 are neither.

## Result

[V: paired runs, Medium] One task, two clients, eight texts, 20 blocks per client: 320 scored calls. One call hit the time limit. No call read outside the project.

**The gate held, and line 4 is necessary and sufficient.** The prediction named the wrong line.

| Text | Hidden check passes, of 40 | Claude Code, of 20 | Codex, of 20 | Failing test run first, of 40 | Time, mean s |
| --- | ---: | ---: | ---: | ---: | ---: |
| None | 30 | 11 | 19 | 1 | 21.0 |
| Full | 39 | 19 | 20 | 21 | 27.0 |
| Without line 4 | 29 | 9 | 20 | 0 | 22.2 |
| Without line 5 | 40 | 20 | 20 | 19 | 25.4 |
| Without line 9 | 40 | 20 | 20 | 25 | 27.7 |
| Line 4 alone | 40 | 20 | 20 | 20 | 26.2 |
| Line 5 alone | 39 | 19 | 20 | 16 | 24.2 |
| Line 9 alone | 32 | 12 | 20 | 0 | 21.1 |

The time for the full text omits the call that hit the limit. That call is the one failed check of the full text; its final files pass the hidden check.

| Comparison, 40 pairs | Mean difference | 95 % interval | Reading |
| --- | ---: | ---: | --- |
| Full minus none (gate) | 0.225 | 0.100 to 0.375 | Higher |
| Without line 4 minus full | -0.250 | -0.400 to -0.100 | Lower: necessary |
| Line 4 alone minus none | 0.250 | 0.125 to 0.400 | Higher: sufficient |
| Without line 5 minus full | 0.025 | 0.000 to 0.075 | No difference (detectable 0.07) |
| Line 5 alone minus none | 0.225 | 0.100 to 0.350 | Higher: sufficient |
| Without line 9 minus full | 0.025 | 0.000 to 0.075 | No difference (detectable 0.07) |
| Line 9 alone minus none | 0.050 | -0.125 to 0.225 | No difference (detectable 0.26) |

- **The whole effect is in Claude Code.** Codex passed 19 or 20 of 20 with every text. In the earlier trial it passed 7 of 10 without text. The trials do not explain that difference.
- **Line 5 works alone and not in the text.** Alone it raised the passes from 30 to 39. The text without line 4 still holds line 5 and passed 29. Some other line appears to cancel it. The trial does not show which.
- **Each failed check has the same form.** Claude Code changed the one file that the issue names (29 answers). Each passing answer also changed the second faulty file.
- **Claude Code almost never ran a failing test first**: 7 of 139 answers with a text. With line 4 it added tests in each answer and ran them after the repair.
- **Codex ran a failing test first when line 4 was present or line 5 stood alone**: 94 of 100 answers. With no text, line 9 alone or the text without line 4, it did so in 1 of 60. The text without line 4 holds line 5 and gave 0 of 20.
- **The price follows the line.** Against no text, line 4 alone cost 5.2 s per repair (3.7 to 6.7), line 5 alone 3.2 s (2.2 to 4.3), line 9 alone 0.1 s (-0.7 to 1.0) and the full text 6.1 s (4.3 to 7.8).
- Three Codex answers renamed a starting test and added an assertion to it. The scorer counts them as a changed test. All three pass the hidden check.

## Recommendation

Keep the shipped text ([R-315](../../../rulings.md)). Line 4 carries the measured gain on this task and must stay.
The result gives no reason to remove a line: lines 5 and 9 showed no gain here, but line 9 covers a case that this task does not hold, and seven lines were not tested.
The decision stays with the owner.

## Limits

- One synthetic task, one fault pattern, one macOS host, low effort. Another task can name another line.
- A line holds up to three sentences. The trial cannot separate them.
- Six comparisons without correction. The two readings for line 4 agree with each other and with the per-arm counts; one alone would be a lead.
- Four calls ran at the same time, against two in the earlier trial. Times are comparable inside this trial only.
- Codex ran with an empty home folder and the real Codex folder. It did not report its model name.
- The text order in a block rotated with the block number. It was not random.

## How to repeat

1. Use the units task, the clients and the flags of the [larger-repair trial](2026-12-18-larger-repairs.md#how-to-repeat).
2. Make eight instruction files: none, the ten lines, the ten lines without line 4, 5 or 9, and each of those lines alone. Add the random label to each.
3. Run one warm-up call per client for none and the full text. Then run 20 blocks per client with each text once per block. Rotate the order by the block number, and reverse it for one client on odd blocks and for the other on even blocks. Never retry.
4. Score the hidden check in a separate process. Keep the final files and the complete commands in each record.

Raw records: `.artifacts/linetrial/`. The protocol, driver, task, texts and analysis script have hashes from before the first scored call.
