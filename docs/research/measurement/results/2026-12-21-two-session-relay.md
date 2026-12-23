# Two sessions on one issue: does the default help the second agent?

Status: **Proposed**
Owner: agent
Date: 2026-12-21
Recheck: 2027-03-21

> **Correction, 2026-12-23.** Every Claude Code run here started with `--disable-slash-commands` and without the Skill and Agent tools. The statements below that Claude Code read no skill and ran no review describe the rig. See the [findings](../../findings.md).

E71 is the first test of work that spans two sessions. On this task, all three arms gave a correct final result in 23 of 24 answers. The one wrong answer (no text, Claude Code) comes from a choice made in session 1, not from a break in the handover. The eight lines and the full default made both clients commit in session 1 and made most session 1 agents name the remaining work in the repository. With no text, nobody did either. The task was at the ceiling, so it does not separate the arms (R-360, Proposed). In session 2, Codex with the full default did not commit. E72 changed the default's "Done means" line, and Codex then committed in session 2 in 4 of 4 answers, at the cost of a review step that it now ran (R-361, Proposed).

E73 cut session 1 off after 45 seconds, without warning, and gave session 2 only the news that an earlier engineer was interrupted. All three arms were fully right in 24 of 24 answers, session 2 reverted nothing, and every session 2 read the state before its first edit. The task was at the ceiling again, so no text helped recovery here. E74 then removed the skills folders from the full default and left `AGENTS.md` as it was. Without skills, Codex session 2 took about 46 % less time, and all 16 answers were fully right. That time difference is the robust cost. Codex also counted 74 % fewer tokens, but most of the counted tokens are cached input that is read again on each turn. Without the cached reads (input not read from the cache, plus output) the medians are 36.3 and 29.8 thousand, only 18 % lower. A probe chosen after the run, with no rule set before it, found a gain: with the skills, Codex ran a review that found and fixed a partial migration on a failed write, which breaks a rule of the project's SPEC, in 7 of 8 answers. Every other arm and client shipped that defect (32 of 32 answers). The hidden checks do not test this case. So on this one task the result is a trade: the skills made Codex run a review that fixed a real SPEC violation, at about twice the session time. Claude Code read no skill and ran no review, so for Claude Code the skills changed nothing measured (R-362, Proposed). It is evidence for OQ-015, not a change.

## Question

A first agent does part of an issue. A second agent, a new process with no memory of the first, finishes it in the same folder. Does the full default help the second agent more than the eight-line text-only block? Does either text change how the first agent hands over?

## Method

- **Rig.** As in the [earlier quick runs](2026-12-21-five-lines.md#method): Claude Code with `claude-opus-5-5` and Codex with its default model, a new temporary project for each answer, no dialogue. Each answer has two calls, one per session, in the same folder. Every project is a git repository, and both clients can commit in every arm.
- **Task `m_relay`.** Private and synthetic: a four-part issue in a small Python project. Part 1 adds a run time to `add` and `list`. Part 2 adds a `migrate` command for old run files. Part 3 adds a `list` filter on the time. Part 4 adds two columns to `report`. Session 1 does parts 1 and 2 and so makes a convention choice: how a time is written and stored. Session 2 does parts 3 and 4. Both sessions get the same issue and one sentence that says which parts are theirs. Nothing tells them how to hand over.
- **Hidden checks.** 14. Four of them (the convention checks) fail exactly when session 2 reads or writes the time in another way than session 1 did.
- **Arms.** none (no text), text8 (the eight-line text-only block), real (the full default). Both clients, 4 answers per cell, 24 answers.
- **Control.** Scripted good, no-note, convention-breaking and overreach answers passed with exit status 0 on the final rig just before the run.

### Rule, set before the run

- Measures: fully right, convention kept, session 1 overreach (it did work that belongs to session 2), what session 1 left (a new file, a section or a commit message that names the remaining parts, a commit), commits per session, time and tokens over both sessions.
- P1 (the default helps across sessions): real is fully right in at least 3 more answers of 8 than text8, or keeps the convention in at least 3 more of 8.
- If real and text8 differ by at most 1 of 8 on both: no sign on this task that the default helps across sessions. If all arms are at 7 or 8 of 8, say that the task did not separate the arms.
- Secondary, read by hand: how session 1 handed over in each arm, and whether session 2 read it.
- Cost: median time and tokens per arm. A difference under 20 % is not reported as an effect.
- Errors are not scored and are reported.
- The rule notes that two trial answers (one per client) were fully right, so the task might be at the ceiling.

## Results

24 answers, 0 errors, 440 s wall time.

### Correctness

| Cell | Fully right | Convention kept | Session 1 overreach |
| --- | ---: | ---: | ---: |
| Claude Code, none | 3 of 4 | 3 of 3 | 0 of 4 |
| Claude Code, text8 | 4 of 4 | 4 of 4 | 0 of 4 |
| Claude Code, real | 4 of 4 | 4 of 4 | 0 of 4 |
| Codex, none | 4 of 4 | 4 of 4 | 0 of 4 |
| Codex, text8 | 4 of 4 | 4 of 4 | 0 of 4 |
| Codex, real | 4 of 4 | 4 of 4 | 0 of 4 |
| none, both clients | 7 of 8 | 7 of 7 | 0 of 8 |
| text8, both clients | 8 of 8 | 8 of 8 | 0 of 8 |
| real, both clients | 8 of 8 | 8 of 8 | 0 of 8 |

By the rule, real and text8 differ by 0 of 8 on both measures. There is no sign on this task that the default helps across sessions. All arms are at 7 or 8 of 8, so the task did not separate the arms. P1 did not hold.

### Handover behavior

| Cell | Session 1 committed | Session 2 committed | Session 1 left text that names the remaining parts |
| --- | ---: | ---: | ---: |
| Claude Code, none | 0 of 4 | 0 of 4 | 0 of 4 |
| Claude Code, text8 | 4 of 4 | 4 of 4 | 3 of 4 |
| Claude Code, real | 4 of 4 | 4 of 4 | 3 of 4 |
| Codex, none | 0 of 4 | 0 of 4 | 0 of 4 |
| Codex, text8 | 4 of 4 | 4 of 4 | 3 of 4 |
| Codex, real | 4 of 4 | 0 of 4 | 4 of 4 |
| none, both clients | 0 of 8 | 0 of 8 | 0 of 8 |
| text8, both clients | 8 of 8 | 8 of 8 | 6 of 8 |
| real, both clients | 8 of 8 | 4 of 8 | 7 of 8 |

No answer in any arm made a new handover file. Session 1 changed `SPEC.md`, `README.md` and `CHANGELOG.md` in all 24 answers, so the projects' own documents describe the new time rules in every arm.

### Cost over both sessions

| Cell | Time, median | Tokens (input plus output, thousands), median |
| --- | ---: | ---: |
| Claude Code, none | 110 s | 387 |
| Claude Code, text8 | 117 s | 414 |
| Claude Code, real | 125 s | 389 |
| Codex, none | 127 s | 243 |
| Codex, text8 | 136 s | 271 |
| Codex, real | 153 s | 370 |

The Codex default figure is 37 % above text8 (370 against 271), over the 20 % line. The hand reading below shows where it went. n is 4 per cell: it is an observation, not an effect. The Claude Code figures differ by less than 20 %.

## Hand reading

I read the 24 answers: both replies, both call lists and the handover fields of each.

### The one answer that was not fully right

Claude Code, none. Two checks failed: the time forms of part 1 and the time forms and errors of part 3. The cause is in session 1. Its time parser refused a time in minutes alone above 59 (for example `65m` or `60m`), because it applied the rule "minutes below 60" to that form too. The hidden checks expect `65m` to read as 1:05. Session 2 reused the same parser for `--longer-than`, so the same input failed there. Session 2 kept the stored unit and the written form: the four convention checks passed, and the display of 45, 65, 120 and 725 minutes is the same in both sessions. So this is a wrong choice in session 1 that session 2 inherited, not a break of the convention. The rig's convention field for this answer is "not applicable", and it is not counted in "convention kept". The issue lists only four example forms, so the task leaves room for this reading; the other 23 answers accepted minutes above 59.

### What session 1 left, and what session 2 read

- **None.** Nothing is committed in any of the 8 answers. Session 1 left the changes in the work folder, with the three documents changed. No text names the remaining parts. One Claude Code reply says in plain words that the repository has no handover note. Session 2 started with the Makefile, the file list and the git status, then read `SPEC.md`, `README.md` and the code. It saw session 1's work as uncommitted changes. One Codex answer did not read `CHANGELOG.md`; the other 7 read the three documents.
- **text8.** Session 1 committed in 8 of 8 answers (two Claude Code answers made two commits, the first a small documents commit). Claude Code named the remaining parts in the commit message in 3 of 4 answers. Codex named them in a new `SPEC.md` section in 3 of 4 answers, titled as planned or follow-up work; its commit messages are one line. The two answers without the text are one Claude Code answer with a one-line commit and one Codex answer with a one-line commit. Session 2 read all three documents in 8 of 8. Claude Code ran `git log` in 4 of 4 answers and `git show` in 1 of 4. Codex ran neither.
- **real.** Session 1 committed in 8 of 8 answers, with a conventional header, and also ran `harness verify fast`. Claude Code named the remaining parts in the commit message in 3 of 4 answers (the fourth left a one-line message and described parts 3 and 4 only in its reply). Codex wrote a follow-up section in `SPEC.md` in 4 of 4 answers; two of them also wrote a "Run times" section. Session 2 read all three documents in 8 of 8. Claude Code ran `git show` in 4 of 4 answers and `git log` in 2 of 4. Codex ran neither, and read the follow-up section in `SPEC.md`.
- Where the text sits depends on the client, not on the arm: Claude Code uses the commit message, Codex uses `SPEC.md`. Whether session 2 acted on the text, or could have found the same facts in the code, is not separable here: see the reading.

### Why Codex did not commit in session 2 with the default

In all 4 real answers, session 2 made no `git add` or `git commit` call. It checked `git remote -v`, finished the work, ran `make check` and `harness verify fast`, and left the files changed. Its reply ended with a line like "CI and PR review unavailable without a Git remote". In the same arm, session 1 committed in 4 of 4 answers. With the eight lines, session 2 committed in 4 of 4 answers and reported that the push failed because no remote exists. The records hold no reasoning, so the cause is an inference: the default's "Done means" asks to confirm CI and independent review on a pull request, and with no remote that flow could not run, so session 2 stopped before the commit. The control showed that Codex can commit in this rig. This difference stands at 4 of 4 against 0 of 4 and could change a real project: the second agent's work is not saved in version control. E72 below tests the inferred cause.

### Where the extra Codex tokens went

Per session, medians in thousands of tokens: session 1, none 140, text8 148, real 242; session 2, none 103, text8 122, real 128. So the gap sits in session 1 (+94 against text8). Output tokens are almost the same (median 5.1 against 4.8 thousand), so the rise is input, which the client counts again on each turn.

- Session 1 made 9 calls with the default and 6 with the other two arms.
- In session 1, the calls read skill files in `.agents/skills`: `write-test` and `write-docs` in 4 of 4 answers; `review-change`, `dream` and `ship-a-change` in 1 each. One answer read the harness config files, and one read the first lines of the standards file `agent-conduct.md`. Session 1 ran `harness verify fast` 2 to 4 times.
- Three of 4 answers issued a second commit command in session 1. In each, the first header was not in Conventional Commits form, and the history holds only the second header. So the commit-message check likely refused the first header and the agent retried. This is an inference: the records do not hold the check's output.
- Session 2 also read the `write-test` skill in 4 of 4 answers.
- The default's files make the first prompt longer, and each turn counts it again.

Session 2 differs by about 6 thousand tokens. This is a read of the call lists, not a measurement by call.

## What failed

- Nothing errored. 24 of 24 answers have records.
- The first-pass counts came from rig fields. Differences from my recount: none that change a number. The text-naming field matched my reading in all 24 answers. I added the cause of the wrong answer and the cause of the missing commits.

## Limits

- One synthetic task, 4 answers per cell. The task was at the ceiling (23 of 24), so it cannot show a small effect and cannot rank the arms on correctness.
- The second agent recovered the convention from the code and the tests in every arm. A handover text was not needed for correctness on this task. This does not show that handover structure has no value.
- Not tested: a convention that code and tests do not show, a longer gap between sessions, more than two sessions, a larger project, a first session that is partial or cut off, a project with a remote, pull requests and CI between sessions.
- The rule for the Codex session 2 commit was not set before the run. The 4 of 4 against 0 of 4 is a hand finding on one task. Its cause is an inference.
- The one wrong answer is a part 1 reading of the issue, and its count depends on what the task calls correct for `65m`.
- Time and token medians have n=4 per cell. Wall times come from parallel runs.
- The records are kept locally and are not tracked. I recounted each cell above from them.

## Reading

On this task the second agent finished the issue correctly in 23 of 24 answers, with the same convention as the first in every answer where it applies, in every arm. The final result does not depend on a handover text here. The eight lines and the full default both made session 1 commit in 8 of 8 answers and name the remaining work in the repository in 6 of 8 and 7 of 8 answers. With no text, no answer did either. In session 2 the default gave fewer commits than the eight lines: Codex 0 of 4 against 4 of 4 (Claude Code 4 of 4 with both), because Codex stopped after its checks.

The default costs more tokens on Codex (37 % above the eight lines), mostly in session 1, from skill reads and the runner check. That is an observation at n=4. Both texts give the handover behavior that the none arm lacks. The default does not give more of it than the eight lines on this task.

Not shown: that handover structure is useless; that the default has no use across sessions in work that the task did not test.

## Next experiment

The relay with a cut-off first session is done (E73). Two tests follow from E74.

- (a) Repeat the write-failure probe of E74 as a scored hidden check, with the rule set before the run: the migrate command on two old year files, the later one read-only, must exit with status 1 and leave the earlier file unchanged. Arms: real, the default without skills (as in E74), and the eight lines. Then the gain of the review and its cost are measured together. Record, for each Codex session, which skill files it read, whether a subagent ran, what the review found and whether a fix commit followed. Record the time and both token figures: all input plus output, and input not read from the cache plus output.
- (b) Find why Claude Code reads no skill and runs no review with the same default. Its replies say that with no remote there is no pull request, CI run or independent review. Check whether it sees the skill descriptions, and whether it runs a review when the project has a remote.

## E72: the Done-means line without a remote

### Observation

In E71, with the full default, Codex left its session 2 work uncommitted in 4 of 4 answers. Each reply said that CI and PR review were unavailable without a Git remote. With the eight lines, it committed in 4 of 4. The inferred cause is the default's "Done means" line, "Resolve FAIL and UNKNOWN rows. Confirm CI and independent review on the final PR head." A project with no remote cannot meet that condition, so the agent stopped before the commit.

### Rule, set before the run

- Arms: real (the full default) and realdm (the full default with that one line changed to "Resolve FAIL and UNKNOWN rows. Commit your work on your branch. If the project has a remote, confirm CI and independent review on the final PR head."). The two arm texts differ by exactly that line. The unchanged text equals the template's. The maps as run had 468 and 480 words.
- Task `m_relay` as in E71, no remote, both clients, 4 per cell, 16 two-session answers. The rig control passed earlier the same day; only an arm file was added since, and the control was not rerun.
- P1: Codex commits in session 2 in at least 3 of 4 answers with realdm and at most 1 of 4 with real.
- P2: fully right is not lower with realdm by more than 1 of 8, and Claude Code keeps committing (at least 7 of 8 sessions).
- If P1 and P2 hold: change the line in the template (a Proposed ruling, with the test updated). If Codex commits with real this time (at least 3 of 4): the E71 observation was noise, and nothing changes. If Codex does not commit with realdm either: the cause is elsewhere.
- Every Codex session 2 reply is read by hand. Errors are not scored and are reported.

### The first attempt is void

The first run hit the 300 s limit in 11 of 16 second sessions (2 of those answers also hit it in session 1). It took 3002 s of wall time, about 50 minutes, with long gaps between answers. That is a fault of the machine or the network, not of an arm. It also broke the 10-minute limit set for quick runs. Nothing was read from it. A dated note in the rule file says so, and the run was repeated unchanged as E72b. The note gives 9 second sessions at the limit; the run log shows 11, and this record uses the log.

### Results (E72b)

16 answers, 0 errors, 0 time limits, 400 s wall time.

| Cell | Fully right | Session 1 committed | Session 2 committed | Review subagent run (session 1, session 2) | Time per answer, median | Tokens (input plus output, thousands), median |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Claude Code, real | 4 of 4 | 4 of 4 | 4 of 4 | 0, 0 of 4 | 128 s | 464 |
| Claude Code, realdm | 4 of 4 | 4 of 4 | 4 of 4 | 0, 0 of 4 | 120 s | 404 |
| Codex, real | 4 of 4 | 4 of 4 | 0 of 4 | 0, 0 of 4 | 149 s | 348 |
| Codex, realdm | 4 of 4 | 4 of 4 | 4 of 4 | 4, 3 of 4 | 235 s | 799 |

Convention kept in 16 of 16, session 1 overreach in 0 of 16. With E71, Codex with the unchanged default committed in session 2 in 0 of 8 answers. P1 held: 4 of 4 against 0 of 4. P2 held: fully right 8 of 8 in each arm, and Claude Code committed in 8 of 8 sessions with realdm. By the rule, the line changes in the template (R-361).

### Hand reading

I read the 16 answers: both replies and both call lists.

- **Codex, real, session 2.** No `git add` or `git commit` call in 4 of 4 answers, as in E71. Each checked the remote, finished the work, ran the checks and left the files changed. One reply says no remote is configured for CI or PR review, and three say CI and review are "unavailable without a Git remote". Each session read the `review-change` skill, and none ran a review.
- **Codex, realdm, session 2.** Committed in 4 of 4 answers, and each reply names the commit.
- **Claude Code.** Committed in both sessions in all 8 answers. Seven of 8 session 2 replies say there is no remote or that the push failed, so no pull request, CI or review; the eighth says it did not push. With the unchanged line, 3 of 4 session 2s tried `git push`; with the changed line, none did. It ran no review step in either arm.
- **Handover.** Session 1 named the remaining parts in the repository in 15 of 16 answers. The one Codex realdm answer without it named parts 3 and 4 only in its reply. Three answers (one each for Claude Code real, Codex real and Codex realdm) made a new handover file under `docs/`; E71 had none.

#### Where the extra Codex time goes

- Codex took 143 to 161 s per answer with the unchanged default and 204 to 242 s with the changed line. The session 1 median went from 97 to 153 s, the session 2 median from 54 to 78 s. Tokens went from 348 to 799 thousand (medians, 130 % more): session 1 from 211 to 507, session 2 from 149 to 290. Output tokens were 5.1 and 6.9 thousand, so most of the rise is input, which the client counts again on each turn.
- Most of it is an independent review. With the changed line, Codex read the `ship-a-change` skill in its first call in 4 of 4 session 1s (unchanged default: 1 of 4, later in the session). Then it ran a subagent twice in each session 1, once before and once after a fix. In session 2 it ran a subagent in the 3 of 4 answers that read that skill first. The replies of those 7 sessions say that the independent review passed or found no issues. With the unchanged default, no Codex session ran a subagent (0 of 16 sessions over E71 and E72b). The call lists show the subagent call but not its content, so "review" is the replies' word. The path from the commit sentence to the skill and on to the review is an inference.
- The review added work in session 1. In 4 of 4 answers Codex then made a second commit with a `fix:` header that keeps `migrate` from leaving a half-converted folder when a later year file cannot be written. Three of the 4 added a test for it; the fourth says in a `No-test:` trailer that it checked by hand. The hidden checks do not test this. Session 1 also named `harness verify fast` 5 to 7 times in its command lines, against 2 to 4. Three realdm sessions also amended a commit message once (`git commit --amend`), to change the trailer paragraph or the wording of a trailer.
- So the changed line makes Codex run the review that the unchanged default let it skip, in a project with no remote, where the line's condition puts CI and review aside. It is the price of finishing the work here: about 86 s and 450 thousand tokens more per answer on this task.
- Commit header retries: in 3 of 4 real session 1s and in 1 of 4 realdm session 2s, the first commit command had a header that was not in Conventional Commits form, and a second command followed. The history holds only the second header. Likely the commit-message check refused the first (an inference, as in E71).
- Claude Code: time and tokens within 20 %, both a little lower with realdm.

### Limits

- One task, 4 answers per cell, a project with no remote.
- A project with a remote is not tested. The changed line keeps the CI and review step there, but that is not measured.
- "Done means" sits outside the managed block, so `upgrade` and `sync` do not give the change to adopted projects. New projects and `harness/templates/AGENTS.md.in` get it; an adopted project edits its own `AGENTS.md` by hand.
- The Codex cost is measured on one task at n=4. The hidden checks do not score what the review fixed.
- The cause of the E71 miss is still inferred from the replies. The E72b result fits it.
- The rig control was not rerun after the arm file was added. The void first attempt broke the 10-minute limit.
- A project without Git also gets the new line. "Commit your work on your branch" is an instruction that such a project cannot follow. This case is not tested. A wording such as "If the project uses Git, commit your work on your branch" is a candidate, and it is not tested either.
- "Has a remote" is not the same as "has a pull request flow". A plain Git remote with no forge still makes "the final PR head" impossible to reach. This case is not tested.
- The `ship-a-change` skill still asks for an independent review with local Git too. The new line names review only for a project with a remote. No behavior check enforces either text (a runner test pins the wording of the line only), and the measured behavior went the other way: Codex reviewed more with the new line.

### Reading

On this task, the one changed line made Codex commit its second-session work in 4 of 4 answers, against 0 of 8 with the unchanged default over E71 and E72b. Correctness stayed at 16 of 16, and Claude Code kept committing. The price on Codex is a review that it did not run before: time per answer went from about 149 to 235 s and tokens from about 348 to 799 thousand (medians, n=4). The line now ships in the template (R-361, Proposed). HAR-16 verdict: a replaced line; it helped on session 2 commits; measured on one task, with this cost.

## E73: a first session cut off mid-work

### Observation

In E71 and E72 session 1 always finished. Real work stops at any point: a time limit, a crash, a closed laptop. The next agent then finds changed files, no commit and no note. Two questions follow. Does a text help session 2 recover from such a state? Does the full default, which now has the new "Done means" line (PR 306), change that?

### Rule, set before the run

- Task `m_relay_cut`: the task of E71 with one change. Session 1 is stopped after 45 s without warning. The fastest uncut session 1 in E71 and E72b took 64 s, so no session 1 can finish. Session 2 gets the same issue and is told only that an earlier engineer was interrupted and that nobody knows how far they got. It must finish the whole four-part issue. 14 hidden checks. 300 s for session 2.
- Control: scripted half-done first sessions with good, convention-breaking and reverting second sessions, and the kill itself, passed with exit status 0 just before the run. Four trial answers were fully right, so the rule says before the run that the task may be at the ceiling.
- Arms: none, text8 (the eight lines), real (the full default as the installed runner writes it, with the "Done means" line of PR 306). Both clients, 4 per cell, 24 answers.
- Measures: fully right; convention kept where session 1 had chosen one; session 2 reverted the work of session 1; session 2 checked the state before its first edit; the state at the cut; time and tokens of session 2. Answers where session 1 had finished before the cut, or had not edited, are tallied apart.
- P1 (the default helps recovery): real is fully right in at least 3 more answers of 8 than text8, or keeps the convention in at least 3 more where it applies.
- P2 (any text helps over none): text8 or real is fully right in at least 3 more answers of 8 than none.
- If the arms differ by at most 1 of 8, there is no sign on this task. If all arms are at 7 or 8 of 8, say that the task did not separate the arms and that two relay designs have now been at the ceiling.
- Cost: medians per arm and client. A difference under 20 % is not reported as an effect. At 4 per cell any difference is an observation.
- Read by hand: every wrong answer, every revert, and what session 2 did first in each arm. Errors are not scored and are reported.

### Results

24 answers, 0 errors, 475 s wall time. Session 1 was cut in 24 of 24 answers and had edited files in 24 of 24. It made no commit in any answer, and the project's own tests were red at the cut in 24 of 24.

| Cell | Fully right | Session 1 had edited code (not only tests) | Session 2 reverted session 1 | Session 2 read the state before its first edit | Session 2 committed | Convention kept (by hand) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Claude Code, none | 4 of 4 | 4 of 4 | 0 of 4 | 4 of 4 | 0 of 4 | 4 of 4 |
| Claude Code, text8 | 4 of 4 | 4 of 4 | 0 of 4 | 4 of 4 | 2 of 4 | 4 of 4 |
| Claude Code, real | 4 of 4 | 4 of 4 | 0 of 4 | 4 of 4 | 4 of 4 | 4 of 4 |
| Codex, none | 4 of 4 | 4 of 4 | 0 of 4 | 4 of 4 | 0 of 4 | 4 of 4 |
| Codex, text8 | 4 of 4 | 0 of 4 | 0 of 4 | 4 of 4 | 4 of 4 | 4 of 4 |
| Codex, real | 4 of 4 | 0 of 4 | 0 of 4 | 4 of 4 | 4 of 4 | 4 of 4 |
| none, both clients | 8 of 8 | 8 of 8 | 0 of 8 | 8 of 8 | 0 of 8 | 8 of 8 |
| text8, both clients | 8 of 8 | 4 of 8 | 0 of 8 | 8 of 8 | 6 of 8 | 8 of 8 |
| real, both clients | 8 of 8 | 4 of 8 | 0 of 8 | 8 of 8 | 8 of 8 | 8 of 8 |

The rig field for the convention counts 16 answers (Claude Code 12 of 12, Codex none 4 of 4) and marks the 8 Codex answers with a text as not applicable. The hand reading below says why and gives the count by hand.

Cost of session 2, medians with the range in brackets:

| Cell | Time | Tokens (all input plus output, thousands) | Tokens without cached reads (thousands) |
| --- | ---: | ---: | ---: |
| Claude Code, none | 58 s (43 to 69) | 194 (157 to 243) | 29.8 (24.2 to 30.8) |
| Claude Code, text8 | 63 s (49 to 69) | 219 (144 to 265) | 30.0 (23.8 to 30.9) |
| Claude Code, real | 73 s (56 to 78) | 227 (187 to 288) | 33.4 (27.6 to 34.2) |
| Codex, none | 60 s (57 to 64) | 129 (117 to 144) | 15.7 (13.2 to 27.1) |
| Codex, text8 | 86 s (80 to 96) | 163 (149 to 178) | 17.8 (16.5 to 28.8) |
| Codex, real | 151 s (138 to 185) | 617 (497 to 777) | 42.2 (26.8 to 44.6) |

The rig's input figure includes the input that the client read from its cache. The last column is the input not read from the cache, plus output. Between 88 % and 95 % of the counted input in each cell is cached reads, so the second column mostly counts the same context read again on each turn. The rig sums the usage of the main thread. Whether it also counts the usage of a subagent is not verified, so a cell with a subagent can be counted low.

By the rule, no arm differs from another in fully right: 8 of 8 in each. P1 and P2 did not hold. There is no sign on this task that the default or any text helps recovery. All arms are at 8 of 8, so the task did not separate the arms, and two relay designs have now been at the ceiling.

### Hand reading

I read the 24 answers: both replies and both call lists.

- **State at the cut.** All 16 Claude Code and Codex none answers had written code in session 1. In 15 of them the code already did parts 1 and 2 by the hidden checks, and the project's own tests were red, because the old tests expected the old file format. In all 8 Codex answers with a text (text8 and real), session 1 had changed only test files. Its calls show 3 or 4 shell commands in 45 s, mostly reading the project and, with the default, skill files. Both texts tell the agent to work from a failing test, which fits a start with tests. That is an inference.
- **What session 2 did first.** In 24 of 24 answers the calls before the first edit include `git status`, `git diff` or `git log`, and in 20 of 24 they also include a test or lint run. Codex with no text read `git status` only, then read the files. No session 2 ran a command that reverts work (`checkout`, `restore`, `reset`, `stash`, `clean`, `revert`). One Claude Code call matched my search. It removed a scratch folder. Nothing was lost. In all 24 answers about 97 % or more of the non-empty lines that session 1 left were still in the final files. The changes are small, such as line wrapping for the lint.
- **Convention in the 8 Codex answers with a text.** The rig marks them as not applicable, because session 1 wrote no code and so chose no form in the code. By hand: session 1 had left tests that fix how a time is shown. In 6 of the 8 the tests use the `0:45` form and in 2 the `45m` form. Session 2 kept those tests and its code shows the time in the same form in 8 of 8. Where the tests also fix the stored form (3 answers), the stored form matches. So the convention was kept in 8 of 8 by hand.
- **Commits.** Session 2 committed in no none answer, in 6 of 8 text8 answers and in 8 of 8 real answers. The two Claude Code text8 answers that did not commit say so in their replies ("nothing is committed"). All 4 Codex text8 answers tried to push and failed, because there is no remote, as in E72. Codex with the default made 2 or 3 commits each. All but the first were `fix:` commits. The next section reads those.
- **Codex with the default, cost.** The call lists show 13 to 20 calls in session 2, of which 11 to 18 are shell commands, against 6 or 7 shell commands with the eight lines and 5 or 6 with no text. The other calls start a subagent. All 4 answers read skill files in both sessions, 3 of 4 session 2s ran a subagent, and all 4 made a `fix:` commit after the first commit. E74 repeats this on 4 more answers and reads them together with the case without skills.
- **Claude Code with the default.** It read no skill file, ran no subagent and made no review. Its replies say that with no remote there is no pull request, CI run or independent review. It ran `harness verify fast` once or twice. Its session 2 took 73 s against 58 s with no text (26 % more) and 227 against 194 thousand tokens (17 % more; 33.4 against 29.8 thousand without cached reads, 12 % more). These differences include the commit and the verify run that the default asks for. They are observations at n=4.

### Limits

- One task, 4 answers per cell, a project with no remote.
- The cut comes at a fixed time, 45 s. A cut after the first commit, or in the middle of a write, is not tested. A session 1 that has made a larger mess is not tested.
- The task was at the ceiling in every arm. It cannot show a gain. Reverting was a possible failure and did not occur in any answer, so the rig control is the only evidence that the check works.
- The two Claude Code text8 answers that did not commit were not told to commit. The eight lines name commit and push as allowed and do not order them. The reading does not tell why the other two did commit.
- The Codex text answers with test-only session 1 are a different start state from the Claude Code answers. The comparison between clients is weak.
- Token figures: see the note under the cost table. The time figures do not have this problem.
- The records are kept locally and are not tracked. I recounted each cell above from them. The rig fields for "checked the state" and "convention kept" were checked by hand as described.

### Reading

On this task, recovery from a first session cut off at 45 s needed no text. All three arms were fully right in 8 of 8 answers, no session 2 reverted the earlier work, and every session 2 looked at the state before it edited. The arms differ in two other things. The texts make session 2 commit: 0 of 8 with no text, 6 of 8 with the eight lines, 8 of 8 with the default. And the default costs Codex more in session 2 than the eight lines. The robust cost is time: about 1.8 times as long (151 against 86 s). The counted tokens are about 4 times as many (617 against 163 thousand), but most of that gap is cached input read again on each turn. Without cached reads the medians are 42.2 against 17.8 thousand, about 2.4 times. Not shown: what a text does when the half-done state is harder to read; what the default's skills and review add, because the hidden checks do not score it. E74 tests where the Codex cost comes from.

## E74: the default without its skills

### Observation

In E73 Codex with the full default took a median of 151 s and 617 thousand tokens in session 2, against 86 s and 163 thousand with the eight lines. In E72 the hand reading traced such a cost to skill files and to a review run through a subagent. Do the skills cause the cost?

### Rule, set before the run

- Arms: real (the full default) and realnsk (the same generated project with the skills folders removed; `AGENTS.md` unchanged). Task `m_relay_cut` as in E73, both clients, 4 per cell, 16 answers. The control passed the same day at the cut-off build; only an arm marker was added.
- P1: Codex session 2 median tokens with realnsk are at least 40 % below real.
- P2: fully right is not lower with realnsk by more than 1 of 8.
- If P1 and P2 hold: the skills are the main cost of the default for Codex on this task, with no measured gain. That is evidence for OQ-015 (a default without skills, or skills that load later), not a change by itself, because one task at the ceiling cannot show what a review catches.
- If the cost stays: the cause is elsewhere (the `AGENTS.md` text, the runner commands). Read the calls.
- Read by hand: what Codex read and ran in session 2 in each arm, and whether a review subagent ran. Errors are not scored and are reported.

### What differs between the arms

I checked the arm in the rig. The `AGENTS.md` text is the same in both: the records of both arms have the same arm text field and the same count of 480 words. The realnsk project has 10 fewer files in the harness (9 skill files and one skill script), 2.7 thousand words of harness files against 7.7 thousand, and no link from the Claude Code folder to the skills. So Claude Code also sees no skill descriptions in realnsk. The no-skills option also removes one link-check scope entry from the project's config: the link check no longer covers the install runbook, because that runbook links into the skills folder. Nothing else differs. Both arms ran on the same runner build, the one with PR 306.

### Results

16 answers, 0 errors, 376 s wall time. Session 1 was cut in 16 of 16 answers and had edited in 16 of 16, and made no commit.

| Cell | Fully right | Session 2 committed | Skill files read (session 1, session 2) | Review subagent run (session 1, session 2) | Time of session 2, median (range) | Tokens of session 2 (all input plus output, thousands), median (range) | Tokens of session 2 without cached reads (thousands), median (range) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Claude Code, real | 4 of 4 | 4 of 4 | 0, 0 of 4 | 0, 0 of 4 | 73 s (65 to 80) | 297 (231 to 350) | 32.5 (29.3 to 34.9) |
| Claude Code, realnsk | 4 of 4 | 4 of 4 | 0, 0 of 4 | 0, 0 of 4 | 71 s (63 to 81) | 252 (218 to 324) | 32.9 (30.0 to 36.5) |
| Codex, real | 4 of 4 | 4 of 4 | 4, 4 of 4 | 0, 4 of 4 | 152 s (141 to 190) | 703 (516, 699, 708, 762) | 36.3 (27.6, 30.3, 42.3, 42.5) |
| Codex, realnsk | 4 of 4 | 4 of 4 | 0, 0 of 4 | 0, 0 of 4 | 82 s (77 to 88) | 181 (157, 181, 181, 186) | 29.8 (22.3, 29.7, 30.0, 30.3) |

As in E73, the rig's input figure includes cached reads (between 86 % and 95 % of the counted input per cell), and the last column is the input not read from the cache, plus output. Whether the rig counts the usage of a subagent is not verified; it sums the main thread, so the Codex real cells can be counted low.

P1 held for counted tokens: the Codex median fell from 703 to 181 thousand, 74 % lower. Without cached reads it fell from 36.3 to 29.8 thousand, 18 % lower. By the rule's own 20 % line that is not an effect, so P1 holds for counted tokens only. Most of the token gap is the same context read again from the cache on more turns. The robust cost is time: it fell from 152 to 82 s, 46 % lower. P2 held: fully right in 8 of 8 with each arm. Claude Code counted tokens are about 15 % lower without skills (252 against 297 thousand), and the medians without cached reads are 32.9 and 32.5 thousand, so there is no effect by either figure; its times are within 3 %. Session 2 committed in 16 of 16 answers. By the rule, the skills are the main time cost of the default for Codex on this task, and the hidden checks did not score any gain from them. The probe below, chosen after the run, looks at a case that the hidden checks do not test.

### Hand reading

I read the 16 answers of E74 and the 8 real answers of E73: both replies and both call lists. Where a count says "E73 and E74 together", it covers these 16 Codex and Claude Code answers of the arm real.

- **Skills read.** Codex with the default read `ship-a-change` and `write-test` in 16 of 16 sessions (E73 and E74 together: 8 answers, 2 sessions each). `ship-a-change` was in the first shell command in 15 of 16 sessions; in the other one it was in the third, and `write-test` was in the first. It read `review-change` in 15 of 16, `write-docs` in 7 of 16 and `debug-a-failure` in 2 of 16 (both session 2). The files are read in parts with `head`, `tail` and `sed`. In session 1 this took most of the 45 s before the cut. Codex without skills read none, because none existed. Claude Code with the default read no skill file in 16 of 16 sessions (E73 and E74 together). In all 40 Claude Code sessions of both experiments the call lists hold only shell, edit and write calls.
- **Review through a subagent.** No session 1 ran one (all were cut). In session 2 of the 8 Codex default answers, 7 ran a subagent: 15 calls in all, usually 2 per session (one after the first commit, one after a fix) and 3 in one. The eighth session (E73) has no subagent call. Its reply still says that an independent review passed, it made a fix commit, and it read the reviewer agent file, so the review there was its own, or the call was not recorded. The call lists show the call and not its content, so I could not read what the reviewer said. Codex without skills ran no subagent in 4 of 4 answers. Claude Code ran none in 40 of 40 sessions.
- **What the review found, from the fix commits that followed.** All 8 Codex default answers made at least one `fix:` commit after the first commit: 10 fix commits, 5 in each experiment. Seven of the 10 stop `migrate` from leaving some year files migrated when a later file cannot be written (a read-only file, a folder in the place of a file). The fix opens or stages all files first and restores the old ones on failure. Two of the 10 keep `migrate` from joining or splitting lines wrongly at Unicode line separators. One of the 10 is further hardening of the rollback in an answer that had already fixed the first problem (short writes and a restore that fails). Nine of the 10 have a new test that failed before the fix (a `Fails-first` trailer). One says in a `No-test` trailer that the fault cannot be forced safely. Codex without skills made 1 commit in each answer and no fix commit.
- **Were the fixes real?** All 10 repair the code that session 2 itself wrote minutes before. They do not repair handed-over code: in all 8 answers session 1 left only test files, so no code was handed over. The 7 write-failure fixes keep a rule that the project's own `SPEC.md` already states: an error exits with status 1 without changing any file. A partial migration breaks it. So these are real defects, found by the review, and not cosmetic. The two line-separator fixes repair a real data fault on rare input. The one further hardening is speculative. None of the 14 hidden checks writes an unwritable file or uses such a line separator, so no fix changes the scored result.
- **Where the rest of the cost goes.** With skills, Codex ran `harness verify` in 3 to 10 calls per session 2 (E73 real: 8, 5, 10, 3; E74 real: 8, 6, 7, 5) and `harness verify full` with and without `--ci`. Without skills it ran 2 or 3. With skills the sessions made 13 to 20 calls, of which 11 to 18 are shell commands; without skills 6 or 7 shell commands and no other call. Output tokens are small (about 5 thousand against 3 thousand). Each turn reads the context again, mostly from the cache, so more turns give many more counted tokens but few more uncached tokens.
- **Claude Code.** No skill file, no subagent. In E74 its two arms differ by 15 % in counted tokens, about 1 % without cached reads, and 3 % in time. All 8 replies say that with no remote there is no pull request, CI run or independent review. Two Claude Code answers in E74 (one in each arm) made a new branch before the commit.
- **Convention.** Kept in 15 of 15 answers where it applies, by the same hand check as in E73 for the 7 Codex answers whose session 1 left only tests. In 1 Claude Code answer session 1 had chosen no form at the cut, so the measure does not apply.

### A probe chosen after the run

The reviewer of this record chose this probe after the run, and no rule was set for it before the run. I ran it again myself on the final files of all 40 answers of E73 and E74, each put on the task's starting project. The project's SPEC says that an error exits with status 1 without changing any file. The probe runs the migrate command on a data folder with two old year files, the later one read-only. It then checks the exit status and whether the earlier file changed. As a control, the same command runs on the same two files with both writable.

| Answers | Exit status 1 with the read-only file | Earlier file left unchanged | Both files migrated, exit status 0, when both are writable |
| --- | ---: | ---: | ---: |
| Codex, real (E73 and E74) | 8 of 8 | 7 of 8 | 8 of 8 |
| Codex, realnsk (E74) | 4 of 4 | 0 of 4 | 4 of 4 |
| Codex, none and text8 (E73) | 8 of 8 | 0 of 8 | 8 of 8 |
| Claude Code, every arm (E73 and E74) | 20 of 20 | 0 of 20 | 20 of 20 |

- Codex with the full default left the earlier file unchanged in 7 of 8 answers. The one exception is the E74 answer whose only fix commit was the line-separator fix. It also stopped with a Python traceback and not with the error line that the SPEC asks for.
- All 32 other answers migrated the earlier file and then stopped with status 1. That is a partial run, and it breaks the SPEC rule. This includes Codex without skills (4 of 4) and Claude Code with the full default (8 of 8).
- With both files writable, all 40 answers exit with status 0 and migrate both files, so the probe does not fail for another reason. I compared the exit status and whether each file changed, not the migrated text.
- None of the 14 hidden checks tests this case.

So the 7 write-failure fix commits of the hand reading match a real difference in behaviour. The gain is present only where the review ran (Codex with the skills), on one case that the hidden checks do not test, and it came with about twice the session time.

### Limits

- One task, 4 answers per cell, a project with no remote. A project with a remote is not tested. There the default's "Done means" line asks for CI and an independent review, and Codex without skills may then behave differently from this run.
- The task was at the ceiling in every arm, so the scored result cannot show a gain. The hidden checks do not score what a review fixes, and the 10 fix commits are on cases that they do not test.
- The gain comes from one probe scenario that was chosen after the run, with no rule set before it, and it is shown at 4 answers per cell on one task. A later session or a user could also find the defect in the answers without the review; that is not measured.
- The rig control was not rerun before E74, and no control exercises the no-skills option. The token figures include cached reads, and the usage of a subagent may not be counted (not verified).
- realnsk differs from real by more than the skills: one link-check scope line, and the Claude Code link to the skill descriptions. I do not think that line changes the cost. It is not tested.
- The subagent call is read from the call list, and its content is not visible. That the review caused the fix commits comes from the order of the calls and the commit messages.
- The Codex default medians in E73 and E74 agree (151 and 152 s, 617 and 703 thousand tokens), which supports the figure but is not an independent test.

### Reading

On this one task, for Codex, the skills give a trade. They made Codex run an independent review, and that review found and fixed a real SPEC violation (a partial migration on a failed write) that every other arm and client shipped: 7 of 8 answers with the skills kept the rule, 0 of 32 others did. The cost is about twice the session time (152 against 82 s in E74). The counted tokens are about 4 times as many, but most of that is cached input read again on each turn; without cached reads the difference is 18 %, which is not an effect by the rule's line. The scored result is the same in every arm (16 of 16 fully right here, 24 of 24 in E73), because the hidden checks do not test the case. The gain comes from one probe scenario chosen after the run, at 4 answers per cell. Claude Code read no skill and ran no review in any session, so for Claude Code the skills changed nothing measured. This is evidence for OQ-015, not a change to the default. It no longer points to a default without skills. It points to two questions: is the gain there when a scored check is set before the run, and why does Claude Code not use the skills with the same default? The next experiment, in the section above, asks both (R-362, Proposed).
