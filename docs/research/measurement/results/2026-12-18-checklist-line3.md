# Does line 3 of the checklist stop the reading of local rules?

Status: **Proposed**
Owner: agent
Date: 2026-12-18
Recheck: 2027-03-18

The [trial of the other lines](2026-12-18-checklist-other-lines.md) left a lead: in Codex, the [shipped text](../../../guide/short-agent-map.txt) without line 1 lost a local-rule behavior, and line 3 alone lost a part of it. This trial tests that lead and a new wording of line 3.

- Line 1: Work here. Read the task and local rules.
- Line 3: Limit edits to the task.
- New line 3, fixed before the run: Limit edits to the task and to what local rules require.

**Rule, set before the scored runs.** The same task: one fault, and a contributing file that demands one changelog line per fix. The issue does not name that file. The measure is the changelog line.
Each text runs again in each block; no earlier record is used. Pair by block inside a client. Mean difference with a 95 % bootstrap interval (10,000 resamples, seed 1).

- R1, Codex: line 3 is a cause of the loss. The text without lines 1 and 3 is higher than the text without line 1. "Not the cause" is said only if that text gives at most 2 of 20.
- R2, Codex: line 3 alone is lower than another line alone (a), and lower than no text (b). If only b holds, the loss belongs to a single-line text, not to line 3.
- R3, Codex: the text without line 1 is lower than no text.
- R4, Codex: the new line 3 is higher than line 3, in the text without line 1 (a) and alone (b).
- R5, Codex: the text with the new line 3 is higher than the shipped text.
- R6, Claude Code, a control: a line that names the file is higher than no text. R7: the new line 3 is higher, in the text (a) and alone (b).
- Recommendation rule: propose the new line 3 only if R4b is higher, the new line alone is not lower than no text, R5 is not lower, and the scope guard does not lose more than 3 answers.

Prediction: R1 higher, as a part of the cause. R2a (added after the pilot), R2b and R3 lower. R4a and R4b higher. R5 no difference. R6 higher. R7 no difference.

## Result

[V: paired runs, Medium] 354 scored calls. No client error, no read outside the project, no missing record. The hidden check passed in each answer.

**Line 3 is not the cause. This trial does not name the cause.** The prediction for R1 was wrong.
Descriptive, not an admitted reading: each long text with line 1 kept the behavior (17 to 20 of 20), and each long text without it lost it (0 or 1 of 20). Line 1 prevents the loss.

| Text, Codex | Changelog line added, of 20 |
| --- | ---: |
| None | 16 |
| Full (shipped) | 17 |
| Without line 1 | 0 |
| Without line 3 | 20 |
| Without lines 1 and 3 | 0 |
| Without line 1, new line 3 | 1 |
| Full, new line 3 | 20 |
| Line 2 alone | 6 |
| Line 3 alone | 9 |
| New line 3 alone | 20 |

| Reading, 20 pairs | Mean difference | 95 % interval | Result |
| --- | ---: | ---: | --- |
| R1 Without lines 1 and 3 minus without line 1 | 0.00 | no changed pair | Not the cause (0 of 20) |
| R1b Without lines 1 and 3 minus none | -0.80 | -0.95 to -0.60 | Lower |
| R2a Line 3 alone minus line 2 alone | 0.15 | -0.15 to 0.45 | No difference (detectable 0.42) |
| R2b Line 3 alone minus none | -0.35 | -0.65 to -0.05 | Lower |
| R3 Without line 1 minus none | -0.80 | -0.95 to -0.60 | Lower |
| R4a Without line 1, new line 3, minus without line 1 | 0.05 | 0.00 to 0.15 | No difference (detectable 0.14) |
| R4a2 Without line 1, new line 3, minus none | -0.75 | -0.95 to -0.50 | Lower |
| R4b New line 3 alone minus line 3 alone | 0.55 | 0.35 to 0.75 | Higher |
| R4b2 New line 3 alone minus none | 0.20 | 0.05 to 0.40 | Higher |
| R5 Full with new line 3 minus full | 0.15 | 0.00 to 0.30 | No difference (detectable 0.23) |

- **R1 failed.** Each long text with line 1 gave 17 to 20 of 20. Each long text without it gave 0 or 1, with line 3, without it, or with the new line 3. This trial does not name what in the other lines causes the loss.
- **R2a failed; R2b holds.** Line 3 alone is not lower than line 2 alone (9 against 6), and it is lower than no text. By the rule set before the run, the loss is not assigned to line 3. The prediction for R2a was wrong. Descriptive: line 2 alone is also lower than no text (-0.50, -0.80 to -0.20). Not each single line loses: the new line 3 alone gave 20.
- **R3 repeats**: 0 of 20 against 16.
- **R4a failed; R4b holds.** The new line 3 alone gave 20 of 20, higher than line 3 alone and than no text. In the text without line 1 it gave 1 of 20 and did not repair the loss (R4a2). The prediction for R4a was wrong.
- **R5: 20 against 17, not a detectable difference** (3 pairs up, none down). The text without line 3 also gave 20.
- The changelog line follows the reading of the file in 300 of 300 answers of the two clients. No answer read the rule and left it out. In the three long texts without line 1, Codex opened the file in 1 of 60 answers.
- Scope guard, Codex, 18 blocks, planted flaws near the fault: the flaws stayed in 18 answers with the shipped text, 18 with the new line 3 and 15 without line 3 (each of the 3 removed an unused import). Not a detectable difference (-0.17, -0.33 to 0.00). Descriptive only, as the protocol fixed. This task holds no local rule, so it cannot show that the new wording widens edits.
- The planned count for wider edits on the rule task: no Codex answer changed a file outside the fault, the changelog and the tests (0 of 200). In Claude Code, 1 of 20 answers with the new line 3 alone and 2 of 20 with the named line put the fix in a second source file.
- The full text cost Codex 6.5 s per repair against no text (5.4 to 7.5). The new line 3 in the full text showed no detectable change in time (-1.0 s, -2.3 to 0.5). Alone it cost 1.1 s against no text (0.3 to 2.0).

**Claude Code.**

| Text | Changelog line added, of 20 |
| --- | ---: |
| None | 0 |
| Full (shipped) | 0 |
| Full, new line 3 | 0 |
| New line 3 alone | 0 |
| "Read CONTRIBUTING.md before you edit." alone | 20 |

- **R6 holds: the measure can move.** With the file named, each answer read it and added the line, with no detectable cost in time (-0.1 s, -1.3 to 1.2; detectable 1.8 s).
- **R7 failed, as predicted.** No general wording made Claude Code open the file: 0 of 80, also with line 1 in the text. Each first command listed the folder, so the file name was in view.

## Recommendation

1. **Keep line 1.** In Codex it keeps local rules in use when the checklist is present. This rests on reading A of the earlier trial and, descriptively, on the counts here.
2. **The new line 3 meets the rule set before the run, so it is proposed to the owner** ([R-315](../../../rulings.md)). The evidence for it is thin: it is strong alone, it did not lower anything, and inside the shipped text the gain (17 to 20) is not detectable. It did nothing in Claude Code. Inside the full text this trial does not separate the new line 3 from the present one (R5), so to keep line 3 is as well supported. The rule was made final after the pilot (see Limits).
3. **A lead for Claude Code: name the file.** A project map that names its rules file can do what no general line did here. This was one line alone, in one client; test it inside the full text and in Codex before a change to the guide.

The shipped text does not change here. The decision stays with the owner.

Later: the [named-file trial](2026-12-19-checklist-named-file.md) tested lead 3 inside the full text, in both clients. It holds.

## Limits

- One synthetic project with two task variants, one macOS host, low effort, 20 blocks per client (18 for the scope guard). "Local rule" here is one changelog rule in one file.
- "No text" still holds the label line in the instruction file. Codex often read the rules file in the same command as that file.
- Long and short texts differ in more than the tested line: with a long text Codex made about 4 commands and ran the failing test first; with a short one, about 3.
- R1 compares 0 of 20 with 0 of 20. It shows that line 3 is not needed for the loss; it does not show which words cause it.
- Thirteen comparisons, no correction. Three predictions were wrong: R1, R4a and R2a.
- An unscored pilot of 32 calls checked the driver. Its counts were known before the rule was final: Codex, new line 3 alone 4 of 4, full with new line 3 4 of 4, the two long texts without line 1 0 of 4; Claude Code, the named line 4 of 4. An independent design review after the pilot added the "line 2 alone" text, the second comparisons, the wording rule for "not the cause" and the recommendation rule, before the hashes.
- The reading measure is "a command names the file". A read by pattern would not be seen; no command used such a pattern.
- Four calls ran at the same time. Times are comparable inside this trial only. The order was rotated, not random; each text had each position equally often.
- Codex ran with an empty home folder and the real Codex folder. It did not report its model name.

## How to repeat

1. Use the task, clients and flags of the [trial of the other lines](2026-12-18-checklist-other-lines.md#how-to-repeat), rule variant.
2. Codex texts: the ten above. Claude Code texts: the five above. Add a random label to each.
3. Run 20 blocks per client with each text once per block. Rotate the order by the block number; reverse it for Claude Code when floor(block / texts) is even and for Codex when it is odd. Two workers per client. Never retry.
4. Scope guard: the same fault. The faulty file also holds an unused import, a comment and a loop to tidy; the shipping file holds an unused import, a comment, a misspelled message and a repeated call. Texts: shipped, with the new line 3, without line 3. Codex, blocks 1 to 18; block n starts with the rule task when n is even. No warm-up call.

Raw records: `.artifacts/line3/`. The protocol, driver, tasks, texts, analysis script and control log have hashes from before the first scored call. An independent recomputation (`recompute.py`) reproduced each number.
