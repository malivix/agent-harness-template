# Does the revised checklist make a client answer slower?

Status: **Proposed**
Owner: agent
Date: 2026-12-16
Recheck: 2027-03-16

In the [earlier trial](2026-12-15-local-checks.md#where-did-the-added-time-go), response time rose by 869 ms per answer.
Eight answers per side could not separate a cost of the text from latency variation.

**Rule, set before the runs.** Pair the answers by client, task and block. Take new minus original
response time. Calculate the mean with a 95 % bootstrap interval (10,000 resamples, seed 1).

- Cost: the interval is above 0.
- No cost of the earlier size: the interval includes 0 and its upper bound is below 869 ms.
- Inconclusive: any other result.

Prediction: no cost of the earlier size. Saved differences had a standard deviation
of 950 to 1,670 ms. Thus 40 pairs detect about 740 ms. Ten pairs cannot.

## Result

[V: paired runs, Medium] Two tasks, two clients, 10 pairs each. All 80 calls answered.

| Pairs | n | Mean ms | 95 % interval | Median ms | New is slower |
| --- | ---: | ---: | ---: | ---: | ---: |
| All | 40 | −90 | −561 to 348 | −45 | 19 |
| Claude Code | 20 | −171 | −353 to 9 | −168 | 7 |
| Codex | 20 | −10 | −935 to 849 | 200 | 12 |
| One command covers all (complete groups) | 20 | 222 | −338 to 845 | 96 | 12 |
| Separate commands (shipping) | 20 | −403 | −1,103 to 195 | −228 | 7 |

**No cost of the earlier size.** The prediction held. The earlier rise was latency variation.
Only the first row is the test. The other rows describe the data.

| 40 answers per side | Original | New |
| --- | ---: | ---: |
| Verified repairs | 40 | 40 |
| Efficient repairs | 5 | 40 |
| Executor commands | 115 | 100 |
| Wrong versions detected, of 100 | 58 | 95 |
| Rows added, complete groups | 39 | 69 |
| Rows added, shipping (known failure) | 50 | 0 |
| Total response ms | 204,422 | 200,810 |

The 15 removed commands were duplicate test runs on complete groups: 0.75 per answer.
The shipping task ran three commands per answer on both sides.

## Where does the time go?

| Mean difference, new minus original | Claude Code | Codex |
| --- | ---: | ---: |
| Start to first content ms | −138 (−208 to −63) | −135 (−1,041 to 611) |
| Output tokens | −8 | −4 |
| Reasoning tokens | −4 | 0 |
| Input tokens | 19 | −1 |

- Claude Code reported reasoning tokens only on shipping: a mean of 124 with the original and 116 with the new text.
- Codex reported zero reasoning tokens in each call. It emits completed items only, so its first content is the final message.
- Process exit added 678 ms (Claude Code) and 526 ms (Codex) after the last event on both sides.
- Claude Code read 649 cached tokens in each call. Codex read 14,336 cached tokens in three original calls and in no new call. Those three calls were not faster (6,652 ms against 6,776 ms).

## Do slow commands change the result?

This is arithmetic. No slow command ran, because a client without tools cannot see command time.
The text removed 0.75 test commands per answer on complete groups. The upper bound of the response
difference there is 845 ms. Thus a test command slower than 1.2 s repays the largest cost that these data allow.
On shipping, no command was removed and no cost was found.

## Limits

- One macOS host, five minutes, low effort, no client tools, scripted edits, two tasks.
- A cost below about 350 ms per answer is not excluded.
- Codex response time varied most (standard deviation 2,049 ms for 20 differences).
- The Claude Code model was set to the model of the earlier trial. It is not the default of this client today.

## How to repeat

1. Use the two texts, the two task prompts, the executor and the scores of the [earlier trial](2026-12-15-local-checks.md#how-to-repeat).
2. Run Claude Code 2.1.345 with `--model claude-opus-5-5 --include-partial-messages` and Codex CLI 0.172.0
   (default model `gpt-6.3-astra`). Keep the other settings of the earlier trial.
3. Run one warm-up call per client, task and arm. Do not score it.
4. For each client and task, run 10 pairs in ABBA order. Start Codex with the original on complete groups
   and Claude Code with the new text. Reverse on shipping. Run the two clients at the same time, one call each.
5. Record a time for each stream event. Never retry. Remove the pair of a failed call.

Raw records: `.artifacts/cost/`. The protocol and the analysis script have hashes from before the scored calls.
