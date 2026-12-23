# Production readiness: status

Status: active
Owner: agent
Date: 2026-12-23

**Keep use experimental.** Local results support more trials. There is no evidence yet for critical projects or large teams.

This page replaces a long trial log. The log, with every method, table and repeat command, is at
https://github.com/malivix/agent-harness-template/blob/719c3d4/docs/plans/active/production-readiness.md.
The agent experiments are in the [findings](../../research/findings.md).

## Goal

Make the harness dependable for teams, and help Codex and Claude Code reach a verified repair with less waiting,
reading and owner intervention. Accuracy comes first, then speed, then shorter text. Drop a change that misses a
fault, gives a false pass or moves the work to another job.

## The six agreed goals

The owner agreed to these [goals and tests](../../research/measurement/2026-12-10-good-version-plan.md#1-what-a-good-version-is) on 2026-12-10.

| Goal | What was measured | What is missing |
| --- | --- | --- |
| Installs cleanly | Rust, Python and TypeScript projects each reached a passing check in under 5 minutes, twice, on one Mac (33 to 218 s). Each planted fault turned the check red. | Other systems. A real adopter. |
| CI works | Generated workflows pass locally, and this repository uses its own. | The first pull request of a new adopter. Proof that GitHub stops an unapproved merge. |
| Agents work alone | Four local retries needed no owner question. | 10 merged pull requests in one real project, with a count of needless questions. |
| Reports are honest | Repeat reports cited the gate. In one adopter, two pull request texts had stale CI claims. | The same 10 pull requests, with saved records. |
| Review catches bugs | 16 of 16 known faults and 1 of 8 false alarms, on excerpts. | Whole pull requests, judged by a separate team. |
| Small, and worth its cost | The default install is 42 files and 7,841 words (R-343), under the 15,000-word limit. On four small tasks it gave the same result as eight lines of text. | A task where the runner or the skills change the result. Claude Code with skills and the reviewer agent. |

## Open risks

| Risk | Evidence | Where it is tracked |
| --- | --- | --- |
| A configured rule does not prove enforcement. | In one adopter, 3 of 5 merges bypassed the required check. | Ask the owner of the project to check bypass access. |
| A merge can land before CI passes. | In one adopter, only 3 of 10 merges had a pass on the matching base before the merge. | Goal 2 |
| A pull request can edit its own workflow or policy. | Path findings are reports (R-189, owner). | Review. Projects can require code owners. |
| A process that survives a timeout can change a later result. | A later run passed on broken input and saved a snapshot. | OQ-008. Retry in an isolated folder. |
| Python can pass on stale bytecode after a rapid edit or restore. | Both consumers passed; a new cache showed both failures. | OQ-009 |
| A test step can inherit an old JUnit report. | Six retries without a report inherited a pass. | OQ-010. Use `{junit}` or `{nextest-junit}`. |
| Concurrent runner suites in one checkout can delete each other's fixtures. | Seen in this repository. | OQ-003 |
| `init` can write files and then stop on a bad kept setting. | Eight tracked files changed before the stop. | OQ-006. Run the check in the guide first. |
| Unit paths with spaces break the generated CI setup. | Python and TypeScript jobs failed. | OQ-007 |
| Test discovery has no deadline of its own. | A stalled list can use the rest of the CI job. | OQ-012 |
| A shared Cargo input can break a member that `verify fast` skips. | Workspaces with a root package only. | OQ-005. Use `--all-units`. |

The [owner queue](../../owner-queue.md) has the proposed answers.

## What else was measured

| Question | Result |
| --- | --- |
| What does CI wait for here? | In three pull requests the fast job took 133 or 134 s and the full job 62 to 74 s. Removing the full build saves worker time, not waiting time. |
| Do two parallel test suites help? | One Linux pair: 82 against 90 s, for 19 % more CPU time. Keep one job (R-299). |
| Does a timeout block the next check? | It did. A process group per CI program fixed it on Linux and macOS (R-191). |
| Can a passing gate hide a missing test? | Yes, with an incomplete test list or report. The runner now returns UNKNOWN or fails (R-99, R-230, R-245, R-247). |
| Can CI judge the wrong merge? | Yes, when the target moves between passes. One target commit per pass fixed it (R-305, R-306). |

## Next steps

1. Repeat E74 for Claude Code with the Skill and Agent tools on. This decides OQ-015.
2. Follow the first pull request of a new, authorized adopter on GitHub. Record only counts that its team permits.
3. Count questions and contradicted claims over 10 merged pull requests in one real project.
4. Test the reviewer on whole pull requests with an independent judge.
5. Finish or drop the open steps of the [feedback plan](2026-12-15-feedback.md).

Write the prediction and the sample size before each trial. Use public or synthetic examples here, and keep adopter
data in the adopting project. A skipped, deferred or unmeasured check is not a pass.

## Progress

- 2026-12-23. Replaced the trial log with this page. No trial ran. Next: step 1.
