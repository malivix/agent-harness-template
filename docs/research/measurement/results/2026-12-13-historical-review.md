# Can the reviewer find faults from project history?

Status: **Proposed**
Owner: agent
Date: 2026-12-13
Recheck: 2027-03-13
Scope: Local fact check on Python excerpts with the reviewer at `c4d8197`, template 0.1.0, macOS.

**Keep checking the caller and the cited line.** [V: paired results, Low] Each prompt found all 16 faults.
Both flagged the same one of eight controls. Seven of 38 citations gave the wrong line.
We used [Goal 5](../2026-12-10-good-version-plan.md#1-what-a-good-version-is) to decide whether to keep testing the reviewer.
It requires at least 13 hits and at most one false alarm.
The trial excludes whole pull requests, team performance and merge authority.

## What we tested

[V: test logs and private registration] We selected eight pairs of development commits for five tools.
Each pair includes a repair and its parent. These faults existed before review finished.
The trial cannot show how often a fault reaches the default branch.

1. Run a focused regression test from the repair against each version. Isolate a subcase when necessary.
   Require a failure at the intended assertion on the parent and a pass on the repair.
   We excluded one candidate that passed on both versions.
2. Select 16 failing examples. Use eight repaired examples as controls.
   Show functions from the original files as additions. Keep their line numbers.
   Give a narrow task for each excerpt. Omit the repair history, tests and expected outcome.
3. Have two readers check the tasks and answers. Both confirmed all 24 cases.
   Save the cases, prompts, schedule and grading rules before starting the reviews.
4. Compare the full [reviewer](../../../../template/.agents/agents/reviewer.md) with a short request.
   Give both the same task, excerpt and output format. Start each prompt first on eight faults and four controls.
   Run at most two sessions together, each in an empty folder with read-only access.
5. Give two graders the reference answers and responses in different orders. Hide the prompt assignments.
   Count a hit only for the defect and a correct functional consequence. Check locations separately.

## Results

[V: session records and grade sheets] The graders agreed on all 48 responses.
The original [counter](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/score_reviews.py) at `c4d8197` and the revised counter gave the same totals.
All 48 sessions had different identifiers. None used a tool or needed a retry.

| Prompt | Hits | False alarms | Exact citations | Median seconds | Input tokens | Cached | Output tokens |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Reviewer | 16/16 | 1/8 | 16/19 | 6.7605 | 384,480 | 323,840 | 4,228 |
| Short request | 16/16 | 1/8 | 15/19 | 6.983 | 378,532 | 330,624 | 4,845 |

[V: CLI events and local timer] The two rounds took 182.72 seconds. Input includes cached tokens.
Codex CLI 0.172.0 requested `gpt-6-sol` with low reasoning effort. The service snapshot is **unverified**.

[V: caller replay] Both prompts assumed an input outside the stated precondition.
The caller rejected that input. We also tried the corresponding fault in the other input.
The caller rejected that case and accepted the valid pair. We kept both false alarms.

[V: location replay] Four answers cited two locations each. We checked each literal quote against the full file.
The first replay stopped when two cases used identical file content. We allowed an empty commit and repeated the location check.
The [lookup](https://github.com/malivix/agent-harness-template/blob/719c3d4/template/.agents/skills/review-change/SKILL.md#locate-a-quote) found all 38 quotes uniquely in each of `sh`, Bash and Zsh.
The median of 114 calls was 62.5 ms, rounded to one decimal place. This timing includes shell startup.
It excludes repository setup and any assessment of the finding.

## Can a correction change an agreed grade?

[V: separate synthetic trial] Two replacement sheets changed the same two agreed grades.
The ordinary counter accepted 14 hits in place of 12. Both sheets still agreed.
That difference crosses the target. It did not occur in the historical trial.

[V: local replay] The [resolution check](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/score_reviews.py) rejected the replacement sheets.
We also replayed the one disagreement from the [two-file trial](2026-12-13-review-locations.md#how-we-resolved-the-grades).
The check reproduced all four output lines from the original grades and the two decisions.
We calculated the original grade digests for this replay. They cannot establish what the files contained at grading time.

### Repeat the resolution check

**Proposed.** Use this procedure only after a disagreement in the [separate grade files](../2026-12-13-review-trial.md#score-a-new-trial-with-separate-grade-files).

Use separate regular files. Each input must fit in 8 KiB. All 24 pairs fit in one trial.

1. At grading time, save the SHA-256 of each original file separately. Use the assignment digest command on each grade file.
   Set `SHA_A` and `SHA_B` to those recorded values. Keep `A` and `B` unchanged.
2. Investigate the disputed answers. Give two new readers the evidence without the prompt assignments.
   Set `C` and `D` to their separate grade files. Use the same header and one row for each disputed thread only.
3. Run this command. Expect the same four output labels as for `--blind`.
   If the readers disagree, keep the dispute open.

   ```sh
   python3 -B tools/score_reviews.py --resolved "$DIGEST" "$ASSIGNMENTS" "$SHA_A" "$A" "$SHA_B" "$B" "$C" "$D"
   ```

4. To check the tool without trial data, run `python3 -B -m unittest tools.test_score_reviews`. Expect `OK`.

## Inference and limits

**Low confidence.** The tasks identify a specific condition. Some cases share code or a cause.
We ran each pair once. These limits make the result indirect and imprecise.
Both prompts met the target here. The tie gives no basis to prefer one.
Repeat with complete changes and an independent team. Use fresh cases.
A matching quote confirms a location only. File checks cannot establish who graded a response or confirm a judgment.

## Sources

- [Decision rules](../2026-12-10-good-version-plan.md#1-what-a-good-version-is), read 2026-12-13.
- [Trial procedure](../2026-12-13-review-trial.md#score-a-new-trial-with-separate-grade-files), read 2026-12-13.
- [Reviewer](../../../../template/.agents/agents/reviewer.md) and [lookup](https://github.com/malivix/agent-harness-template/blob/719c3d4/template/.agents/skills/review-change/SKILL.md#locate-a-quote), read 2026-12-13.
- [Counter](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/score_reviews.py) and [tests](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/test_score_reviews.py), read 2026-12-13.
- [Prior dispute](2026-12-13-review-locations.md#how-we-resolved-the-grades) and private replay records, checked 2026-12-13.

We kept all cases, answers, grades and logs outside the repository. These SHA-256 values identify the private records.
They cannot prove registration time or reproduce a grade.

| File | SHA-256 |
| --- | --- |
| Registration | `26faaf79327c0184a4b5f42205911c74c486c22f2276f38ea62d5a1bec140ae4` |
| Assignments | `50eae15f72108ec96d397ab9b10bf53737740848592911435529a0048235cf5b` |
