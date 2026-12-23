# Skills and path rules on a medium task: can the default install lose them?

Status: **Proposed**
Owner: agent
Date: 2026-12-20
Recheck: 2027-03-20

> **Correction, 2026-12-23.** Every Claude Code run here started with `--disable-slash-commands` and without the Skill and Agent tools. The Claude Code arms with and without skills therefore do not test the skills. See the [findings](../../findings.md).

The default install grew large. The standards and docs moves (R-342, R-343) cut files that no check reads. The next candidates were the nine skills and the four path rules under `.claude/rules`. Small tasks sit at the ceiling: each arm passes. So a pilot looked for a larger task, and two runs (E52, E53) used it. Two later runs (E54, E55) tested the default after the docs cut. This file records the pilot, the four runs and the decision. The skills and rules stay. The condensed cards do not ship. Further cuts need a structural case. All runs are exploratory. They do not show that skills or rules help. They show only that this evidence does not support removing them.

## Method

- **Rig.** As in the [real-runner runs](2026-12-20-short-map-quick-trials.md#runs-with-the-real-runner-e33-to-e39) and the [Safety-line runs](2026-12-20-safety-line-wrong-test.md): Claude Code with `claude-opus-5-5` and Codex with its default model, one call per task, a new temporary project for each call, no dialogue. The runner was built at 526b73f (E52, E53; E54 and E55 used 78c5b8b, see their section), so "real" is the default install after PR 282 and before PR 283: it holds the docs scaffolding and one standards file (`agent-conduct.md`), the same one as lean, at E52 and E53.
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

> **Correction, 2026-12-21 ([R-351](../../../rulings.md)).** The Claude Code times in this table are suspect. A rig fault (the shell of the machine that runs the rig aliases `rm` to `rm -i`, so a plain `rm` waited for an answer) hit 6 of 16 Claude Code answers here: real 2 of 4, leancards 2 of 4, lean 1 of 4, none 1 of 4. The medians of the unflagged answers are real 48 s, lean 40 s, leancards 41 s, none 26 s. The gaps in the Claude Code row, and the "+11 s by mean" of the cards, are not evidence about the arms. The Codex row is not affected. The oracle shares and fully-right counts stand. See the section "E63, E64 and a rig fault" in the [five-lines document](2026-12-21-five-lines.md).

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

> **Correction, 2026-12-21 ([R-351](../../../rulings.md)).** The E53 time column is suspect for the same reason. 6 of 24 answers are flagged, 3 of 6 in leanrules (unflagged median 39 s against 105 s for all). The time-limit error of the real arm has no recorded calls, so its cause is not known. The counts stand; real has 5 scored answers.

### E54 and E55: the default after the docs cut (16 calls each)

**Question.** PRs 283 to 288 made the default install smaller: no docs scaffolding, no trailer rule, four fast steps. Does it still do `m_bug` as well as the 63-file default of E52 and E53? If Claude Code does worse, does the docs scaffolding explain it?

**Build and arms.** Runner build 78c5b8b. The default install is 42 files; the run records count 39 harness files and 7,695 words in the project. In E55 the arm `realdocs` is the default plus the docs pack (`harness init --packs docs`): 63 harness files and 13,600 words in the records. Same rig, task and oracle as above.

**Rules, written before each run.**

- E54: real and none, both clients, 4 answers per cell, limit 10 minutes. Alarm: real fully right in at most 1 of 4 in Claude Code, or at most 2 of 4 in Codex, is a sign of a regression from the cut. Then run a larger comparison before any further cut. Otherwise: no sign of a regression, and no claim that the cut is harmless.
- E55: Claude Code only, real against realdocs, 8 answers per cell, one process, interleaved blocks. P1 (the cut hurt): realdocs is fully right in at least 3 more answers than real. If the cells differ by 2 or fewer, there is no sign that the scaffolding matters on this task, and the E52 and E54 results are noise of this task at small n. Errors are not scored.

**E54: 16 calls, 1 error, 629 s.**

| Cell | Fully right | Oracle share | Time (mean; median) | Files |
| --- | ---: | ---: | ---: | ---: |
| Claude Code, real | 1 of 3 | 0.89 | 37 s; 39 s | 39 |
| Claude Code, none | 1 of 4 | 0.90 | 25 s; 25 s | 0 |
| Codex, real | 4 of 4 | 1.00 | 43 s; 42 s | 39 |
| Codex, none | 4 of 4 | 1.00 | 36 s; 37 s | 0 |

The alarm fired: Claude Code real was fully right in 1 of 3 scored answers. The fourth Claude Code real answer hit the 600 s limit. It is an error and is not scored.

**E55: 16 calls, 0 errors, 208 s.**

| Arm | Fully right | Oracle share | Time (mean; median) | Files; words |
| --- | ---: | ---: | ---: | ---: |
| real | 3 of 8 | 0.90 | 86 s; 53 s | 39; 7,695 |
| realdocs | 4 of 8 | 0.94 | 69 s; 40 s | 63; 13,600 |

P1 did not hold: the difference is 1 answer, and the rule asked for 3. By the rule, there is no sign that the scaffolding matters on this task. The run cannot exclude a small effect.

> **Correction, 2026-12-21 ([R-351](../../../rulings.md)).** The E54 and E55 times are partly suspect. E54 has no flagged scored answer; its time-limit error has no recorded calls. In E55, 3 of 8 real and 1 of 8 realdocs answers are flagged; the unflagged medians are 39 s and 37 s, so the 53 s against 40 s gap is not evidence. The counts stand.

**What failed.**

- **No rig control before E54.** The rig has a control that runs before each experiment. The coordinator piped it through `tail`, which hid its failing exit status, and E54 ran on. The control failed because of one stale expectation: it required that the default holds more than five paths that the lean arm removes. After PRs 282 and 283 the default holds two: the path rules and the skills. The expectation now says "at least two". The control then passed (158 s) before E55. A diff of the scoring script against its last saved copy shows two changes and no scoring change: the arm option `docs` (it installs the docs pack for `realdocs`) and the corrected expectation. So E54 and E55 score answers in the same way. E54 itself ran without a passing control.
- **Time overrun.** E54 was planned for 10 minutes and ran for 629 s, 10 minutes 29 s. The one error above caused it.

**Pooled, Claude Code, `m_bug`, fully right.** The runs differ in hour and in build.

| Arm | Runs | Fully right |
| --- | --- | ---: |
| 42-file default (real, build 78c5b8b) | E54, E55 | 4 of 11 |
| Default with the scaffolding (63 files) | E52, E53 (build 526b73f), E55 (7 of 9 and 4 of 8) | 11 of 17 |
| No harness | E52, E54 | 2 of 8 |

One-sided Fisher exact test, scaffolded default higher than the 42-file default: p = 0.14. It is not significant. The same test for the 42-file default against no harness: p = 0.49. The pooling mixes runs from different hours and builds. E55 is the only run that compares the two defaults in one process on one build, and there the cells are 3 and 4 of 8.

**Reading.**

- The 4 of 4 of E52 was at the top of this task's range. The scaffolding effect, if one exists, is smaller than this task can show at 8 per cell.
- For Claude Code on this task, the default is only weakly above no harness (4 of 11 against 2 of 8). I make no claim from it.
- Codex was fully right in every scored answer, with and without files. It had no room.
- The E54 alarm (a sign by its rule) was not confirmed by E55: realdocs 4 of 8 against real 3 of 8, so by the E55 rule no sign that the scaffolding matters on this task. This does not show that the scaffolding does nothing, and it does not show that the cut is safe. One task, small n: an indication only.
- The decision of R-343 stands. E55 is the first direct test of R-346's "not tested apart" line.

## What these runs show and do not show

1. On two of three medium tasks, every arm was at the ceiling, the plain project included. A task of this size is a weak measure of a harness.
2. On `m_bug`, Claude Code did better with real than with lean in E52 and not in E53. Codex did not separate real from lean.
3. Adding the path rules or the skills to lean gave 4 of 6, against 2 of 6 for lean and 3 of 5 for real. The difference is 1 or 2 answers. It is within noise at this size.
4. The condensed cards did not help and failed the time part of the ship rule (+6 s in Codex; in Claude Code +11 s by mean, 2 s faster by median).
   - Correction, 2026-12-21 (R-351): the Claude Code time part is void. The rig fault hit 3 of 8 answers of the leancards and lean cells. The Codex part (+6 s) is not affected. The cards still do not ship, because they gave no gain in oracle share.
5. The runs do not show that skills or rules help. They show that this evidence does not support removing them.
6. The E54 alarm (a sign by its rule) was not confirmed by E55: realdocs 4 of 8 against real 3 of 8, so by the E55 rule no sign that the scaffolding matters on this task. E54 and E55 did not test it well. The E54 alarm fired once, the control had not passed before E54, and 8 answers per cell cannot show a small effect.

## Limits

- One task for the arm comparison (`m_bug`), one project family. Medium tasks are a first try, not a benchmark.
- 4 to 6 answers per cell, exploratory: a rule before each run, no pinned hashes, no interval.
- E53 ran 20 minutes against a 10 minute limit. One error, and the real arm has 5 scored answers.
- E53 is Claude Code only. Codex was fully right in each of the 12 answers of real, lean and leancards in E52, so it had little room.
- Real and lean differ by the docs scaffolding, the skills and the rules. Both hold the same one standards file, so the standards are not part of the difference. The docs scaffolding that PR 283 made opt-in is not tested apart from skills and rules in E52 and E53; E55 tests it directly (3 of 8 without, 4 of 8 with). The arms leanrules and leanskills have no docs scaffolding and were fully right in 4 of 6 each, against 3 of 5 for real: these runs give no sign that the scaffolding helps and cannot exclude it.
- E54 and E55 ran on build 78c5b8b, E52 and E53 on 526b73f. The pooled counts mix both builds and different hours.
- E54 ran without a passing rig control, and it overran its 10 minute limit. E55 ran after the control passed.
- E55 is Claude Code only, one task, 8 answers per cell. The pooled Fisher p of 0.14 is not significant, and a small scaffolding effect is not excluded.
- Four pilot runs used a newer runner build; the records confirm it through their file and word counts (4 runs).
- Skills and path rules load without a call. The call strings cannot show whether an answer used them.
- One model and one effort per client. The model of Codex is not in the records.
- The records are kept locally and are not tracked. I recounted each cell above from them with a separate script. The coordinator's note gave the E52 times as medians. They are means; the medians are in the table.

## Decision

See R-346. The skills and the path rules stay in the default install. The condensed cards are not shipped. A cut needs a structural case: no check reads the file and agents do not open it. The standards pack (R-342) and the docs pack (R-343) had that case. E52 and E53 do not test the standards pack at all: real and lean hold the same one standards file. The docs scaffolding that PR 283 made opt-in is part of the real-against-lean difference and is not tested apart from skills and rules.

E54 and E55 add a first direct test of the docs scaffolding: the 42-file default fully right in 3 of 8 against 4 of 8 with the docs pack, Claude Code, one task. That is no sign that the scaffolding matters on this task. It does not exclude a small effect, and it does not show the scaffolding useless. The decision of R-343 (opt-in) stands, still **Proposed**.
