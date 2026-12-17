# Does the revised checklist help when the client edits files and runs slow tests?

Status: **Proposed**
Owner: agent
Date: 2026-12-17
Recheck: 2027-03-17

The [earlier trials](2026-12-16-response-cost.md) used clients without tools and a scripted executor.
Here each client edits the files and runs the commands. Each run of the test rows takes 3 s.

**Rule, set before the runs.** Pair the answers by client, task and block. Take new minus original.
Calculate the mean with a 95 % bootstrap interval (10,000 resamples, seed 1) for end-to-end time and for row runs.

- Lower: the interval is below 0. Higher: it is above 0. If not, no difference is detected.
- Quality gate: verified repairs with the new text must not fall by 2 or more. If they do, the new text fails.

Prediction: the gate holds, row runs fall, time does not rise, efficient repairs rise.

## Result

[V: paired runs, Medium] Two tasks, two clients, 10 pairs each. All 80 calls ended without a client error.

**The new text failed the gate.** Verified repairs fell from 40 to 38. Two predictions of four failed.

| 40 answers per side | Original | New |
| --- | ---: | ---: |
| Verified repairs | 40 | 38 |
| Correct final expression | 40 | 40 |
| Failing run before the edit | 40 | 38 |
| Passing row run and format check on the final files | 40 | 39 |
| Efficient repairs | 20 | 37 |
| Row runs | 80 | 82 |
| Duplicate row runs | 0 | 0 |
| Rows added, complete groups | 38 | 52 |
| Rows added, shipping (known failure) | 21 | 2 |
| Wrong versions detected, of 100 | 74 | 100 |
| Total time ms | 686,389 | 668,726 |

| Pairs | n | Time, mean ms | 95 % interval | Row runs, mean | 95 % interval |
| --- | ---: | ---: | ---: | ---: | ---: |
| All | 40 | −442 | −964 to 93 | 0.05 | −0.10 to 0.20 |
| Complete groups | 20 | 154 | −615 to 959 | 0.25 | 0.05 to 0.45 |
| Shipping | 20 | −1,037 | −1,657 to −430 | −0.15 | −0.40 to 0.00 |

Only the first row and the gate are the test. No time difference is detected; these data detect about 760 ms.
No difference in row runs is detected; these data detect about 0.22 runs per answer.

## What happened?

- **The two failures.** Both are Claude Code on shipping with the new text. The final expression was correct.
  In both, the project log shows no failing run before the edit. In one, it shows no row run at all,
  and the report said that all rows pass. The record does not hold the commands of the client,
  so a check outside the project commands is possible.
- **The gate is a fixed rule, not a significance test.** Two of 10 against none of 10 can occur by chance.
- **No duplicate runs on either side.** In the trial without tools, the original text gave 15 duplicate runs
  in 20 answers on complete groups. With tools it gave none. The saving did not recur.
- **More runs on complete groups.** In 5 of 20 answers the new text ran a passing baseline before it added a row. Each costs 3 s.
- **Fewer rows for a known failure.** On shipping the new text added 2 rows; the original added 21.
  Efficient repairs rose for this reason only. The original text asks for a regression test, so this rise was almost certain.
- **Better rows from Codex.** On complete groups, detected wrong versions rose from 24 to 50 of 50. Claude Code detected 50 of 50 on both sides.
- **Less client time.** Time without command time fell by 592 ms (−1,023 to −148). Output tokens fell by 67 (Claude Code) and 18 (Codex) per answer.

## Conclusion

With tools, the measured benefit of the new text is smaller than the earlier trials showed.
It no longer saves test runs. It adds fewer needless rows, and Codex adds better rows.
It can also lose the failing run before the edit when the failure is already known.

By the rule, the new text fails. The owner decides whether the shipped example changes (R-315).
Recommendation: keep it. The [second trial](#does-one-changed-line-restore-the-failing-run) found no further miss and no gain from a changed line.

## Does one changed line restore the failing run?

The candidate replaces “Confirm the failure.” with “Run the failing test before the edit.” Nothing else changes.

**Rule, set before the runs.** Difference = candidate minus shipped text, with the same pairs and intervals.

- Adopt: each candidate answer is verified, the shipped text has an unverified answer, and neither time nor row runs is higher.
- Reject: the candidate has more unverified answers, or time or row runs is higher.
- If not: no evidence for a change. Keep the shipped text.

Prediction: each candidate answer is verified. The shipped text misses the failing run in 1 to 5 answers,
all from Claude Code on shipping. Time and row runs do not rise.

[V: paired runs, Medium] 50 pairs: 10 per client and task, and 10 more for Claude Code on shipping. No client error.

| 50 answers per side | Shipped | Candidate |
| --- | ---: | ---: |
| Verified repairs | 50 | 50 |
| Failing run before the edit | 50 | 50 |
| Efficient repairs | 49 | 50 |
| Row runs | 109 | 116 |
| Total time ms | 874,339 | 877,104 |

| Pairs | n | Time, mean ms | 95 % interval | Row runs, mean | 95 % interval |
| --- | ---: | ---: | ---: | ---: | ---: |
| All | 50 | 55 | −653 to 731 | 0.14 | 0.00 to 0.30 |
| Claude Code, complete groups | 10 | 1,741 | 738 to 2,698 | 0.60 | 0.30 to 0.90 |

**No evidence for a change. Keep the shipped text.** The prediction failed: the shipped text missed no failing run.

- The two earlier misses did not recur in 20 more answers from the same client and task. Across both trials the shipped text has 2 unverified repairs in 90.
- The candidate has a cost on one cell. With it, Claude Code ran a passing baseline before it added a row in 10 of 10 answers
  on complete groups. With the shipped text it did so in 4 of 10. Each baseline costs 3 s. Only the row for all pairs is the test. The other row is one of four cells, selected after the runs.
- The lower bound for row runs is exactly 0 (9 pairs higher, 3 lower). The result is close to a reject.
- The second trial did not include the original text. The gate result of the first trial stays.
- This trial recorded each client command. No unverified answer occurred, so the cause of the two earlier misses stays unknown.

## Limits

- One macOS host, 15 minutes per trial, low effort, two small tasks, one 3 s command.
- The first trial recorded tool names, not tool commands.
- **Codex read instructions from outside the project.** In 27 of 40 scored answers of the second trial (15 candidate, 12 shipped),
  it opened a user-level skill for bug diagnosis that asks for a failing test first. Its failing runs cannot be attributed to either text.
  The flag that ignores user configuration does not stop this. The first trial has no command record, so the same is unknown there.
  Claude Code read only its project folder.
- The Claude Code model was set to the model of the earlier trials. It is not the default of this client today.
- Codex ran the format check before the last row run in each shipping answer with the new text. The order does not change a score.

## How to repeat

1. Use the two texts and the two tasks of the [first trial](2026-12-15-local-checks.md#how-to-repeat). Give the issue and the role of each file.
   Do not name the commands; put their coverage in Makefile comments.
2. Let the project script write each run to a log: mode, exit code and a hash of both data files. Add a 3 s wait to each run of the rows.
3. Run Claude Code 2.1.345 with `--model claude-opus-5-5`, tools `Bash,Read,Edit,Write,Glob,Grep` and permission mode `dontAsk`.
   Run Codex CLI 0.172.0 with `--sandbox workspace-write`. Use low effort, fresh folders without Git and a 240 s limit.
4. Run one warm-up call per client, task and arm, then 10 pairs in ABBA order. Run the two clients at the same time, one call each. Never retry.
5. Score from the final files and the log. Verified needs: each starting row kept, each row correct, a correct expression on the
   hidden inputs, a failing run on the starting expression, a passing row run and format check on the final files,
   and an unchanged project script.
   A duplicate is a row run on files identical to an earlier row run. Efficient is verified, without a duplicate, and without an added row on shipping.

Raw records: `.artifacts/tooltrial/` and `.artifacts/tooltrial2/`. In each, the protocol, driver and analysis script have hashes from before the first scored call.
One pilot call per client ran before the first protocol was written.
