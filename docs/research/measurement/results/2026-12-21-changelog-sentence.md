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

No `m_perf_bug` answer met the task's regression-test criterion: 0 of 12. This was not investigated.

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

### What failed

- **E56 time overrun.** The pilot was planned for 10 minutes and ran for 700 s. One Claude Code answer (`m_contract`, none) hit the 600 s limit. It is an error and is not scored.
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
- The `m_perf_bug` regression-test criterion was met in 0 of 12 answers (E56), 0 of 8 (E57) and 2 of 6 (E57c, 1 of 3 per arm). Not investigated.
- Entries for changes that need none (refactors, internal or docs-only changes) were not measured: the sentence may add needless entries.
- The rule says "a changelog": it was not tested with other names (`CHANGES`, `HISTORY`, release notes).
- The sentence is outside the managed block. An adopted project gets it in `harness/templates/AGENTS.md.in` and adds it to its own `AGENTS.md` by hand.
- The records are kept locally and are not tracked. I recounted each cell above from them.

## Decision

See R-347. Add the sentence to the default `template/AGENTS.md`. The owner decides.
