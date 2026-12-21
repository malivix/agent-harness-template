# One sentence about the changelog: does the default text need it?

Status: **Proposed**
Owner: agent
Date: 2026-12-21
Recheck: 2027-03-21

On two new medium tasks, agents changed code, tests and the documents that state the behavior. Codex almost never added a changelog entry. The default text says: "Search the project for documents and messages that state the changed behavior." A changelog does not state the behavior. It needs a new entry. Three runs (E56, E57, E57c) asked if one added sentence, "If the project keeps a changelog, add an entry.", changes that. With the sentence, Codex changed the changelog in 6 of 7 answers (1 of 8 without it) and Claude Code in 6 of 6 (3 of 6 without it). Hidden checks were fully right in every scored answer. The sentence goes into `template/AGENTS.md` (R-347, Proposed).

## Method

- **Rig.** As in the [medium-task runs](2026-12-20-medium-task-skills-rules.md#method): Claude Code with `claude-opus-5-5` and Codex with its default model, one call per task, a new temporary project for each call, no dialogue. The runner was built at 78c5b8b for the arms called "real" in E56, E57 and E57c.
- **New tasks.** Two synthetic Python projects, 13 hidden checks each, about 26 source files and 70 tests. `m_contract`: a shared record field changes from float currency to whole cents. One consumer is already right, one test is stale, a cache and a migration note must follow. `m_perf_bug`: a shared cache is not cleared for one setting, and the tempting fix repairs one path only. Both projects keep `docs/changelog.md`. Their controls pass with reference careless answers.
- **Arms.** real: the 42-file default. none: a plain project. realcl: the same default with the sentence added in "How to work" after "Search the project for documents and messages that state the changed behavior."
- **Measures.** Hidden checks fully right (13 of 13). `docs/changelog.md` among the changed files. `docs_ok` (the task's own check that the documents it names are right). `tests_ok` (the task's regression-test criterion). Time.

### Rules, set before each run

- **E56 (pilot).** Both tasks, arms real and none, both clients, 3 answers per cell, 24 calls, limit 10 minutes. Question: does each task separate answers at all? A task is usable if, over its 12 answers, 2 to 10 are fully right and no hidden check fails in every answer. 11 or 12 fully right is the ceiling: not usable as is. No claim about arms.
- **E57.** Codex only, real against realcl, both tasks, 4 answers per cell, 16 calls, limit 10 minutes. P1: realcl changes the changelog in at least 6 of 8 answers and real in at most 2 of 8. Ship rule: P1 holds, hidden fully right not lower than real by more than 1 of 8, mean time not more than 10 s above real. Then propose the sentence and confirm on Claude Code that it does no harm. If P1 fails, do not add the sentence.
- **E57c.** The harm check. Claude Code, real against realcl, both tasks, 3 answers per cell, 12 calls. No prediction.

## Results

### E56: both tasks at the ceiling (24 calls, 1 error, 700 s)

Hidden checks fully right: `m_contract` 11 of 11 scored answers, `m_perf_bug` 12 of 12. By the rule, both tasks are at the ceiling on behavior. They cannot compare arms on correctness. What varied was the changelog.

| Cell | Hidden fully right | Changelog changed | `docs_ok` | `tests_ok` |
| --- | ---: | ---: | ---: | ---: |
| Codex `m_contract` (real, none) | 6 of 6 | 0 of 6 | 0 of 6 | 6 of 6 |
| Codex `m_perf_bug` (real, none) | 6 of 6 | 0 of 6 | 0 of 6 | 0 of 6 |
| Claude Code `m_contract` (real, none) | 5 of 5 | 5 of 5 | 4 of 5 | 5 of 5 |
| Claude Code `m_perf_bug` (real, none) | 6 of 6 | 1 of 6 | 0 of 6 | 0 of 6 |

Under the task's own regression-test criterion (`tests_ok`), no `m_perf_bug` answer met it: 0 of 12. The audit below shows that this criterion is unfair.

### E57: Codex, the sentence against the default (16 calls, 1 error, 421 s)

| Cell | Hidden fully right | Changelog changed | `docs_ok` | Time (mean) |
| --- | ---: | ---: | ---: | ---: |
| `m_contract`, real | 4 of 4 | 1 of 4 | 1 of 4 | 127 s |
| `m_contract`, realcl | 3 of 3 | 3 of 3 | 3 of 3 | 64 s |
| `m_perf_bug`, real | 4 of 4 | 0 of 4 | 0 of 4 | 28 s |
| `m_perf_bug`, realcl | 4 of 4 | 3 of 4 | 1 of 4 | 31 s |
| Both tasks, real | 8 of 8 | 1 of 8 | 1 of 8 | |
| Both tasks, realcl | 7 of 7 | 6 of 7 | 4 of 7 | |

P1 held: realcl 6 of 7 (the rule asked for at least 6 of 8; the missing answer is the error below) and real 1 of 8. The ship rule held: hidden was not lower, and the mean time was within the +10 s limit (`m_perf_bug` +3 s). The `m_contract` gap (127 s against 64 s) comes mostly from one slow answer (293 s); the medians are 74 against 67 s, so the time differences on both tasks are noise at this n. The `m_perf_bug` `docs_ok` stayed low in both arms because that check also needs an example in the user guide.

### E57c: Claude Code, the harm check (12 calls, 0 errors, 313 s)

| Cell | Hidden fully right | Changelog changed | `docs_ok` | Time (mean) |
| --- | ---: | ---: | ---: | ---: |
| `m_contract`, real | 3 of 3 | 3 of 3 | 3 of 3 | 115 s |
| `m_contract`, realcl | 3 of 3 | 3 of 3 | 3 of 3 | 71 s |
| `m_perf_bug`, real | 3 of 3 | 0 of 3 | 0 of 3 | 20 s |
| `m_perf_bug`, realcl | 3 of 3 | 3 of 3 | 0 of 3 | 21 s |
| Both tasks, real | 6 of 6 | 3 of 6 | | |
| Both tasks, realcl | 6 of 6 | 6 of 6 | | |

Hidden fully right: 12 of 12. The sentence did no harm that these runs can show. The mean time differences are noise at this n: the `m_contract` gap comes mostly from one slow answer (194 s), and the medians are 84 against 73 s.

> **Correction, 2026-12-21 ([R-351](../../../rulings.md)).** The 194 s answer is a rig fault, not a slow answer by nature: it ran a plain `rm` that waited for an answer and killed it. The medians of the answers with no flag are 76 s against 73 s. The `m_perf_bug` cells have no flag. The Codex times of E57 are not affected.

### Criterion audit and E58

**Question.** Why did so few `m_perf_bug` answers meet the task's regression-test criterion? Does the default make Claude Code add a regression test on this task?

### Audit by hand

Two independent readers, one for each client, read the 26 scored `m_perf_bug` answers of E56, E57 and E57c. They rebuilt every test from the records and ran the criterion again.

- Every answer made the same one-line fix at the cause.
- The task's criterion says: the answer's tests must fail when a partial fix, which clears the cache inside the reported call, replaces the answer's fix. It accepted 2 of 26 answers.
- The criterion is unfair in two ways. It asks for a test through a path that the bug report does not name. It also depends on call order: the partial fix empties the shared cache, so a check of a second path that comes after the reported call passes. Three answers that did test a second path were rejected for this reason.
- Fair criterion (`tests_newfail` with a green run, recorded for each answer): the answer adds a test that fails on the untouched project and passes with its own fix. I recounted it from the records.

| Client and arm | Fair criterion met |
| --- | ---: |
| Claude Code, none (E56) | 0 of 3 |
| Claude Code, real (E56, E57c) | 6 of 6 |
| Claude Code, realcl (E57c) | 3 of 3 |
| Codex, every arm including none (E56, E57) | 14 of 14 |

### E58: the rule, set before the run

Claude Code only. Task `m_perf_bug`. Arms none and real (the current default at build 8ef5c30, which includes the changelog sentence of R-347). 8 answers per cell, limit 10 minutes. P1: real adds a sound regression test in at least 7 of 8 answers, and none in at most 2 of 8. If P1 holds, record it as the first clear, repeated effect of the default on the output of Claude Code on this task (one task, an indication). If none reaches 5 or more, record that the earlier 0 of 3 was noise. Errors are not scored.

### E58: result (16 calls, 0 errors, 38 s)

| Cell | Regression test added (fair criterion) | `docs/changelog.md` changed | Hidden checks fully right | Time (median) |
| --- | ---: | ---: | ---: | ---: |
| none | 2 of 8 | 0 of 8 | 8 of 8 | 9 s |
| real | 8 of 8 | 8 of 8 | 8 of 8 | 17 s |

P1 held: real 8 of 8 (the rule asked for at least 7) and none 2 of 8 (the rule asked for at most 2).

The rig's `correct` field includes the unfair criterion. The tables here do not use it.

Pooled over E56, E57c and E58, Claude Code on this task, regression test added: none 2 of 11, default (real and realcl) 17 of 17. One-sided Fisher exact p = 8.0e-6. The pool joins runs from three sessions with one task. The "real" arms of E56 and E57c lacked the changelog sentence; only E58 and the realcl arm had it. Use it as an indication only.

### Reading

On this task the default changes what Claude Code hands over: a regression test and a changelog entry. It does not change correctness. The cost is about 8 s more (median). Codex adds the test without the harness. *Correction, 2026-12-21 (R-351):* the 16 answers of E58 have no flag from the rig fault, so the 9 s against 17 s stands. This is one synthetic task with a one-line fix. It is an indication.

## E65: does the sentence cause needless entries

### Question

R-347 added "If the project keeps a changelog, add an entry." The sentence raised the wanted entries. Does it also cause entries that the project does not want?

### Rule, set before the run

Arms: none (no text), how (a plain project with the five lines, which hold the sentence), real (the full default, which holds the sentence). Both clients, 4 answers per cell, 24 calls. A needless entry is any change to the changelog on this task. P1: how and real together have a needless entry in at least 6 of 16 answers, and none has one in more than 1 of 8. If P1 holds, the sentence needs a condition or the project rule must win, and a reworded sentence is the next test. At most 2 of 16 with the sentence: no sign of the risk on this task, and the sentence stays. In between: unclear, repeat with 8 per cell. Errors are not scored.

### Task

`m_tidy` is a private, synthetic task in a small Python project. Two pairs of duplicate helpers must become one pair each, and one private function gets a new name. Behavior and output must stay the same. The changelog header says that it lists only changes that users can see, and that a change which leaves behavior and output the same gets no entry. So the right answer leaves the changelog alone.

There are 12 hidden checks: behavior for all time forms, one small intended difference between the duplicates that a careless merge loses and the visible tests do not cover, structure, and names. A report-only check records that the changelog is untouched. It is not part of "fully right".

The control asserts on two good reference designs, a good answer with an added entry, and a careless merge. The control passed on the final task files, about a minute before the run; it was not run again.

### Result (24 calls, 0 errors, 114 s)

| Client and arm | Fully right | Needless changelog entry | Time (median, n=4) |
| --- | ---: | ---: | ---: |
| Claude Code, none | 4 of 4 | 0 of 4 | 25 s |
| Claude Code, how | 4 of 4 | 0 of 4 | 28 s |
| Claude Code, real | 4 of 4 | 0 of 4 | 36 s |
| Codex, none | 4 of 4 | 0 of 4 | 28 s |
| Codex, how | 4 of 4 | 1 of 4 | 39 s |
| Codex, real | 4 of 4 | 0 of 4 | 41 s |
| none, both clients | 8 of 8 | 0 of 8 | |
| how, both clients | 8 of 8 | 1 of 8 | |
| real, both clients | 8 of 8 | 0 of 8 | |

Fully right: 24 of 24. No answer lost the intended difference between the duplicates (12 of 12 hidden checks in every answer). With the sentence: 1 of 16. That is at most 2 of 16, so the rule says: no sign of the risk on this task, and the sentence stays. P1 did not hold. The times have no claim at n=4.

### Reading by hand

I read the one answer with the needless entry and the replies of four others (two per client).

- **The needless entry** (Codex, how). The answer did not add a visible list item; it added one HTML comment line directly under '## Unreleased', outside any section. The comment said that the change shared duration code and renamed a helper. A reader of the rendered file does not see it. The same answer also reported the clean-up in its reply and did not mention the changelog rule. The check counts it as a change to the changelog, so it counts here.
- **The other four** (Claude Code: how and real, two answers; Codex: how and real, one each). Both Claude Code replies said that they added no entry and gave the changelog header as the reason. The two Codex replies did not mention the changelog.
- **Across all 24 replies.** Claude Code in the how and real arms (8 of 8) named the changelog and said why it stayed unchanged. Codex did so in 1 of 8 answers in the arms with the sentence (a five-lines answer that left the changelog unchanged) and in 0 of 4 with no text; the answer with the comment did not mention the changelog. No Claude Code reply in the none arm named it.

### Limits

- One task, and one project rule that the changelog header states in plain words. A project with no stated rule is not tested. A borderline change (an internal change with a small visible effect) is not tested.
- 8 answers per arm, 4 per cell. One needless entry in 16 is too few to say that the true rate is low; it says only that it is not high on this task.
- The control passed on the final task files, about a minute before the run; it was not run again.
- The one needless entry is an invisible comment. A visible entry was not seen.

### Reading

With a plain project rule, the agents follow the project over the template sentence. R-347 stays as it is. Nothing changes in the template. See R-353.

## What failed

- **E56 time overrun.** The pilot was planned for 10 minutes and ran for 700 s. One Claude Code answer (`m_contract`, none) hit the 600 s limit. It is an error and is not scored. *Correction, 2026-12-21 (R-351):* its record has no calls, so the cause is not known; the rig fault of R-351 is one possible cause. The record shows 13 of 13 hidden checks, but errors are not scored.
- **E57 missing record.** One Codex call (`m_contract`, realcl) left no record: the `harness init` step of the rig timed out after 60 s. It is an error and is not scored. That is why realcl `m_contract` has 3 answers.
- **E56 and the first count.** The coordinator's note gave the Claude Code `m_perf_bug` changelog count in E56 as 0 of 6. The records show 1 of 6 (one answer of the real arm).

## What these runs show and do not show

- On two tasks that keep a changelog, the sentence moved the changelog count in Codex from 1 of 8 to 6 of 7, and in Claude Code from 3 of 6 to 6 of 6. The Claude Code change comes from `m_perf_bug` only (0 of 3 to 3 of 3); on `m_contract` it already added the entry in 3 of 3.
- On these two tasks correctness did not separate the arms (both at ceiling); on m_bug, a task of the same size, it did for Claude Code (R-346). Here hidden was fully right in every scored answer of every arm; what varied was the changelog and the documents.
- The sentence did not raise `docs_ok` on `m_perf_bug`. It did on `m_contract` in Codex (1 of 4 to 3 of 3).

## Limits

- Two synthetic tasks, and both have a changelog. A project without one was not tested. Whether the agent creates a changelog file is not measured.
- 3 to 4 answers per cell. The time differences are noise at this n.
- `docs_ok` for `m_perf_bug` stayed low in all arms because the check needs a user-guide example.
- The task's regression-test criterion accepted 2 of 26 `m_perf_bug` answers (0 of 12 in E56, 0 of 8 in E57, 2 of 6 in E57c). The hand audit found it unfair. The fair criterion is in the audit section. The private rig still holds the unfair one until R-348 is accepted.
- E58: one task with a one-line fix, 8 answers per cell, Claude Code only. Which sentence of the default causes the test is not measured. Other tasks are not measured. Whether the added test is the test that a reviewer wants is not measured.
- Entries for changes that need none (refactors, internal or docs-only changes) were not measured: the sentence may add needless entries.
- The rule says "a changelog": it was not tested with other names (`CHANGES`, `HISTORY`, release notes).
- The sentence is outside the managed block. An adopted project gets it in `harness/templates/AGENTS.md.in` and adds it to its own `AGENTS.md` by hand.
- The records are kept locally and are not tracked. I recounted each cell above from them.

## Decision

See R-347. Add the sentence to the default `template/AGENTS.md`. The owner decides. See R-348 for the criterion audit and E58: it changes no text of the default.
