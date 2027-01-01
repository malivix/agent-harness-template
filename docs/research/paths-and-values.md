# Which questions about paths and values helped?

**Start with the change in possible paths.** Readers found a reason
to act on 14 of 21 increases they reviewed. A new combination of
decisions can suggest a missing test. The count alone cannot show
that a particular combination is possible or that a test reached it.

**Check who writes shared data.** Readers found 19 of 52 questions
useful. The others added little. A reviewer needs to know whether
different calls can affect one another.

**Treat a question about a loop with caution.** All 21 selected
questions about loop bounds were judged wrong. Many pointed to
ordinary iteration over a finite collection. The optional check now
recognizes more collection operations and fixed steps. A channel can
keep supplying values, so the name of an iterator method alone gives
little assurance. The revised check matched two sets of six synthetic
examples on Linux and Apple silicon. The readers have not judged the
revised results on another sample of real changes.

The [guide](../guide/paths.md) explains how to interpret the reports.

## What the readers saw

Two agent reviewers independently judged 200 distinct findings in 39
projects. They agreed on 188 before a third reader resolved the other
12. Cohen’s κ was 0.89. Each reader saw a different order with the
project identities and other grades hidden. A useful finding gave
the reader a reason to check, fix or document something. A correct
observation with little practical value was unhelpful.

The readers saw excerpts. In one case they thought the function had
no new decision. The full change showed a new conditional beyond
the excerpt. In another case the loop text stayed the same but its
enclosing class changed. We kept the original grades. The judgments
reflect what the readers could see. They do not establish the rate
of defects or justify raising a check’s confidence.

We drew 125 changes from each of 40 public histories, ten projects per
language. We compared each change with its first parent. We also set
aside eight separate changes per project with at least 90 days of
follow-up and no identified repair to the changed lines. That screen
can miss repairs. We read 4,994 main changes and all 320 comparison
changes. We kept all six failed attempts. We did not execute sampled
projects. The checks that need recorded tests or compiler warnings
had no such evidence in this study.

We selected only findings marked as worse, removed repeated keys
within each check and project, and rotated through projects in a
fixed random order. The shared data question had first use, then
the other checks took turns. Each check could contribute at most 60
findings. This selection favors variety over frequency.

## How did the readers judge each check?

The ranges are 95% Wilson intervals for the shares in each table.
They are descriptive. Findings from one project can be related.
A dash under κ means the grades had no variation.

| Check | Judged | Useful | Unhelpful | Wrong | Disagreements | κ |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Number of paths | 21 | 14 (45.4–82.8%) | 7 (17.2–54.6%) | 0 (0.0–15.5%) | 0 | 1.00 |
| Writes to shared data | 52 | 19 (24.8–50.1%) | 33 (49.9–75.2%) | 0 (0.0–6.9%) | 1 | 0.96 |
| Parameter roles | 21 | 2 (2.7–28.9%) | 19 (71.1–97.3%) | 0 (0.0–15.5%) | 1 | 0.77 |
| Links from writes to reads | 18 | 3 (5.8–39.2%) | 15 (60.8–94.2%) | 0 (0.0–17.6%) | 2 | 0.68 |
| Remaining branches | 21 | 9 (24.5–63.5%) | 11 (32.4–71.7%) | 1 (0.8–22.7%) | 5 | 0.59 |
| Crossing jumps | 2 | 2 (34.2–100.0%) | 0 (0.0–65.8%) | 0 (0.0–65.8%) | 0 | — |
| Live variables and gaps | 21 | 1 (0.8–22.7%) | 20 (77.3–99.2%) | 0 (0.0–15.5%) | 3 | 0.00 |
| Loop bounds | 21 | 0 (0.0–15.5%) | 0 (0.0–15.5%) | 21 (84.5–100.0%) | 0 | — |
| Values entering blocks | 19 | 4 (8.5–43.3%) | 15 (56.7–91.5%) | 0 (0.0–16.8%) | 0 | 1.00 |
| Forwarded parameters | 4 | 2 (15.0–85.0%) | 2 (15.0–85.0%) | 0 (0.0–49.0%) | 0 | 1.00 |

## How often did a check flag a change?

Each fraction counts changes with at least one flag among the changes
the check could assess. A change can have many findings. The five
checkout failures and one incomplete history are outside these columns.
A dash means no answer was available.

| Check | Main changes | Comparison changes | Unknown in main sample | Inapplicable in main sample |
| --- | ---: | ---: | ---: | ---: |
| Number of paths | 500 / 3,105 (14.9–17.4%) | 13 / 147 (5.2–14.5%) | 82 | 1,807 |
| Writes to shared data | 25 / 2,142 (0.8–1.7%) | 0 / 107 (0.0–3.5%) | 317 | 2,535 |
| Parameter roles | 11 / 1,641 (0.4–1.2%) | 0 / 68 (0.0–5.3%) | 3,352 | 1 |
| Links from writes to reads | 16 / 2,490 (0.4–1.0%) | 0 / 104 (0.0–3.6%) | 2,503 | 1 |
| Remaining branches | 503 / 3,102 (15.0–17.6%) | 19 / 147 (8.4–19.3%) | 85 | 1,807 |
| Crossing jumps | 2 / 3,747 (0.0–0.2%) | 0 / 208 (0.0–1.8%) | 1,246 | 1 |
| Live variables and gaps | 209 / 2,240 (8.2–10.6%) | 4 / 114 (1.4–8.7%) | 2,753 | 1 |
| Lock warnings | — | — | 4,994 | 0 |
| Loop bounds | 338 / 2,575 (11.9–14.5%) | 7 / 169 (2.0–8.3%) | 2,418 | 1 |
| Branches that control calls | 0 / 1,352 (0.0–0.3%) | 0 / 41 (0.0–8.6%) | 3,641 | 1 |
| Values entering blocks | 15 / 2,490 (0.4–1.0%) | 0 / 104 (0.0–3.6%) | 2,503 | 1 |
| Repeated checks | 0 / 1,224 (0.0–0.3%) | 0 / 56 (0.0–6.4%) | 3,072 | 698 |
| Shared work across outputs | 0 / 796 (0.0–0.5%) | 0 / 28 (0.0–12.1%) | 4,197 | 1 |
| Forwarded parameters | 3 / 377 (0.3–2.3%) | 0 / 19 (0.0–16.8%) | 3,332 | 1,285 |
