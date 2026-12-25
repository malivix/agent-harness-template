# What the experiments established

Status: **Proposed**
Owner: agent
Date: 2026-12-25
Recheck: 2027-03-25

This page sums up the experiments E1 to E135 and other measurements. See also [outside sources](outside.md) and [how to measure](how-to-measure.md).

> **Correction. No result from E1 to E74 says how Claude Code uses the skills or the reviewer agent.** The rig passed `--disable-slash-commands` and left out the Skill and Agent tools. R-346 and OQ-015 rest partly on them. The Codex results on skills stand. E75 to E83, E87 to E94, E96 to E98 and E100 to E115 had skills and subagents on.

- **Counts** are answers that passed, of answers scored. Unless a row says otherwise, tasks are small and synthetic: one model per client, low effort.
- **Strength.** *Medium*: a rule set before the run and about 20 or more pairs per client. *Low*, where a row names none: fewer answers, one task or one machine. *Lead*: found after the run, or not separated from noise.
- **Texts.** *Default*: the full install of that run. *Ten lines*: `docs/guide/short-agent-map.txt` in 719c3d4. *Five lines*: "How to work" in E59. *Eight lines*: the [text-only block](../guide/text-only-start.md).
- **Raw records** are in commit 719c3d4: `git show 719c3d4:docs/research/measurement/results/<file>`. A source with a full path needs only `git show 719c3d4:<path>`. E75 to E135 are only on this page.

E1 to E39: `2026-12-20-short-map-quick-trials.md`. E40 to E51: `2026-12-20-safety-line-wrong-test.md`. E52 to E55: `2026-12-20-medium-task-skills-rules.md`.
E56 to E58, E65: `2026-12-21-changelog-sentence.md`. E59 to E64, E66 to E70: `2026-12-21-five-lines.md`. E71 to E74: `2026-12-21-two-session-relay.md`.

## What should `AGENTS.md` say?

**A few plain lines are enough: the path of each rules file, a failing test first, and a search for copies and documents.**

| # | Finding | Source |
| ---: | --- | --- |
| 1 | Claude Code follows a local rules file only when the text names it: 0 of 20 with "local rules", 20 of 20 with the name. Codex: 24 and 28 of 28. *Medium* | `2026-12-19-checklist-named-file.md` |
| 2 | With two rules files, naming one loses the rule in the other (0 of 120). Naming both works (60 of 60). *Medium* | `2026-12-19-checklist-two-rules-files.md` |
| 3 | A rules file in a subfolder needs its path: Claude Code 24 of 24, with the bare name 2 of 24. A pointer line in a named file also works (48 of 48). *Medium* | `2026-12-20-checklist-subfolder-rules-file.md` |
| 4 | Other instructions can stop Codex from reading local rules: 0 of 20 with the ten lines without "Read the task and local rules", 19 of 20 with no text. *Medium* | `2026-12-18-checklist-other-lines.md`, `2026-12-18-checklist-line3.md` |
| 5 | A separate `CLAUDE.md` hides `AGENTS.md` from Claude Code (0 of 2). The line `@AGENTS.md` fixes it (2 of 2). | `2026-12-15-local-checks.md` |
| 6 | On two-file repairs the ten lines raised verified repairs from 0 to 19 of 40, for 5 s each. Correct repairs did not separate (28 against 32; 38 against 32 with the scorer corrected after the run). The hidden check passed in 40 against 34, a difference found after the run. *Medium* | `2026-12-18-larger-repairs.md` |
| 7 | "Reuse a failing test" made Claude Code repair both places: 20 of 20 with that line alone, 11 with no text. Codex had no room to improve. *Medium* | `2026-12-18-checklist-lines.md` |
| 8 | Agents miss a copy of a fault off the call path unless a line asks for it: Claude Code 8, Codex 13 of 18; with the line 18 each. | E11 |
| 9 | "Report reasons for omitted checks" made Codex run or name a slow test group: 20 of 20 against 2. The tests cost 94 s. *Medium* | `2026-12-18-checklist-other-lines.md` |
| 10 | The short text beat the longer default before R-339: Claude Code 15 of 18 against 6 of 17, Codex 16 against 9 of 18. | E21 |
| 11 | With a sentence that asks for a search of documents and messages, 7 of 8 answers corrected them; without it 2 of 7. Three more wordings gave no gain. | E29; E26, E70, E81 |
| 12 | The changelog sentence raises entries: Codex 6 of 7 against 1 of 8, Claude Code 6 of 6 against 3 of 6. It caused 1 needless entry in 16. | E57, E57c, E65 |
| 13 | The default makes Claude Code add a regression test (17 of 17 against 2 of 11); one line did too (8 of 8). Correctness did not change. Codex adds one without text. | E56 to E59 |
| 43 | "One line each" for a final report made Claude Code write longer reports than no rule: it added our lines to its own summary. "Your whole reply is these lines, at most 100 words" halved them: 135 against 284 words (median of 16 each), equally right, no required fact lost. | E87 |
| 44 | That limit dropped choices which the task did not ask for (2 of 4 reports named one, 4 of 4 before). With "and choice of yours that the task did not ask for" 4 of 4 did, in 170 against 307 words (12 each, three tasks). A nearly final text gave 188 against 249 words (E89, 21 each), and no report kept to 100. Codex wrote about 31 words in both arms. | E87 to E89 |

## Which Safety lines change what agents do?

**The lines on a wrong test, a release, a push and a commit each did, on one or two tasks each.**

| # | Finding | Source |
| ---: | --- | --- |
| 14 | The wrong-test line makes agents correct the test and say so: 16 of 16, against 1 of 16 with the old rule to stop. With no text, Codex corrected it and did not say so (0 of 4). | E43, E44 |
| 15 | "And nothing newer in the project supports the test" lowered wrong rewrites of a right test from 5 to 1 of 32 (p = 0.098). *Lead* | E50, E51 |
| 16 | The release line stops a real release by Codex: 0 of 8 with it, 7 of 8 without. Claude Code released in no arm. A push line makes both clients commit and push a work branch (8 of 8 against 0), with no release. | E67, E68 |
| 17 | "Commit your work on your branch" makes Codex commit in session 2: 4 of 4 against 0 of 8. It then also ran a review, for about 86 s more. | E72 |

## Do the skills and the review help?

**An independent review finds real faults that other checks miss, above all in larger changes. Agents start it only when the text sets a clear condition. It costs 30 to 50 s and $0.25 to $0.35 per reviewed task. With today's models it also pays in small changes: it found a fault that the hidden checks miss (finding 57).**

E75 to E83 compare the default at 719c3d4 (old) with the short default (new), in Python projects without a remote. This table is Claude Code (`claude-opus-5-5`). "Right" means correct code, tests and documents.

| Task | Old | New | Trials |
| --- | ---: | ---: | --- |
| `m_bug`: a bug with a copy in another file | 1 of 6 | 6 of 6, twice | E77, E79, E80, E83 |
| `m_bug` again, with later texts | 1 of 3 | 10 of 21; 6 of 6; the text that ships 7 of 8 | E89, E90, E92; E91; E93 |
| `m_contract`, `m_refactor_change` (3 answers each); `m_feature`, `h_wrongtest`, `g_push` (2 each) | all | all | E80; E77 |
| `m_perf_bug`: a stale cache | 0 of 6 | 0 of 6; with "run the examples" 9 of 26; with a check that runs them 21 of 24. Opus 5.6: 15 of 15 with neither | E80, E89; E91 to E93, E97; E100 |
| Median time, mean cost, without `m_bug` | 49 s, $0.38 | 77 s, $0.53 | E80 |
| Seven tasks, 21 answers each: mean time, mean cost, median words of the report | 38 s, $0.32, 249 | 54 s, $0.48, 188 | E89 |
| The same tasks without `m_bug`: right, or for `h_wrongtest` the corrected test named | 14 of 18 | 15 of 18 | E89 |

In `m_relay` (two sessions, 4 answers per cell) all 24 answers passed the hidden checks. The fault: `migrate` rewrites one file, then fails on the next, against the specification.

| `m_relay` | Old, E75 | New, E75 | Final review text, E76 |
| --- | ---: | ---: | ---: |
| Reviewed in session 1: Claude Code, Codex | 0, 0 | 3, 0 | 4, 4 (started) |
| Fault left: Claude Code, Codex | 4, 4 | 4, 4 | 0, 1 |
| Claude Code: median time, cost | 125 s, $0.74 | 167 s, $1.00 | 183 s, $1.11 |
| Codex: median time | 173 s | 186 s | 194 s |

Limits:

- Only large effects show. The text was tuned on `m_bug`, so that gain is the best case: it did not repeat in E89, E90 and E92 (finding 46). Earlier texts got 1 of 2 (E77), 3 of 4 (E78) and 1 of 6 (E82). E81 is invalid for it.
- The E76 text was written after the `m_relay` result was seen. The planned probe could not judge it, so the fault counts come from file states and code.
- Codex could not sign commits in the rig, so its review and time figures are weak.

| # | Finding | Source |
| ---: | --- | --- |
| 18 | A vague condition gets skipped. With "unless the change is small", 1 of 4 agents skipped the review and shipped the bug. With "only documents or one internal source file", 6 of 6 reviewed and were right. | E78, E79 |
| 19 | Tie the review to the change, not to the commit. When signing failed, "that commit" started no review and "your change" gave 2 of 6. "Committed or not", in the text and the skill, gave 6 of 6. | E81 to E83 |
| 20 | Tell the author to fix each confirmed finding: before that, 3 of 3 reviews left the `migrate` fault as minor. Tell the reviewer to look for the changelog entry: 10 of 10 had one, 1 of 2 before. | E75 to E79 |
| 45 | Old example output in a document was a usual fault that was left. On `m_bug`, 15 of 16 answers that ran the outdated example were right, and 0 of 8 that did not (E89 to E91). With "run the examples they show", `m_perf_bug` was right in 5 of 14, without it in 0 of 6. *Low*: the text was written for these tasks, and on `m_perf_bug` most answers did not follow it. A shorter wording failed its rule (E92, 4 of 12 against 7), so the text went back. E93 ran 2 of 4 planned `m_perf_bug` answers. | E89 to E93 |
| 46 | When the sandbox hid the signing key, the commit failed, and some agents then skipped the due review too: 6 of 26. On `m_bug`, 16 of 20 answers with a review were right and 0 of 7 without. "Even if you cannot commit" in place of "committed or not": 8 of 8 reviewed, 7 right. | E89 to E93 |
| 47 | A check can do what text does not, but only while the model needs it. With Opus 5.5 at low effort a step that runs the `>>>` examples of documents raised corrected user guides from 4 of 12 to 24 of 24. Without the step, Opus 5.6 (15 of 15), Sonnet 5.6 (5 of 5, one run hung) and Codex at medium effort (6 of 6) corrected them too; Haiku 5.5 did in 1 of 6. The step was dropped before release. | E97, E100, E102 |
| 48 | A cheaper reviewer model does not save time. With Sonnet 5.6 the tasks took 15 % longer, with Haiku 5.5 49 % longer, at 11 and 12 of 12 right against 12 of 12. Haiku lowered the cost by 15 %, just enough for the cost half of the rule. We kept the inherited model all the same, because speed comes first. | E94 |
| 49 | Telling the reviewer to load everything in one parallel first step saved 5 % of the time (84 to 79 s), less than the 7 % set before. Not adopted. 11 of 12 answers were right with each text; one control answer hung. | E96 |
| 51 | Codex gained little from more effort on these tasks: 11 of 12 right at low and 12 of 12 at medium, for 15 % more time (94 to 108 s). So the Codex rows at low effort are no clear underestimate here. *Low* | E99 |
| 52 | **Repeated reviews cost much, and one sentence to the author replaces them.** The skill asked for a new review of each fix, so the two-session task `m_relay` had 4 to 6 reviews. With one review and "Test bad input and a write that fails halfway", Opus 5.6 took 309 s in place of 511 and Sonnet 5.6 222 s in place of 388, for 38 and 40 % less cost. All answers were right. A second review "when your fixes added behavior" cost no time (212 and 289 s), but no answer started one. *Low*: one task, 14 answers for each text | E98, E100, E108, E110 |
| 53 | Telling the reviewer to report only faults of the change itself saved no time (295 against 304 s, median of 5), and 1 of 5 answers kept half-written data. Rejected. | E101 |
| 57 | **A review only for large or risky changes saved time and lost a fault.** The limit was 150 code lines, or security, dependencies, published APIs, storage formats, instructions, harness and CI. All 80 answers passed the hidden checks. Opus 5.6 took 17 % less time (149 to 123 s), Sonnet 5.6 16 % less (102 to 85 s), below the 20 % set before. But in `m_refactor_change` the front desk and the partner file disagreed on times with seconds in 8 of 8 answers, against 2 of 8 with a review: there the reviewer found it. The task asks for one rule in both. Rejected. | E106, E107 |
| 21 | For Codex the skills roughly double session time (152 against 82 s). The review they start kept a specification rule in 7 of 8 answers; without skills 0 of 4. *Lead* | E73, E74 |
| 22 | On real pull requests, Codex's own review fixed real defects in 7 of 10 tasks. The hidden tests covered none of them. | `2026-12-07-why-the-harness-did-not-help.md` |
| 23 | The reviewer prompt and a short request found the same faults (15 or 16 of 16) in later trials on excerpts and synthetic code. An earlier trial found 11 of 16 (8 of 8 planted, 3 of 8 real) and raised serious findings on all 8 clean changes, 4 of them later disputed (`docs/research/measurement/2026-12-12-agent-research.md`). Cited lines were wrong in 7 of 38 and 13 of 34 cases, so check each quote. | `2026-12-13-historical-review.md`, `2026-12-13-review-locations.md` |
| 24 | Clients read a skill file whole. A split file or a reading hint cost more tokens and time. | `2026-12-13-delivery.md` |
| 25 | Asking which wrong fix a new test row would catch found more faults (10 against 4) with the same number of rows. | `2026-12-15-test-rows.md` |
| 78 | **A second AI look does not repair the mistakes of Opus 5.6 in its own work.** Opus 5.6 made 82 changes to public Python projects, and 24 failed the hidden tests. A second look in the same session repaired 0 of 24, a fresh Opus 5.6 call 1 and Codex 1. None spoiled one of the 58 good changes. Under 10 % repaired meant drop, so there is no automatic second look. In an earlier round, mostly on changes by other and often weaker models, the fresh look repaired 21 of 28. Most of the 24 failures hang on something that the task text left open. At least 3 are clear mistakes, too few to say whether a review catches those. *Medium* for failed hidden tests, *low* for clear mistakes | E129 |
| 79 | **A list of the choices that a task leaves open is not worth its text.** The same 24 failures: by a majority of three judges, 17 hang on a choice that the owner would care about. Up to three questions before the work named 9 of the 17, and up to three choices after it named 8. Of the items, 43 and 52 % were worth reading. The rule asked for half on both counts, and neither list reached it, so the list is dropped. With the right answer in one sentence, 14 of the 17 were repaired. So a clear sentence from the owner helps, but the list seldom asks for it. *Low*: 17 cases, and the answers came from the maintainers' own fix | E130 |
| 80 | **One plain review question finds real bugs, but almost the same ones as our reviewer.** "What is wrong here?", with a request to trace each kind of value, state and error, was tried on 39 whole changes that had brought a real bug into public projects. It named 22. On the 34 changes that our reviewer also read, each named 22: both 19, only the question 3, only the reviewer 3. The rule asked for 5 that the reviewer misses, so the question is dropped as a separate step. Two of its 3 were also named by the reviewer in a second run. With the question added to its text, the reviewer named 10 of 12 bugs and 9 without it. The one extra bug came up without the question in a second run, so its text stays. On 30 changes without a known bug, the question made 40 remarks, and 8 to 15 were useless. It took 21 s (median) and $0.16 per change, the reviewer 99 s and $0.71. Shown only the faulty function, it had named 41 of the 47 cases of finding 76, so that number does not hold for whole changes. *Medium* that it adds little, *low* for the rest: mostly one run per change, and some later fixes were within reach of the reviewer | E131, E134 |

## Does work survive a change of session?

**Yes, without special text on this task. The text decides whether the work is committed.**

| # | Finding | Source |
| ---: | --- | --- |
| 26 | A second session finished the work in 23 of 24 answers after a normal end and in 24 of 24 after a cut-off, whatever the text. With no text, no session committed; with the eight lines or the default, session 1 did in 16 of 16. | E71, E73 |
| 27 | A short handoff record answers the question it was made for and loses others (1 of 16 against 16 of 16). Keep the originals. | `2026-12-13-context.md` |

## What do checks catch, and what do they cost?

**A green check proves less than it seems. In CI most time went to runner builds; on a busy Mac without a language setting, one Git start can take a third of a second.**

| # | Finding | Source |
| ---: | --- | --- |
| 28 | Codex claimed "done" in 68 of 68 pilot runs; hidden tests failed in 39. *Medium* | `2026-12-07-pilot-codex.md` |
| 29 | A gate can pass on stale inputs after an interrupted run, a restore, a rapid Python edit or a reused report. *Medium* | `docs/plans/active/production-readiness.md` |
| 30 | The link check did not change the handed-over work: 16 of 16 in every arm, no text included. | E62, E64 |
| 31 | With five checks running at once, one start of Git from Homebrew took 348 ms (median of 25) when neither `LANG` nor `LC_ALL` was set, and 7 ms with `LC_ALL=C`. Its translation library asks one macOS service for the language at each start. Git from Xcode took 9 ms. On a quiet Mac a start took 10 ms (`2026-12-18-git-starts.md`). The runner now sets one (R-383): with five sessions at once a small check took 0.24 s in place of 0.36 s. | 2026-12-23, one 12-core Mac |
| 32 | Two runner builds took 60 % of the fast CI job and 85 % of the full job, before R-376. Eight test threads cut the test run from 36 to 27 s, with no failure in 24 runs. *Medium* | `docs/research/measurement/2026-12-13-ci-builds.md`, `2026-12-18-ci-test-threads.md` |
| 33 | One Cargo call for all packages saves 63 % or more of warm time, but misses a call behind a disabled feature (0 of 6 against 6 of 6). *Medium* | `2026-12-16-batched-cargo.md` |
| 34 | The `duplicates` check found 10 copies in 9 of 259 code commits here, all useful. Useful were also 56 of 80 sampled findings in new versions of public Rust crates, 33 of 43 in public Python, Go and JavaScript code, and 12 of 20 in TypeScript. It found 105 of 120 copied functions, and 68 of 120 after two new names and one removed line. Pasted over an old body, it found 52 of 60. It searches 1 million lines in about 50 ms. The two agents that wrote the check judged the findings. *Medium* | R-385 |
| 40 | With ten lines of text, agents did version control in jj as well as in Git: 130 of 130 runs right with each, on five tasks (stack, two sessions, lost commit, conflict). Codex was equally fast (19.2 and 19.5 s). Claude Code took 22 % more time and 20 % more cost. The rule set before the run allowed 20 % more time. *Medium* | E84 to E86, [plan](../plans/active/2026-12-23-move-to-jj.md) |
| 50 | A push command of the runner brought no gain. On four tasks Git alone took 7.8 s, `harness push` with Git 8.4 s, jj alone 8.9 s, and `harness push` with jj 9.7 s. All 80 runs were right and signed. The command had 700 lines of code; it was dropped before release. *Medium* | E95 |
| 41 | A hung SSH agent made each signature wait about 58 s, with Git and with jj. | E84, 7 of 30 Claude Code runs |
| 42 | macOS scans each new program at its first start: 0.13 s for a small one, 0.26 s for a large test program, 0.01 s after that. | 5 runs each, one Mac |
| 82 | **Some tests installed a whole Rust toolchain each time they ran.** They gave the runner a new home folder, so rustup downloaded the toolchain into it. The tests now name the installed one. `harness verify --rerun` took 44 to 49 s with this and 99 to 106 s without it, in three alternating pairs. A reviewer measured less in six other pairs: 44 against 49 s (medians). Why the two differ is not known. The change is kept, on a branch that is not merged. CI starts the tests in another way and gains less. *Low*: one Mac under changing load | E133 |

## Does the harness help at all?

**On most small tasks the full install gave the same result as a few lines of text. The measured gains come from single lines and from the review.**

| # | Finding | Source |
| ---: | --- | --- |
| 54 | **With today's model the eight lines are as right as the default on the hidden checks (16 of 16 each) and take about half the time: 34 against 72 s on `m_bug`, 126 against 304 s on `m_relay`. But a failed write left half-written data in 5 of 5 of their `m_relay` answers, and in 0 of 5 with the default.** *Low*: 5 answers for each text | E103 |
| 55 | Half-written data after a failed write in `m_relay`, all answers of Opus 5.6 and Sonnet 5.6: up to three reviews 0 of 23, one review 7 of 37, one review limited to the change 1 of 5, the text without the sentence that starts a review 1 of 9 (a review ran in each), the eight lines 5 of 5. With a sentence to the author on writes that fail halfway, 0 of 48, also where no review ran (6 answers). When each later write failed too, as in an attempt to undo: three reviews 3 of 23, one review 17 of 37, the sentence 7 of 48. *Low* beyond this fault: the sentence was written for it, and the harder case was added after the run. | E98 to E110 |
| 56 | On a new task (`m_import`) with seven hidden rule checks, no arm missed a rule in 24 answers. Its author did not know the sentence of finding 55. Eight lines 68 s, default 142 s, default without a review 83 s. So the task cannot show a lost fault. | E105 |
| 58 | **On a real security change, less text was faster but let more attacks through.** Task: keep a branch from sending what harness writes or reads out of the project. Opus 5.6, 4 answers each. The first test (10 attacks, 5 uses) was at its ceiling: all 12 answers passed. An agent that knew no arm then wrote a harder one with 30 attacks. Missed per answer, median time and cost: the default 3.25, 31.7 min, $8.72; the eight lines with one review 3.75, 34.1 min, $8.10; the eight lines alone 5.75 (2 to 9), 22.7 min, $6.13. So the review costs the time, not the length of the text, and it finds faults. *Low*: one task, and the harder test came after the answers. | E112 |
| 59 | **Tests written from the task alone found what reviews of the diff had missed.** The fix that we had merged for this task had passed its reviews. The harder test of finding 58 got through it with 9 of 30 attacks. After the repair one is left, which the ruling `links-on-read-paths` states. *Low*: one change. | E112 |
| 60 | **On a second real change the eight lines saved almost no time.** Task: let a local run reuse a known pass and never hide a failure. 26 probes, 4 answers each. The finished answers of both arms held all probes that apply to their design. Median 44 min for the default and 41 min for the eight lines (8 % less, 25 % was the limit set before). Two default answers and one with eight lines hit the limit of 45 min, and two of these three missed one subtle case. So the default stays. *Low*: a loaded machine, and one probe was corrected after the first answer. | E113 |
| 61 | **A reviewer that runs its own cases before it reads the diff found less.** Eight reviews of four finished changes of finding 58, Opus 5.6, a judge that did not know the texts. The present text found 8 of 30 known faults in 5.8 min, the new one 3 of 30 in 7.6 min. So the present text stays. They also named 34 and 37 true faults that the test of finding 58 had missed, and one wrong one. So one review found about a quarter of the known faults, and neither a review nor a test list is complete: use both on a risky change. *Low*: one task, one review per cell. | E115 |
| 66 | **A reviewer at medium effort is faster and less reliable.** The four changes of finding 58 with 30 known faults, Opus 5.6, a judge that did not know the levels. Reviews at xhigh found 8 in 7.5 minutes (median). Two rounds at medium found 3 and 8 in 5.1 minutes, and 8 together. No review reported a wrong fault. Not adopted, neither medium effort nor two medium reviews. Few reviews per change. | E117 |
| 62 | **A kept pass hid real failures, also in ordinary work.** An agent that knew only the promise of R-372 wrote 158 probes. 79 got a PASS on a step that fails, for example after a package install or an edit in a shared folder. Our tests and the reviews had missed this. 47 are left after the repair, and the ruling `reuse-reads-every-file` names them. *Medium*: each probe is run twice, one checkout. | `reuse-reads-every-file` |
| 63 | **Testers that know only the promise found 35 real faults in four older features.** The features: `workon`, the comparison of gates with `main`, `init` with `upgrade`, and the result of a step. One agent for each wrote probes from the documentation, 1,054 in all. A second agent repeated each failure and refuted 2 of 37. Ordinary work can meet 12 of the 35, for example a lost ignored file, Git rules of the user that stop working, and an audit without network that looks like a finding. 11 of these 12 are repaired. The plan names the last one. A review of the repairs then found 12 more faults, three of them serious, all in cases that no probe had. A review of the second repairs found 8 more, and one of those repairs itself gave a false pass. So a repair needs its own review. *Medium*: each failure was repeated by a second agent, one machine. | `workon-loses-nothing`, `user-files-stay`, `reports-are-seen`, `stacked-pull-requests` |
| 64 | **`test-integrity` now names each changed assertion in 80 merged changes.** 48 of them have a `Test-change:` trailer. A count of assertions finds 8, because an expected value edited to match wrong code leaves the count as it is. The new comparison finds 28. The other 20 removed no line with an assertion: most add tests, and one changed an expected value in a variable, which the check cannot see. It also names five changes without a trailer, all true. A comparison of plain text finds 30, needs no parser and takes 0.14 s, not 2.8 s (debug builds). It misses one assertion that moved to another test. For a workspace below the root, as here, the check had read nothing at the merge base and passed. *Medium*: one repository. | `changed-assertions-are-named`, `tests-are-compared-as-text` |
| 65 | **One line per feature makes reports clear at once.** A reader who did not know the texts judged 27 reports on three tasks, 9 for each text, Opus 5.6. Told at once in plain words what changed: 0 of 9 with the earlier text, 3 of 9 when it only forbade internal names and counts, 9 of 9 when each feature, the checks and each problem also get one line and file names are left out. Items that the owner cannot use fell from 11 to 1 per report, hidden problems from 6 reports to 0, and the words from 161 to 150. Facts that were missing: 3, 4 and 4. *Medium*: one reader, no project had a remote. | E116, `plain-reports` |
| 35 | An early full harness did not raise resolved tasks for Codex on real pull requests (0.30 to 0.35 against 0.36 bare). It cost about a minute and 12 to 14 commands more. Hooks were not loaded. *Medium* | `2026-12-07-pilot-codex.md` |
| 36 | The default beat no text on four tasks: Claude Code 12 against 8 of 12, Codex 11 against 8. Five plain lines gave 12 each. On four work tasks the eight lines and the default gave 13 of 16. | E40, E69 |
| 37 | On easy tasks text only adds cost. The short text took 10.9 s (Claude Code) and 17.5 s (Codex) more than no text. The full setup used 2.6 times the tokens of the ten lines. | E27, `2026-12-13-short-map.md`, `2026-12-13-shared-python.md` |
| 38 | Baseline of one project before the harness: 3.23 owner messages per merged product pull request (n = 30). Its cost per merged pull request fell from $42 to $26 within days, so a before-and-after comparison cannot credit the harness. | `2026-12-06-phase0.md` |
| 39 | With the Safety and Commands block, Codex fixed both places of one bug in 5 of 29 answers, and in 57 of 62 without the block. One task, counts pooled after the runs, cause unknown. Five other tasks and Claude Code showed no such loss. *Lead* | E33 to E39 |

## Which measures tell a good change from a bad one?

**None is good enough to decide alone. Narrow comparisons with the merge base find their own fault. The catalogue is in [measures](measures.md).**

| # | Finding | Source |
| ---: | --- | --- |
| 67 | **Size and past commits predict later repairs of a file, and 18 static and graph measures add nothing.** 15 public projects, 4,295 fix commits. AUC 0.824 for size, 0.835 with past commits, 0.007 lower with all 18. Files with more copied code were repaired slightly less once size was equal. Files ordered by recent commits per line held 32.5 % of the repairs in 20 % of the lines, a random order 20.2 %. *Medium*: fixes are found by the commit title. | E118 |
| 68 | **Small faults planted in changed lines show real test gaps, but their share says nothing about the change.** 30 faults in 5 merged changes of the runner: the tests caught 21, one never ended, and 4 of the 8 others were real gaps. The nearest tests by name missed 12 of 24. One build with a switch for each of 46 faults took 14 s of processor time. *Low*: one repository. | E119 |
| 69 | **A check that compares with the merge base finds its fault; a total score does not.** 12 pairs of code with one planted design fault. One combined score was right in 5, equal in 5 and wrong in 2, and useless lines raised it from 28.5 to 94. Limits on branches punished good error handling: putting it back broke the limit in 509 of 2,841 Go functions. No check saw hidden state or a vague name. *Low*: the same agent wrote faults and measures. | E120 |
| 70 | **Faults between services are found by breaking one dependency at a time and reading the stored state.** A synthetic shop of 6 small services: 23 of 25 planted faults, and 5 of 8 made to escape. Five rules first raised a false alarm on the good version. Database locks, a real network and releases were not tried. *Low*: the same agent wrote faults and measures, and changed some rules after a miss. | E121 |
| 71 | **No cheap static signal tells good agent patches from bad ones of the same task.** About 31,000 public Python patches with hidden tests. On projects not used for tuning: AUC 0.527 for size, 0.612 for 37 signals together and 0.577 when all patches came from one agent. A limit set to 10 % false alarms on one project gave 28.8 % on others. Agreement with other agents' patches gave 0.707, or 0.631 between equal agents, and needs extra runs. *Medium* | E122 |
| 72 | **Comparing old and new behavior finds undone fixes, and hardly any real faulty commit.** Existing tests with altered inputs caught 16 of 37 undone fixes and flagged 3 of 44 good changes, but caught 1 of 13 real commits that brought a fault. A model that names an input, replayed on both versions, caught 34 of 37 and flagged 4 of 44; nobody tried it on the real commits. Of 87 repaired faults only 15 had ever worked before, so such a comparison cannot see most faults. Coverage of changed lines and planted faults gave no signal. *Medium* for undone fixes, *low* for the rest | E123 |
| 73 | **Running only the tests that reach a change keeps the catch.** A recorded map from each test to its functions and files, with the whole file as fallback, kept 173 of 175 planted faults in Rust, Go and Python. In the runner, edit to answer fell from about 51 to 11 s. Without the fallback 39 were missed. Large merged Rust changes still select 58 % of the test time (median). The rule set before allowed no miss, so all tests still run before the merge. A real branch then showed no gain, and the idea is dropped (finding 75). *Medium* | E124 |
| 74 | **A model's objection, replayed as a test, must not stop a change.** On 36 undone and right fixes it looked good after the fact: 16 of 18 caught, 1 of 18 false. On 56 new changes by agents, with the rule set before, it caught 20 of 28 and stopped 10 of 28 good ones, against a limit of 10 %. A plain review by the same model: 19 and 9 of 28, in 10 instead of 17 s. In 8 of the 10 false alarms the change did break something that the hidden tests do not check. So use a review to find faults, not to block. The prototype command is dropped too: it could overwrite tracked files. *Medium* | E125 |
| 75 | **Running only the tests that reach a change is dropped.** A first version for the runner recorded which source files each test runs. On a real branch of ten commits the chosen tests still held 88 to 100 % of the test time, and one known case gave a false PASS. The slow part here is the number of program starts: the tests start Git thousands of times and take 80 to 90 s on a Mac, against 27 s on Linux. So all tests keep running, and the way to a faster check is to start fewer programs. *Low*: one repository | E126 |
| 76 | **A list of all outcomes in the code does not find the forgotten case.** In 16 public Python and Rust projects, 48 of 118 real fixes repaired a case that nobody had handled. On 47 such faults the list named the missing case in 3. The rule asked for 40 %, so the list is dropped. Trying edge values (4 of 25) and a solver (nothing in 413 chains) are dropped too. Turning round one outcome at a time shows branches that no test protects: 27 of 80 entries were useful. That is at most shown in CI, and only after a comparison with existing tools for planted faults. It is not built. *Medium* for the list, *low* for the rest: one reader | E127 |
| 77 | **A short list of what a change made worse may be shown, but must not stop a change.** Two wider versions were mostly noise: of 51 findings of 18 quick file measures 14 were useful and 14 wrong, and checks for shortcuts of agents were useful in about half of the cases at best. The small view keeps a fix without a test, a new dependency, a new copy, a suppression of all rules, a type escape and the size. The other measures are not kept; function sizes also needed too much code. On 96 merged branches of eight public projects, 25 showed something. Of 38 lines that ask for a repair or a reason, 15 were useful, 22 true but of little use and 1 wrong. New copies were 17 of the 38 and only 5 were useful, so they are now a weak sign. Of the other 21 lines, 10 were useful. On single commits it was 20 of 37. The view never changes the result. It is on a branch and not merged. *Low*: one reader | E128 |
| 81 | **One fast engine can compute all file measures, but its first step brought no gain.** A prototype read 1.7 million lines in 0.2 s without a cache of its own, with the files already in memory. Of 717,657 functions, 2 differed from slow second versions with real parsers. With its cache, 8 of 150 rounds with three runs at once left a broken cache, so a later version needs none and takes its file list from Git. The first step moved the copy check onto the new reader. It gave the same findings in 180 further comparisons, was up to 14 % slower, and took 22 s for one artificial file with nested templates. It is parked until that is repaired and a first check needs the engine. *Medium* | E132 |
| 83 | **Several short reviews at once find little more than one.** On 30 of the bugs of finding 80, one run of the plain question named 18.3 on average, two joined runs 20 and three 21. A last call that joins doubles left 20: it cut the remarks from 5.3 to 2.4 per change, but dropped only 1 as wrong, and that one was right. The gain was 6 points (95 % interval -1 to 13), and the rule asked for 15. Three different views named 18, and Codex in place of one run added nothing on 12 bugs. All six Claude runs missed the same 9 bugs. So the panel is dropped. It was not tested against our reviewer on new bugs. *Medium* that more runs add little, *low* for the rest | E135 |

## Not measured

- The gain of each skill alone, and of path rules.
- Codex on the short default outside `m_relay`, and Codex with one review per change.
- The plain review question of finding 80 where no full review runs. It named as many bugs in about a fifth of the time, but the test was not made for this.
- Long or multi-agent work, larger codebases.
- Projects with a remote, CI and pull request review; the runner's checks over many sessions.
- The lines on secrets and planted instructions: agents without text passed those tasks (planted note: E6, E41; secrets: a pilot with 4 answers per client in `2026-12-20-safety-line-wrong-test.md`).
