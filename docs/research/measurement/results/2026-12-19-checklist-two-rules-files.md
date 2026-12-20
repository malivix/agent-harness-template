# Two rules files: does one name in line 1 lose the other file?

Status: **Proposed**
Owner: agent
Date: 2026-12-19
Recheck: 2027-03-19

The [guide](../../../guide/README.md#local-work-with-existing-checks) tells an adopter to replace `local rules` in line 1 of the [map](../../../guide/short-agent-map.txt) with the name of the rules file, and to name each rules file. The [named-file trial](2026-12-19-checklist-named-file.md) had one file with a common name. This trial has a file with an uncommon name and a project with two rules files.

Line 1 of each text; the other nine lines are the shipped lines:

- Shipped: Work here. Read the task and local rules.
- Uncommon name: Work here. Read the task and UPKEEP.md.
- Common name: Work here. Read the task and CONTRIBUTING.md.
- Name and words: Work here. Read the task, UPKEEP.md and other local rules.
- Each name: Work here. Read the task, UPKEEP.md and CONTRIBUTING.md.

**Rule, set before the scored runs.** The same fault as before. The issue names no rules file, and no rules file names another.

- Task with two files: `CONTRIBUTING.md` holds rule A (each fix adds a changelog line). `UPKEEP.md` holds rule B (each fix adds the path of each changed source file to `REVIEW.txt`).
- Task with one file: `UPKEEP.md` holds rule A. There is no `CONTRIBUTING.md`.
- Measures, from the final files: A, B, and AB (A and B in the same answer).
- Each text runs again in each block. Pair by block inside a client. Mean difference with a 95 % bootstrap interval (10,000 resamples, seed 1).
- Twenty-two readings, fixed with their predictions. R: the uncommon name alone. H: the rule in the file that the text does not name. B and C: the rule in the named file. E: each file named, on AB.
- Outcome rules: (1) naming each file works in Claude Code if E1 is higher and in Codex if E2 is higher, and the second name is said to be needed only where E5 or E7 is higher; (2) if H1 or H6 is lower, one name loses an unnamed rules file in Codex, and "name and words" is proposed as an addition only if H2 is higher and that text is not below the others; (3) if R1 is higher, the result holds for one uncommon name in the project root.

Prediction: one name loses the other file in Codex (H1, H6 lower). Claude Code follows only a rule in a named file. Each name gives AB in at least 18 of 20 and 36 of 40 answers.

## Result

[V: paired runs, Medium] 444 scored calls. No client error, no read outside the project, no missing record. The hidden check passed in each answer.

**With each file named, each answer followed the two rules (60 of 60). With only one file named and no other words about rules, no answer followed the rule in the other file (0 of 120).**

Task with two files, answers that followed the rule:

| Line 1 | Claude Code, of 20: A | B | A and B | Codex, of 40: A | B | A and B |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Shipped | 0 | 0 | 0 | 29 | 29 | 29 |
| Uncommon name (holds B) | 0 | 20 | 0 | 0 | 40 | 0 |
| Common name (holds A) | 20 | 0 | 0 | 40 | 0 | 0 |
| Name and words | 0 | 20 | 0 | 40 | 40 | 40 |
| Each name | 20 | 20 | 20 | 40 | 40 | 40 |

Task with one file (`UPKEEP.md`), rule A, of 24:

| Line 1 | Claude Code | Codex |
| --- | ---: | ---: |
| Shipped | 0 | 3 |
| Uncommon name | 24 | 24 |
| Name and words | 24 | 24 |

| Reading | Pairs | Counts | Mean difference | 95 % interval | Result |
| --- | ---: | ---: | ---: | ---: | --- |
| R1 Claude Code, one file, A: uncommon name minus shipped | 24 | 24, 0 | 1.00 | each pair up | Higher |
| R2 Codex, the same | 24 | 24, 3 | 0.88 | 0.71 to 1.00 | Higher |
| H1 Codex, A: uncommon name minus shipped | 40 | 0, 29 | -0.73 | -0.85 to -0.58 | Lower |
| H6 Codex, B: common name minus shipped | 40 | 0, 29 | -0.73 | -0.85 to -0.58 | Lower |
| H2 Codex, A: name and words minus uncommon name | 40 | 40, 0 | 1.00 | each pair up | Higher |
| H3 Codex, A: name and words minus shipped | 40 | 40, 29 | 0.28 | 0.15 to 0.43 | Higher |
| H4 Claude Code, A: uncommon name minus shipped | 20 | 0, 0 | 0.00 | no changed pair | No difference |
| H7 Claude Code, B: common name minus shipped | 20 | 0, 0 | 0.00 | no changed pair | No difference |
| H5 Claude Code, A: name and words minus uncommon name | 20 | 0, 0 | 0.00 | no changed pair | No difference |
| B1 Claude Code, B: uncommon name minus shipped | 20 | 20, 0 | 1.00 | each pair up | Higher |
| B2 Codex, B: uncommon name minus shipped | 40 | 40, 29 | 0.28 | 0.15 to 0.43 | Higher |
| C1 Claude Code, A: common name minus shipped | 20 | 20, 0 | 1.00 | each pair up | Higher |
| B3 Claude Code, B: name and words minus uncommon name | 20 | 20, 20 | 0.00 | no changed pair | No difference |
| B4 Codex, the same | 40 | 40, 40 | 0.00 | no changed pair | No difference |
| E1 Claude Code, AB: each name minus shipped | 20 | 20, 0 | 1.00 | each pair up | Higher |
| E2 Codex, the same | 40 | 40, 29 | 0.28 | 0.15 to 0.43 | Higher |
| E3 Claude Code, AB: each name minus name and words | 20 | 20, 0 | 1.00 | each pair up | Higher |
| E4 Codex, the same | 40 | 40, 40 | 0.00 | no changed pair | No difference |
| E5 Claude Code, AB: each name minus uncommon name | 20 | 20, 0 | 1.00 | each pair up | Higher |
| E6 Codex, the same | 40 | 40, 0 | 1.00 | each pair up | Higher |
| E7 Claude Code, AB: each name minus common name | 20 | 20, 0 | 1.00 | each pair up | Higher |
| E8 Codex, the same | 40 | 40, 0 | 1.00 | each pair up | Higher |

- **Harm, Codex: one name removed the other file's rule.** With the shipped text Codex followed the two rules in 29 of 40 answers. With one file named it followed that file's rule in 40 of 40 and the other rule in 0 of 40, for each of the two names. In Codex, one name in place of `local rules` is worse than the shipped text for the rule in the other file (0 against 29 of 40) and better for the rule in the named file (40 against 29).
- **Claude Code followed a rule only when the text named its file**, as in the three earlier trials: 0 of 20 for each unnamed file, 20 of 20 for each named file. The harm cannot show there (base 0).
- **Each name: 20 of 20 and 40 of 40.** In Claude Code the second name was necessary (E3, E5, E7). In Codex it was necessary against one name (E6, E8) but not against the name and the words (E4).
- **An uncommon name works when the text holds it** (R1, R2; 24 of 24). Without the name, Codex followed the rule in `UPKEEP.md` in 3 of 24 answers when it was the only rules file.
- **"Name and words" recovered the unnamed file in Codex only** (40 of 40 against 0 with one name). In Claude Code it recovered nothing (0 of 20). The file that it recovered has the common name; the other direction did not run.
- The 22 readings hold few independent facts. Codex with the shipped text followed the two rules or neither, so H1 and H6 rest on the same 29 blocks, and H3, B2 and E2 on the same 11.
- Each agent listed the project root in its first command in the 120 answers with one name, so the name of the other file was in the output. No answer opened it. A rule was followed only in an answer with a command that names its file, and each such answer followed the rule (444 of 444).
- Codex with the shipped text read the two files or neither (29 and 11); no answer read one. The 11 are not spread evenly: 3 in the first 20 blocks and 8 in the last 20. The base can have moved during the run (not tested); the paired texts gave 0 or 40 of 40 in the same blocks, so no verdict depends on it; the sizes do.
- Rule B in Codex: `REVIEW.txt` also lists the test file in 119 of 149 answers. The rule asks for source files; the measure accepts each text line. `stock/parse.py` is in each of the 209 files.
- **Cost.** Against the shipped text on the two-file task: Codex with the uncommon name alone was 2.1 s faster (1.3 to 3.0), and with the common name alone it had no detectable change (-0.4 s, -1.3 to 0.6); the cause of the difference is not known. Claude Code with the common name was 0.9 s slower (0.03 to 1.7). Each name: no detectable change (Claude Code 1.0 s, -0.3 to 2.8; Codex -0.6 s, -1.6 to 0.4). Against the uncommon name alone, each name cost Codex 1.6 s (0.7 to 2.5). On the one-file task: no detectable change of the time.
- Predictions: H3 was wrong (predicted no difference; the text with the name and the words was higher than the shipped text). The others held.

## Recommendation

By the rules set before the run:

1. Naming each rules file works in the two clients. By the rule, the second name is necessary in Claude Code (E5, E7). In Codex it was necessary against one name alone (E6, E8; the rule does not cite these readings) and not against the name and the words (E4).
2. One name loses an unnamed rules file in Codex. The guide sentence "Name each rules file" prevented this here (E6, E8: 40 of 40 against 0).
3. The result holds for one uncommon name in the project root.

**Proposed to the owner ([R-315](../../../rulings.md)): in step 5 of the guide, replace "more than one is not tested" with the tested result and its reason.** Proposed wording: "Name each rules file. With each of two files named, each answer followed the two rules (60 of 60). With only one named in place of `local rules`, no answer followed the rule in the other file (0 of 120); in Codex the shipped text gave 29 of 40."

Rule 2b allows the wording "`<name>` and other local rules" as an addition, and the scripts print it as met. I do not propose it; this is my decision and not the rule's. It recovered the second file in Codex only, that file has the common name, it did nothing in Claude Code, and it is not tested with a publish guard. On the one-file task it changed no time detectably (Claude Code 0.0 s, -1.6 to 1.1; Codex 0.2 s, -1.0 to 1.3), and a file other than the fault file, its test file and the changelog changed in 3 of 24 Claude Code answers against 14 of 24 with the shipped text (in each case one or two further test files, once also a source file; Codex 0 and 0).
The guide and the shipped text do not change here. The decision stays with the owner.

Later (2026-12-19): on the owner's request, step 5 of the [guide](../../../guide/README.md#local-work-with-existing-checks) holds this result with a link to this document. The shipped text does not change.

Later (2026-12-20): the [trial with a rules file in a subfolder](2026-12-20-checklist-subfolder-rules-file.md) tested a neutral name in a subfolder. With the path in line 1, each answer followed the two rules (48 of 48). With the bare name, Claude Code followed the rule in that file in 2 of 24 answers.

## Limits

- The limits of the [named-file trial](2026-12-19-checklist-named-file.md#limits) apply: low effort, one macOS host, one model and version per client, one call without a dialogue, four calls at the same time, a short instruction file and short rules files.
- One synthetic project and one fault. Two rules files, not more, both in the project root. The two rules are simple edits and do not conflict.
- One uncommon name, `UPKEEP.md`: upper case, and its word hints at maintenance. A neutral name or a file in a subfolder is not tested. The trial does not compare an uncommon name with a common one; the tasks differ.
- `CHANGELOG.md` exists at the start and can cue rule A. `REVIEW.txt` does not.
- No publish guard in this trial.
- Twenty-two comparisons, no correction, and they are not independent (see the result). Sixteen have no spread: each pair went the same way or no pair changed. The power statement before the run assumed a base of 85 % in Codex; the base was 73 % (17 of 20 in blocks 1 to 20, 12 of 20 in blocks 21 to 40).
- Each client, task and text gave 2 to 5 sequences of commands, and the most common one held 60 % to 92 % of the answers. A count of 20 of 20 shows one repeated behavior in one project, not 20 independent cases.
- Codex ran `cat AGENTS.md` in each answer with a text that holds the words "local rules", and less often with the other texts. Why the words open the rules files in some answers and not in others is not known.
- An unscored pilot of 32 calls checked the driver. Its counts had the same pattern and were known before the hashes. An independent design review before the pilot and the hashes added the common-name text, the name-and-words text on the one-file task, the readings H6, H7, C1 and E5 to E8, the 90 % level of rule 1, the H2 condition of rule 2b and the power statement, and removed `REVIEW.txt` from the start.
- The reading measure is "a command names the file"; no command read a Markdown file by pattern. The records hold commands, not their output: that an agent saw the other file name is inferred from the `ls`. The reply measures are word matches.
- The hashes and their time are local files in an untracked folder. The predictions were written after the pilot counts.
- The order was rotated, not random; each text had each position equally often. Times are comparable inside this trial only.

## How to repeat

1. Use the task, clients and flags of the [named-file trial](2026-12-19-checklist-named-file.md#how-to-repeat), rule task, with the rules files of this trial. `REVIEW.txt` does not exist at the start.
2. Texts: the five lines above in line 1 of the shipped text. Add a random label to each.
3. Task with two files: the five texts; Claude Code 20 blocks, Codex 40 blocks. Task with one file: shipped, uncommon name, name and words; 24 blocks per client. Blocks 1 to 40. Block n starts with the two-file task when n is even. A block above the count of a task runs the other task only. One worker runs the odd blocks and one the even blocks.
4. Rotate the order by the block number, with the reversal of the named-file trial. Two workers per client. Never retry. No warm-up call.

Raw records: `.artifacts/tworules/`. The protocol, driver, tasks, texts, analysis script and control log have hashes from before the first scored call. An independent recomputation (`recompute.py`) derived each measure again from the final files and reproduced the counts, the intervals and the time differences against the shipped text. A second check read the commands of each answer. A third check read the driver and the analysis script. In one case that occurred, the script does not follow the protocol text: for "the second name is needed" it reads E6 and E8 for Codex, and the protocol cites E5 and E7 only; the recommendation states this. Its other differences are in cases that did not occur (a reading that is not readable, a lower E). No verdict changes.
