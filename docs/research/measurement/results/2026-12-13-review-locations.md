# Can a reviewer find the defect and cite the right line?

Status: **Proposed**
Owner: agent
Date: 2026-12-13
Recheck: 2027-03-13
Scope: Local fact check on eight Python refactors at `1f24b6a`, template 0.1.0, macOS.

**Verify the quote before acting on a location.** [V: resolved sheets and replay] The two prompts each found 15 of 16 faults after grading.
Of 34 citations, 13 gave the wrong line. The [lookup](https://github.com/malivix/agent-harness-template/blob/719c3d4/template/.agents/skills/review-change/SKILL.md#locate-a-quote)
found all 13 in their files. Two other quotes appeared on more than one line.
The counts give no reason to grant merge authority or prefer one prompt.

[V: private registration] We used the [decision rule](../2026-12-10-good-version-plan.md#1-what-a-good-version-is)
of at least 13 hits and at most one false alarm.
We measured line accuracy separately. Each hit needs the defect and a correct functional consequence.
This trial informs how to check a citation. It excludes historical changes and comparisons between teams.

## What we measured

1. Extract code from a project tool to a second module. Keep the extraction as a control.
2. Make two separate changes to that extraction. Give each version one fault.
3. Run a focused test on each fault. Require failure at the intended assertion.
   Run the corresponding suite on each clean extraction. Ask two separate readers to check the cases.
4. Give each session the same task and diff as its pair. Include the relevant caller code.
   Compare the complete [reviewer](../../../../template/.agents/agents/reviewer.md) with a short review request.
   Keep the output format the same. Withhold the tests, grades and intended result.
5. Shuffle two rounds of 24 sessions. Start each prompt first on eight faults and four controls.
   Run at most two sessions together. Keep the same refactor out of each concurrent pair.
6. Grade each response twice. Hide the prompt assignments. Give each grader a different order.
   Use [separate sheets](../2026-12-13-review-trial.md#score-a-new-trial-with-separate-grade-files).
   Keep the first grades and investigate any disagreement.

[V: private test logs] The eight control suites passed. Each of the 16 variants failed its target test.
The first choice of test for one variant checked execution. It missed evidence of compilation.
We added a compilation case before registration. In a separate copy we removed only the check for an unexpected compilation.
All 67 previous tests passed. The [new test](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/test_probe_cargo_scope.py) failed. All 68 passed with the check present.

[V: registration and CLI events] Codex CLI 0.172.0 requested `gpt-6-sol` with low reasoning effort.
The service snapshot is **unverified**. Each session used an empty folder and read-only access.
The 48 sessions had distinct thread IDs, one answer each, no tool calls and no retries.
The two rounds took 164.83 seconds. Cached input is part of total input.

| Prompt | Hits | False alarms | Exact citations | Median seconds | Input tokens | Cached | Output tokens |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Reviewer | 15/16 | 0/8 | 10/17 | 5.19 | 410,781 | 307,200 | 3,792 |
| Short request | 15/16 | 0/8 | 11/17 | 5.13 | 404,867 | 337,920 | 3,210 |

## How we resolved the grades

[V: original sheets] The graders agreed on 47 of 48 responses. The [counter](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/score_reviews.py)
stopped on the disagreement. Both gave the reviewer 15 hits. They gave the short request 14 and 15 hits.

[V: direct replay] A response described another input that could expose the fault.
We ran the input against both versions. The control rejected it. The faulty version accepted it.
Two new readers saw both responses for that case in opposite orders, with the additional result.
Both counted the disputed response as a hit. We applied their decision only to the disputed grade.
They split on the other response. The original graders had both counted that response as a miss.
We kept that grade. Changing it would give the reviewer 16 hits.

[V: resolved sheets] Both prompts found 14 faults. Each found one that the other missed.
The comparison covers eight groups, with two related faults and one control per group.
The evidence cannot establish a difference between the prompts.

## How we checked the locations

[V: private replay] Two answers gave two citations each. We counted each citation.
We removed outer code delimiters and checked each literal quote at the reported line of the proposed file.
Then we saved each proposal in Git and ran the new lookup for all 34 citations.
In each of `sh`, Bash and Zsh, the lookup returned 32 unique lines and refused two ambiguous quotes.
Both ambiguous quotes matched the reported line as well as another line.
All three replays together took 7.71 seconds including repository setup.

The old instructions already required checking each quote. The new example automates one part of that check.
We did not compare the time or accuracy of people following the two procedures.

1. Run `python3 -B -m unittest tools.test_probe_local_checks.ReviewQuoteTest`. Expect `OK`.
   The public tests use other inputs. They include a deletion, an edited working copy and a repeated quote.
2. Run `python3 -B -m unittest tools.test_probe_cargo_scope.Evidence.test_root_only_with_a_consumer_build`. Expect `OK`.
3. For another comparison, use new changes. Keep both grade sheets and record any resolution separately.

## Inference and limits

**Low confidence.** Both prompts met the numerical goal on this sample.
The cases use real code with planted defects. They are related, and we ran each pair once.
We still need historical defects, larger changes and an independent team.
The lookup checks location only. It cannot confirm the reviewer's interpretation.

## Sources

- [Decision rules](../2026-12-10-good-version-plan.md#1-what-a-good-version-is), read 2026-12-13.
- [Trial procedure](../2026-12-13-review-trial.md#score-a-new-trial-with-separate-grade-files), read 2026-12-13.
- [Reviewer](../../../../template/.agents/agents/reviewer.md) and [counter](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/score_reviews.py), read 2026-12-13.
- [Cargo tests](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/test_probe_cargo_scope.py) and [lookup tests](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/test_probe_local_checks.py), read 2026-12-13.
- [Lookup](https://github.com/malivix/agent-harness-template/blob/719c3d4/template/.agents/skills/review-change/SKILL.md#locate-a-quote) and private replay records, checked 2026-12-13.

We kept the private registration, session records, grades and replay logs outside the repository.
The SHA-256 values identify the private files. They cannot establish registration time or reproduce a grade.

| File | SHA-256 |
| --- | --- |
| Registration | `55519085485bddc15a0c99c5a8c0651407d1267e1484b1aec0e8d1d3e26ffa37` |
| Assignments | `06236322c48dace550064dd837b62bf62b7102c6c531e936267bdaa3127eb584` |
