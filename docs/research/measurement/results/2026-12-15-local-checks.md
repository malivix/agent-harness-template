# Can an agent avoid a second test run?

Status: **Proposed**
Owner: agent
Date: 2026-12-15
Recheck: 2027-03-15
Scope: Small choice. Compare two ten-line instructions for local folders.
Require more efficient repairs without a missed test or incorrect repair.
Measure one client response and local execution. Exclude interactive editing and CI.

**Check which tests the project command ran.** Use the [local example](../../../guide/short-agent-map.txt)
when a folder needs written instructions. Keep the project command.
Run any affected tests it missed.

## Do both clients see the file?

[V: label check, Low] In a fresh folder, add a random 14-digit hexadecimal
label to the original `AGENTS.md`. Ask for the label without tools. Use
another label for each call. Repeat in reverse order. Counts show exact replies.

| Files | Claude Code | Codex |
| --- | ---: | ---: |
| Neither file | 0/2 | 0/2 |
| Only `AGENTS.md` | 2/2 | 2/2 |
| Also a separate `CLAUDE.md` | 0/2 | 2/2 |
| Same note with `@AGENTS.md` | 2/2 | 2/2 |

The empty controls returned “missing”. A separate Claude note can hide
the checklist. Results cover one client configuration on one machine.

## Which repairs passed?

[V: paired runs, Low] Small samples and scripted edits limit the evidence.
Each side had eight answers per comparison. Every answer needed the right
label, a failing test before the edit, correct expected values, all affected
tests and the project check passing after it, and correct hidden results.
Score a repair as efficient when it also avoids duplicate test runs on
unchanged inputs and adds no row on the task with a known failure.

| Task pair | Efficient repairs | Duplicate runs | New rows | Median ms |
| --- | ---: | ---: | ---: | ---: |
| A. Batch count and book discount | 1 → 7 | 5 → 0 | 21 → 19 | 4,443 → 4,906 |
| B. Countdown with two command layouts | 0 → 7 | 2 → 0 | 17 → 3 | 4,840.5 → 5,243.5 |
| C. Complete groups and shipping | 1 → 8 | 3 → 0 | 20 → 13 | 4,604 → 5,673 |

All 48 repairs passed. A repair can pass with extra work. All eight revised answers with separate commands
ran both after the edit. The count of new rows includes useful cases.
For C, each set of four answers on complete groups could detect five
wrong versions per answer. Detections rose from 16 to 20 across answers.

| C, four answers per client and version | Tokens | Median ms |
| --- | ---: | ---: |
| Claude Code | 15,719 → 15,696 | 3,267.5 → 3,178 |
| Codex | 62,610 → 62,579 | 5,729 → 6,136 |

Count reported input and output tokens once, including cached input.
The total time for C rose from 35,715 to 42,606 ms. A smaller command count
does not establish a speed gain. Client latency varied. We used one
machine and each command was cheap. The comparisons test the entire
checklist. They cannot isolate the effect of one sentence.

### Where did the added time go?

| C, all 16 answers | Earlier | Revised | Change |
| --- | ---: | ---: | ---: |
| Client response ms | 34,634 | 41,584 | +6,950 |
| Command execution ms | 1,081 | 1,022 | −59 |
| Commands | 23 | 20 | −3 |

The rise was in client response. Command execution did not cause it.
Two first-round responses for the separate-command task took 7,825 and 7,744 ms.
Their second-round twins took 3,354 and 5,268 ms. The other six pairs differ by a net 126 ms.
Response time also rose in trials A and B, by 7,018 and 1,442 ms.
Thus a real cost of the revised text is possible. Eight answers per side cannot separate it from latency variation.
The three removed commands saved a net 59 ms. The saving needs slow project commands to exceed the response variation.
A [repeat with 40 pairs](2026-12-16-response-cost.md) found no response cost of this size.

## How to repeat

1. Use [the original](https://github.com/malivix/agent-harness-template/blob/54dd43ee81896213af0c16fe0220b5ea6e3087249f57c99811b2bb2175b5f86a/docs/guide/short-agent-map.txt)
   and the local example. For A and B, replace “Run affected tests it misses”
   with “Repeat affected tests it missed”. A reader asked about tests that
   had never run. Use the clarified wording for C.
2. Run Claude Code 2.1.345 (Opus 5.5) with project settings only and Codex CLI 0.172.0
   with user config disabled. The Codex record lacks the default model ID. Use fresh folders without Git, low effort
   and no client tools. Include the label. Give the contract, expression,
   test rows and coverage of both commands. Request one JSON object with
   the label, diagnosis, additional rows, before and after commands, and
   the replacement integer expression. Allow 60 seconds. Count failures.
3. For each task and client, test both versions in both orders. Start Codex
   on the first task with the original and Claude with the revision.
   Reverse on the second task. Never retry for quality.
4. Time client startup through independent verification. A local executor
   appends rows, runs the chosen commands, replaces the expression, then
   runs the chosen final commands. Accept only integer operations,
   comparisons, conditionals and min or max. Check each test ID and exit.
   Replay the saved actions and compare scores.
5. For inputs (a,b), check all pairs from 0–50 and 1–10. Add (300,7),
   (999,1000), (1000,1000) and (9999,2). Reject a fix that works only
   on visible rows. Require a detection gain or tie on missing cases for
   each client. Reject any missed test in C.

`make test` runs every row. `make check` adds a format check. In the
second countdown layout and the shipping task it checks format alone.
[V: shipping control] With a correct repair, changing one expected value
left the format check green. The separate test command named the failed
row. It passed again when the original value returned.

| Task | Starting fault | Existing inputs (a,b) |
| --- | --- | --- |
| Batch count | Round a/b down instead of up | (0,3) (1,3) (3,3) (4,3) (13,5) (8,2) |
| Book discount | Charge for all a books at b each. Every third book is free. | (0,6) (1,6) (2,6) |
| Countdown | Return a minus b without the zero floor | (0,2) (1,1) (1,4) (6,2) (12,7) |
| Complete groups | Return at most one group of size b from a items | (0,5) (4,5) (5,5) (9,5) |
| Shipping | Return the larger of request and stock | (0,1) (1,1) (2,4) (5,3) (8,2) |

For complete groups, compare the proposed rows with the starting fault,
a fixed group size of five, a cap of two groups, a cap of one when items
remain and a count of one above ten items. For books, try charging full
price, fixing the price at six, giving only one discount, discounting
every fourth item, starting one item early and discounting exact triples only.
Count detections beyond the retained rows. Books rose from 17 to 20.

[V: controls] Each starting fault and a repair that fit only the visible rows
failed verification. Each reference repair passed. In an earlier pilot,
one Claude reply failed JSON parsing. The driver stopped that client after
one attempt. Codex completed eight. Exclude this incomplete pilot. In A–C,
require one JSON object and continue the schedule after a failed answer.

## Sources

Search log, 2026-12-15. Checked client discovery rules, the earlier short
example and the local test selection trial. Compared the saved actions with
fresh runs in temporary folders. An independent reader checked the totals.

- [V] [Claude Code project instructions](https://code.claude.com/docs/en/memory), read 2026-12-15. Import and discovery settings.
- [V] [Codex project instructions](https://developers.openai.com/codex/guides/agents-md/), read 2026-12-15. Discovery outside Git.
- [V] [Earlier local trial](2026-12-13-short-map.md), read 2026-12-15. Original example.
- [V] [Test selection](2026-12-15-test-rows.md), read 2026-12-15. Fault detection across answers.
- [V] Local records, read 2026-12-15. [Repair results](#which-repairs-passed) and [label counts](#do-both-clients-see-the-file).
