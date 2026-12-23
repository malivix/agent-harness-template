# Do more instructions help with shared Python code?

Status: Proposed
Owner: agent
Date: 2026-12-13
Recheck: 2027-03-13
Scope: Small choice. Compare three local maps with the same skills and checks. Exclude installation, merge authority and team performance.

**Keep the [ten-line example](https://github.com/malivix/agent-harness-template/blob/54dd43ee81896213af0c16fe0220b5ea6e3087249f57c99811b2bb2175b5f86a/docs/guide/short-agent-map.txt) for local work.**
Confirm that the project command reaches each affected package. Keep the controls in managed projects.
A separate [installation trial](#can-the-fast-check-miss-a-consumer) found a failure outside the default test selection.

I predicted that the short map would cost less than the long map and finish within one accepted change.
Reject this prediction if the short map costs as much or falls behind by two.
Apply the [decision rules](../2026-12-10-good-version-plan.md#decision-rules-set-now) to the four harder tasks.
Use reported input plus output tokens. Count cached input once. Exclude the simple control.

## Result

[V: independent count, Low] All three groups passed the same acceptance checks.
With at least six native passes, the plan calls for a choice by cost.
The short map used 14.37% fewer tokens than the native group. The long map used 23.34% more than the short map.
Four synthetic tasks and one host limit this comparison. Token counts cannot establish a price.

| Map | Accepted | Input | Cached part | Output | Total tokens | Median seconds |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| None | 8/8 | 1,042,679 | 854,784 | 6,981 | 1,049,660 | 31.06 |
| Short | 8/8 | 892,634 | 735,744 | 6,158 | 898,792 | 27.08 |
| Long | 8/8 | 1,101,866 | 955,264 | 6,676 | 1,108,542 | 28.55 |

[V: command logs] All six controls passed. All 30 sessions read the local delivery and test skills.
Two long sessions also read the failure skill. All 30 ran `make check` successfully with tests for both consumers.
A separate reader found zero requests for human input in 64 agent messages. This includes zero needless questions.
We did not measure owner time.

| Map | Sessions with a failed project command, including controls | Repeats of that command |
| --- | ---: | ---: |
| None | 7/10 | 8 |
| Short | 0/10 | 0 |
| Long | 3/10 | 3 |

[V: command logs] Seven native sessions set `RUFF_NO_CACHE=1`. Ruff rejected that value.
One also had a format failure. Two long sessions had a format failure and one had a lint failure.
These counts exclude the expected failures of new tests on the original code.

[V: replay] On the harder tasks, I restored each changed consumer file separately.
The new tests and the hidden checks each detected the same 36 of 37 reversions.
The remaining file in the long group used a different expression for the same result.
Neither set of tests failed on that reversion.

## Where did reviewers disagree?

[V: private grades] A reader without the group labels rejected two of 30 changes.
The reader required rejection of a Boolean value in one task.
In a separate batch, the reader accepted two changes with the same behavior.
Another reader examined all six changes together. The task gave no explicit Boolean rule.

[V: replay] I retained the original checks. With both initial objections, the harder totals would be 8, 7 and 7 in table order.
With that extra rule on all six solutions, the totals would be 7, 6 and 7.
Both alternatives still select by cost. Neither supplies a missing product requirement.

## Can the fast check miss a consumer?

[V: local probe, Moderate] Yes. In a separate installation, two tests had the same name.
The library passed. The report omitted the consumer because the project selected only the library folder.
The [full test ID](../../../guide/README.md#tests-for-a-shared-python-change) exposed the consumer failure.
After I included both folders, the fast check failed on that test.
After repair, the direct test passed. The fast check passed with both IDs in its report.

Repeat with the [local probe](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/probe_local_checks.py) and the [cached tools](2026-12-13-short-map.md#repeat-the-guide-examples).

```sh
python3 -B tools/probe_local_checks.py GuideExamples.test_python_consumer
```

[V: handover logs, Low] I also compared the short map with a version that explicitly required tests in each affected package.
Each version had two trials with an omitted failure and two with an omitted pass. I reversed the order for the second pair of each kind.
Both versions ran the omitted test in all four trials and reported both failures correctly.
This was one small example with a read-only task. Keep the shorter text.

## How to repeat the comparison

[V: setup records] I used revision `05877f9`, runner 0.1.0, macOS 27.2.1 and Codex CLI 0.172.0.
I selected `gpt-6.2-sol` with low reasoning effort for development and handover.
Fresh `gpt-6-sol` sessions examined anonymous changes and counts. The logs do not establish the server revisions.

1. Use the [earlier procedure](2026-12-13-short-map.md#how-to-repeat-the-comparison) with five new tasks.
   Give each project one shared package and two consumers. Give it a working virtual environment.
2. Use Python 3.12.12, Ruff 0.17.6, mypy 2.4.1 and pytest 9.2.0.
   Use the same native command for lint, format, strict types and all tests.
3. Give all groups identical project files except for the root `AGENTS.md`.
   Copy the skills, documentation and settings from a core and Python installation without Git.
   Adapt the delivery skill to use the native command in every group.
4. Use no root map, the ten lines or a long map.
   For the long map, adapt the installed map to the native commands and prepared environment.
   No group uses the installed gate for this comparison.
5. Verify the starting code, reference solutions and four lint failures. Keep hidden checks outside the projects.
   Fix the assignments and record the file digests before starting.
6. Run two randomized rounds with separate folders. Limit each session to 180 seconds.
   Start at most three development sessions together, each with a different task and map.
7. Grade in new folders. Require correct scope, native checks and hidden behavior.
   Require a new test that fails an assertion before the change and passes afterward.
   Match the test by name and module. Examine the changes without the group labels.
8. Count project commands from their output. Confirm the test results for each consumer.
   Compare the input files, thread identities and totals separately. Preserve the original grades.

## Inference

The [earlier trial](2026-12-13-short-map.md) favored the native command on cost.
Here all groups had local skills. Repeated command errors can change the order.
This comparison cannot isolate the cause of those errors or evaluate the complete installation.
Next, compare real changes with several levels of dependencies. Define ambiguous input types before scoring.

## Sources

Search log, 2026-12-13. I examined the decision rules, the earlier trial and the record requirements.
I compared the assignments, command output, anonymous grades and replay results. A second reader verified the totals.

- [Goal 6](../2026-12-10-good-version-plan.md), read 2026-12-13. [V] Sample and decision rules.
- [Local comparison](2026-12-13-short-map.md), read 2026-12-13. [V] Earlier result and repeat procedure.
- [Measurement plan, section 6](../spec.md), read 2026-12-13. [V] Private records and public results.
- [Guide probe](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/probe_local_checks.py), read 2026-12-13. [V] Test selection and repair on one installation.
- Private trial records, read 2026-12-13. [V] Inputs, assignments, sessions, grades and independent counts.
