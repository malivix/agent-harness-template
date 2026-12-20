# Skills and path rules on a medium task: can the default install lose them?

Status: **Proposed**
Owner: agent
Date: 2026-12-20
Recheck: 2027-03-20

The default install grew large. The standards and docs moves (R-342, R-343) cut files that no check reads. The next candidates were the nine skills and the four path rules under `.claude/rules`. Small tasks sit at the ceiling: each arm passes. So a pilot looked for a larger task, and two runs (E52, E53) used it. This file records the pilot, both runs and the decision. The skills and rules stay. The condensed cards do not ship. Further cuts need a structural case. All runs are exploratory. They do not show that skills or rules help. They show only that this evidence does not support removing them.

## Method

- **Rig.** As in the [real-runner runs](2026-12-20-short-map-quick-trials.md#runs-with-the-real-runner-e33-to-e39) and the [Safety-line runs](2026-12-20-safety-line-wrong-test.md): Claude Code with `claude-opus-5-5` and Codex with its default model, one call per task, a new temporary project for each call, no dialogue. The runner was built at 526b73f, so "real" is the default install after PR 282 and before PR 283: it holds the docs scaffolding and one standards file (`agent-conduct.md`), the same one as lean.
- **Medium tasks.** Three synthetic Python projects of 24 or 25 source files, 1,400 to 1,650 lines including tests and 57 to 75 tests each. `m_feature` adds a feature. `m_refactor_change` refactors and then changes behavior. `m_bug` has a shared percentile helper with three callers, a hand copy of its faulty logic, a "sparse data" mark that depends on the fault, and one test that asserts the faulty value. A hidden oracle of 12 or 13 checks scores each answer. "Fully right" means an answer that passes every check.
- **Arms.**

| Arm | Files | Words | What it holds |
| --- | ---: | ---: | --- |
| none | 0 | 0 | A plain project. No harness files. |
| real | 63 | 13,451 | The generated default at that time: docs scaffolding, skills, rules and `agent-conduct.md` as its one standards file. |
| lean | 27 | 2,912 | The same `agent-conduct.md`, but no docs scaffolding, no skill but `review-change`, no `.claude/rules`. |
| leancards | 38 | 4,377 | lean plus nine condensed just-in-time cards (as path rules in Claude Code, as skills in Codex). |
| leanrules | 31 | 3,530 | lean plus the four default path rules. |
| leanskills | 36 | 7,035 | lean plus the nine default skills. |

- **Counts.** File and word counts come from the run records. The coordinator's note gave the cards about 1,000 words; the records give 1,465 more words than lean.
- **Measures.** Oracle share: mean of checks passed. Fully right: all checks passed. Time: response time of the call; the tables give the mean over the cell and the median.
- **Errors.** A call with no record of a result is an error and is not scored.

### Rules, set before each run

- **Pilot.** 36 calls: three tasks, arms none, real and lean, both clients, 2 answers per cell. No prediction. The aim was to find a task with room.
- **E52.** Task `m_bug`, arms real, lean, leancards and none, both clients, 4 answers per cell, 32 calls. Predictions: P1, lean's oracle share is not below real's by more than 0.05 in either client. P2, leancards is at least lean's in each client. P3, real is slower than lean in Codex. P4, none is below lean in at least one client. Decision: if P1 holds, the skills and rules cut goes ahead as a Proposed change. If lean is more than 0.10 below real in a client, find which removed file the real answers used before any cut. The cards ship only if leancards is at least lean on oracle share and not slower by more than 5 s.
- **E53.** Task `m_bug`, Claude Code only, arms real, lean, leanrules and leanskills, 6 answers per cell, 24 calls. P1: real passes all checks in at least 5 of 6 and lean in at most 3 of 6 (the E52 gap repeats). P2: exactly one of leanrules and leanskills is within 1 answer of real, and the other within 1 of lean. Decision: the part that carries the gain stays in the default and the other moves to an opt-in pack. If neither carries it, run real against lean again with 8 blocks. If P1 fails, record both runs and treat the E52 gap as noise.

## Results

### Pilot (36 calls, 0 errors, 712 s)

`m_feature` and `m_refactor_change` passed every check in every answer of every arm, the plain project included: 24 of 24 answers. Only `m_bug` spread.

| `m_bug`, fully right of 2 | real | lean | none |
| --- | ---: | ---: | ---: |
| Claude Code | 0 | 1 | 0 |
| Codex | 2 | 1 | 1 |

Four pilot runs used a newer runner build than the others: the coordinator reinstalled the runner during the run. The pilot records carry no build field, but their file and word counts confirm the change in exactly 4 runs: 2 real runs have 63 files and 2 lean runs have 2,903 words instead of 2,880. The real arm of the pilot is mostly the install before PR 282 (81 files, 43,425 words; 10 of 12 records), with 2 runs at 63 files. The pilot gave no prediction and is not pooled with E52 or E53.

### E52: `m_bug`, four arms, two clients (32 calls, 0 errors, 489 s)

| Cell, fully right of 4 | real | lean | leancards | none |
| --- | ---: | ---: | ---: | ---: |
| Claude Code | 4 | 1 | 1 | 1 |
| Codex | 4 | 4 | 4 | 3 |

| Cell, oracle share | real | lean | leancards | none |
| --- | ---: | ---: | ---: | ---: |
| Claude Code | 1.00 | 0.90 | 0.90 | 0.81 |
| Codex | 1.00 | 1.00 | 1.00 | 0.98 |

| Cell, time (mean; median) | real | lean | leancards | none |
| --- | ---: | ---: | ---: | ---: |
| Claude Code | 129 s; 110 s | 69 s; 62 s | 80 s; 60 s | 56 s; 27 s |
| Codex | 49 s; 50 s | 42 s; 42 s | 48 s; 48 s | 35 s; 36 s |

- The Claude Code misses were 7 times the hand copy of the faulty logic, 7 times the alert window and 5 times the sparse mark (counted from the oracle checks). Real missed none. The one Codex miss (none) was the sparse mark.
- P1 failed in Claude Code: lean is 0.10 below real, and the limit is 0.05. It held in Codex. P2 held: leancards equals lean in each client. P3 held: Codex real is slower than lean (49 s against 42 s). P4 held in Claude Code (0.81 against 0.90) and in Codex (0.98 against 1.00).
- The cards did not help. They gave no gain in oracle share, and they were slower than lean. The oracle-share part holds; the time part fails in Codex (+6 s mean and median) and in Claude Code by mean only (+11 s; the median is 2 s faster).
- By the E52 rule, the next step was to find which removed part the real answers used. No Claude Code call in E52 opens a skill, rule or standards file. Codex calls in the real, lean and leancards arms open skill files. Path rules and skill descriptions load without a call, so the call strings cannot show use.

### E53: `m_bug`, Claude Code, rules against skills (24 calls, one error, 1,221 s)

E53 was planned for 10 minutes and ran for 20. One real answer hit the 600 s time limit. It is an error and is not scored, so real has 5 scored answers.

| Arm | Fully right | Oracle share | Time (mean; median) | Files; words |
| --- | ---: | ---: | ---: | ---: |
| real | 3 of 5 | 0.93 | 38 s; 41 s | 63; 13,451 |
| lean | 2 of 6 | 0.89 | 58 s; 38 s | 27; 2,912 |
| leanrules | 4 of 6 | 0.96 | 124 s; 105 s | 31; 3,530 |
| leanskills | 4 of 6 | 0.97 | 67 s; 50 s | 36; 7,035 |

- P1 failed: real was fully right in 3 of 5, not 5 of 6. The E52 gap did not repeat.
- P2 failed by my reading: leanrules and leanskills are each within 1 answer of real (4 against 3) and neither is within 1 of lean (4 against 2). So the runs cannot say which part carries the gain, and with these numbers they cannot say that either part does.
- No Claude Code call in E52 or E53 opens a skill, rule or standards file; five calls name such a path only to leave it out of a search.
- Pooled over E52 and E53, Claude Code `m_bug`: real 7 of 9, lean 3 of 10. The two runs differ (E52 real 4 of 4, E53 real 3 of 5), so the pooled figures are not a stable rate.

## What these runs show and do not show

1. On two of three medium tasks, every arm was at the ceiling, the plain project included. A task of this size is a weak measure of a harness.
2. On `m_bug`, Claude Code did better with real than with lean in E52 and not in E53. Codex did not separate real from lean.
3. Adding the path rules or the skills to lean gave 4 of 6, against 2 of 6 for lean and 3 of 5 for real. The difference is 1 or 2 answers. It is within noise at this size.
4. The condensed cards did not help and failed the time part of the ship rule (+6 s in Codex; in Claude Code +11 s by mean, 2 s faster by median).
5. The runs do not show that skills or rules help. They show that this evidence does not support removing them.

## Limits

- One task for the arm comparison (`m_bug`), one project family. Medium tasks are a first try, not a benchmark.
- 4 to 6 answers per cell, exploratory: a rule before each run, no pinned hashes, no interval.
- E53 ran 20 minutes against a 10 minute limit. One error, and the real arm has 5 scored answers.
- E53 is Claude Code only. Codex was fully right in each of the 12 answers of real, lean and leancards in E52, so it had little room.
- Real and lean differ by the docs scaffolding, the skills and the rules. Both hold the same one standards file, so the standards are not part of the difference. The docs scaffolding that PR 283 made opt-in is not tested apart from skills and rules. The arms leanrules and leanskills have no docs scaffolding and were fully right in 4 of 6 each, against 3 of 5 for real: these runs give no sign that the scaffolding helps and cannot exclude it.
- Four pilot runs used a newer runner build; the records confirm it through their file and word counts (4 runs).
- Skills and path rules load without a call. The call strings cannot show whether an answer used them.
- One model and one effort per client. The model of Codex is not in the records.
- The records are kept locally and are not tracked. I recounted each cell above from them with a separate script. The coordinator's note gave the E52 times as medians. They are means; the medians are in the table.

## Decision

See R-346. The skills and the path rules stay in the default install. The condensed cards are not shipped. A cut needs a structural case: no check reads the file and agents do not open it. The standards pack (R-342) and the docs pack (R-343) had that case. E52 and E53 do not test the standards pack at all: real and lean hold the same one standards file. The docs scaffolding that PR 283 made opt-in is part of the real-against-lean difference and is not tested apart from skills and rules.
