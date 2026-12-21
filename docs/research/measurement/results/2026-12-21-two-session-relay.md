# Two sessions on one issue: does the default help the second agent?

Status: **Proposed**
Owner: agent
Date: 2026-12-21
Recheck: 2027-03-21

E71 is the first test of work that spans two sessions. On this task, all three arms gave a correct final result in 23 of 24 answers. The one wrong answer (no text, Claude Code) comes from a choice made in session 1, not from a break in the handover. The eight lines and the full default made both clients commit in session 1 and made most session 1 agents name the remaining work in the repository. With no text, nobody did either. The task was at the ceiling, so it does not separate the arms (R-360, Proposed). In session 2, Codex with the full default did not commit. E72 changed the default's "Done means" line, and Codex then committed in session 2 in 4 of 4 answers, at the cost of a review step that it now ran (R-361, Proposed).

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

A relay where session 1 is cut off in the middle of its work, for example by a time limit, so that the second agent meets a half-done state: changed files, no commit, and a convention only partly in the code. Set the rule before the run, with a pass mark for session 2 that does not depend on the first session finishing. Record the session 2 commit outcome as a measure from the start.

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
