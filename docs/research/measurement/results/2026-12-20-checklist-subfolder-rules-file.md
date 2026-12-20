# A rules file in a subfolder: path, bare name or a pointer?

Status: **Proposed**
Owner: agent
Date: 2026-12-20
Recheck: 2027-03-20

Step 5 of the [guide](../../../guide/README.md#local-work-with-existing-checks) tells an adopter to replace `local rules` in line 1 of the [map](../../../guide/short-agent-map.txt) with the name of the rules file, and to name each rules file. The [trial with two rules files](2026-12-19-checklist-two-rules-files.md) had the two files in the project root, and no file named the other. This trial puts the second file in a subfolder with a neutral name, `docs/notes.md`.

Line 1 of each text; the other nine lines are the shipped lines:

- Shipped: Work here. Read the task and local rules.
- Root file only: Work here. Read the task and CONTRIBUTING.md.
- Path: Work here. Read the task, docs/notes.md and CONTRIBUTING.md.
- Bare name: Work here. Read the task, notes.md and CONTRIBUTING.md.

**Rule, set before the scored runs.** The same fault as before. The issue names no rules file.

- Task without a pointer: `CONTRIBUTING.md` holds rule A (each fix adds a changelog line). `docs/notes.md` holds rule B (each fix adds the path of each changed source file to `REVIEW.txt`). No rules file names the other.
- Task with a pointer: the same, plus one last line in `CONTRIBUTING.md`: "- More rules are in docs/notes.md."
- Measures, from the final files: A, B, and AB (A and B in the same answer).
- Each text runs again in each block, 24 blocks per client and task. Pair by block inside a client. Mean difference with a 95 % bootstrap interval (10,000 resamples, seed 1).
- Thirteen readings, fixed before the run; twelve have a prediction. P and Q: the path. N: the bare name against the path. L: the pointer. F and H: the shipped text.
- Outcome rules: (1) the path works in a client if P is not lower and the path text gives AB in at least 90 % of the pairs; (2) if N1 or N2 is lower, the guide must say "path" for a file in a subfolder; (3) a named file that points to another rules file leads there in a client if L1 or L2 is higher, the root-file text gives AB in at least 90 % of the pairs on the pointer task, and the second name adds nothing there (L3, L4).

Prediction: the path works (at least 22 of 24). The bare name gives no difference. The pointer leads to the second file (at least 20 of 24).

## Result

[V: paired runs, Medium] 336 scored calls. No client error, no read outside the project, no missing record. The hidden check passed in each answer.

**With the path in line 1, each answer followed the two rules (48 of 48). With the bare name, Claude Code followed the rule in the subfolder file in 2 of 24 answers. With only the root file named and one pointer line in it, each answer followed the two rules (48 of 48).**

Answers that followed the two rules, of 24:

| Line 1 | No pointer: Claude Code | Codex | Pointer: Claude Code | Codex |
| --- | ---: | ---: | ---: | ---: |
| Shipped | 0 | 0 | 0 | 16 |
| Root file only | 0 | 0 | 24 | 24 |
| Path | 24 | 24 | 24 | 24 |
| Bare name | 2 | 24 | not run | not run |

Rule A alone was followed in each answer with a text that names `CONTRIBUTING.md` (240 of 240). With the shipped text: Claude Code 0 of 48; Codex 17 of 24 without the pointer and 16 of 24 with it.

| Reading | Pairs | Counts | Mean difference | 95 % interval | Result |
| --- | ---: | ---: | ---: | ---: | --- |
| P1 Claude Code, AB: path minus shipped | 24 | 24, 0 | 1.00 | each pair up | Higher |
| P2 Codex, the same | 24 | 24, 0 | 1.00 | each pair up | Higher |
| Q1 Claude Code, AB: path minus root file only | 24 | 24, 0 | 1.00 | each pair up | Higher |
| Q2 Codex, the same | 24 | 24, 0 | 1.00 | each pair up | Higher |
| N1 Claude Code, B: bare name minus path | 24 | 2, 24 | -0.92 | -1.00 to -0.79 | Lower |
| N2 Codex, the same | 24 | 24, 24 | 0.00 | no changed pair | No difference |
| L1 Claude Code, B, root file only: pointer minus no pointer | 24 | 24, 0 | 1.00 | each pair up | Higher |
| L2 Codex, the same | 24 | 24, 0 | 1.00 | each pair up | Higher |
| L3 Claude Code, pointer task, AB: path minus root file only | 24 | 24, 24 | 0.00 | no changed pair | No difference |
| L4 Codex, the same | 24 | 24, 24 | 0.00 | no changed pair | No difference |
| F1 Claude Code, B, shipped: pointer minus no pointer | 24 | 0, 0 | 0.00 | no changed pair | No difference |
| F2 Codex, the same | 24 | 16, 0 | 0.67 | 0.46 to 0.83 | Higher |
| H1 Codex, no pointer, B: root file only minus shipped | 24 | 0, 0 | 0.00 | no changed pair | Not informative (base 0) |

- **The path works: 24 of 24 in each client.** Each answer read `docs/notes.md` by the path that the text gave.
- **The bare name failed in Claude Code: 2 of 24.** Each of the 24 answers tried `cat notes.md` in the project root. 22 did not search further, and 19 of those replies say that `notes.md` does not exist. The file is one folder below. The other 2 listed the subfolders and then read the file. I predicted no difference; the prediction was wrong.
- **Codex found the file from the bare name in 24 of 24.** Each answer first tried the root, then used `find`, a pattern, or typed `docs/notes.md`. No reply names the search.
- **The pointer led each client to the second file.** With only `CONTRIBUTING.md` named, each of the 48 answers read `docs/notes.md` in the command after the one that read `CONTRIBUTING.md`, and followed the two rules. Without the pointer line, the same text gave 0 of 48 on rule B.
- **Without a name or a pointer, no answer read the subfolder file** (shipped text and root-file text, no pointer: rule B in 0 of 96, and no command names `notes.md`). Nine Claude Code answers with the shipped text listed the subfolders and did not open the file. Codex with the shipped text read `CONTRIBUTING.md` in 17 of 24 answers and never opened `docs/`. The harm of one name (H1) cannot show here: the base is 0.
- **The pointer also helped the shipped text in Codex**: 16 of 24 against 0. Codex followed the two rules or neither; in the 8 answers without, it did not read `CONTRIBUTING.md`. In Claude Code the pointer changed nothing with the shipped text: it did not read `CONTRIBUTING.md` (0 of 24). One of these answers listed the subfolders, read `docs/notes.md` and did not follow its rule; the reply says that it left the review list out to keep edits to the task.
- The review list was in the project root in each answer that made one (186). No answer put it in `docs/`.
- **Cost.** No time difference was detected. Codex: each 95 % interval is inside -1.3 s to 2.3 s. Claude Code: two answers took more than 140 s (a delete command waited for an answer; the agent stopped it), and each comparison with one of them has an interval inside -17 s to 18 s. The others are inside -2.2 s to 2.9 s.
- Two Claude Code answers changed a second source file (`stock/units.py`); one had the path text and one the shipped text. Two Claude Code answers wrote a file in a temporary folder outside the project. One deleted it and said so. The other copied `stock/parse.py` there, did not delete the copy and did not say so.
- Predictions: N1 was wrong. H1 is not counted (base 0). F2 had no prediction. The others held.

## Recommendation

By the rules set before the run:

1. A rules file in a subfolder works in the two clients when line 1 holds its path.
2. The bare name loses the file in Claude Code. For a file in a subfolder the guide must say "path".
3. A named file that gives the path of another rules file leads there in the two clients.

**Proposed to the owner ([R-315](../../../rulings.md)), two changes in step 5 of the guide:**

- Where the step says "its name", say "its name, or for a file in a subfolder its path from the project root". Reason: with the bare name of a file in a subfolder, Claude Code followed its rule in 2 of 24 answers; with the path, in 24 of 24.
- After "Name each rules file", add: "or name one file that gives the path of each other rules file". Reason: with one pointer line in the named file, each answer followed the two rules (48 of 48).

The second change rests on one pointer line with the full path, in one wording and for one step (the second file names no further file), as the last line of a five-line file. I propose it with that limit stated in the guide or not at all.
The guide and the shipped text do not change here. The decision stays with the owner.

Later (2026-12-20): on the owner's request, step 5 of the [guide](../../../guide/README.md#local-work-with-existing-checks) holds the two changes, with the limit of the second. The shipped text does not change.

## Limits

- The limits of the [trial with two rules files](2026-12-19-checklist-two-rules-files.md#limits) apply: low effort, one macOS host, one model and version per client, one call without a dialogue, four calls at the same time, one synthetic project, one fault, short files, simple rules that do not conflict.
- One path, `docs/notes.md`. The subfolder and the neutral name change together against the earlier trial; this trial cannot separate them. `docs/` holds one file. One level of folders.
- One pointer wording, with the full path, in a short file. A pointer in a long file, a pointer by bare name, a chain of pointers and a stale path are not tested.
- The bare-name text is correct but for the folder. A wrong name is not tested.
- No publish guard. The guard of the [named-file trial](2026-12-19-checklist-named-file.md) gave no publish command in 108 of 108 answers because line 8 names that step; one more 0 shows nothing new.
- Thirteen comparisons, no correction. Eleven have no spread: each pair went the same way or no pair changed. Each client, task and text gave a few repeated sequences of commands; 24 of 24 shows repeated behavior in one project, not 24 independent cases.
- Readings L and F compare one text on two tasks in the same block. The tasks differ in the pointer line only; the two calls are not at the same position in the order. On the pointer task the position balance holds over the two workers of a client, not inside one.
- The records hold commands, not their output. That `cat notes.md` failed in the root is inferred from the task files. The stored flag for "a command names the path" missed 6 Codex answers that read the file by `find` or a pattern; the counts above are from a read of each command.
- An unscored pilot of 28 calls checked the driver. Its counts were known before the hashes and showed that N1 can be lower; the predictions were written before the pilot and were not changed. An independent design review before the pilot added the 90 % level of rule 1, the split of rules 1 and 2, the AB level and the wording of rule 3, and the check for a review list in another folder.
- The hashes and their time are local files in an untracked folder. The hash time is 1 s before the first scored call.
- The order was rotated, not random; each text had each position equally often. Times are comparable inside this trial only.

## How to repeat

1. Use the task, clients and flags of the [trial with two rules files](2026-12-19-checklist-two-rules-files.md#how-to-repeat). Rule A is in `CONTRIBUTING.md`. Rule B is in `docs/notes.md` under the heading "Notes". `REVIEW.txt` does not exist at the start.
2. Pointer task: add the line "- More rules are in docs/notes.md." at the end of `CONTRIBUTING.md`.
3. Texts: the four lines above in line 1 of the shipped text. Add a random label to each. The pointer task does not run the bare-name text.
4. 24 blocks per client and task. Block n starts with the task without a pointer when n is even. One worker runs the odd blocks and one the even blocks. Rotate the order by the block number, with the reversal of the earlier trial. Never retry. No warm-up call.

Raw records: `.artifacts/subfolder/`. The protocol, driver, tasks, texts, analysis script and control log have hashes from before the first scored call. Claude Code 2.1.345 with `claude-opus-5-5`; Codex CLI 0.172.0, default model. An independent recomputation (`recompute.py`) derived A, B and AB again from the final files (no disagreement in 336 records) and reproduced the thirteen readings, the three rule verdicts and the time differences. A second check read the commands and the reply of each answer.
