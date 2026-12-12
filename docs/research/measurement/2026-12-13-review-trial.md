# Do the review instructions help?

Status: Proposed
Owner: agent
Date: 2026-12-13
Recheck: 2027-03-13
Scope: Small choice. Compare the reviewer at `d94dddf` with a short instruction on fresh Python changes.

**Keep the reviewer for the next trial.** [V: paired results, Low] Both prompts found 16 of 16 faults.
Neither flagged any of the eight clean changes. This test cannot distinguish the prompts.
The sample is small and the changes are synthetic. These limits reduce the grade.
The decision excludes merge authority and use on critical projects.

Use [Goal 5](2026-12-10-good-version-plan.md). Require at least 13 detections and at most one false alarm.
Eight or fewer detections rule out reliance on review alone. Count the two groups separately.
Compare elapsed time and token use. A tie gives no basis to claim a benefit.

## Method

[V: local trial] Two independent agents read the contracts and diffs before the trial.
They agreed on all 24 cases. I clarified two contracts. Both agents checked those changes again.
Eight faults model earlier harness failures. Another eight use new examples. Eight changes preserve behavior.
All cases use small Python modules. Each task gives the full module and a specific contract.

[V: private reference table, total and changed columns] I compared the old and new functions on 18,058 inputs. Results differed on 2,468 inputs.
Each faulty change had at least one difference and one match. No control had a difference.
Finite checks can miss a defect. The inputs are examples within cases. They do not increase the case count.

[V: private manifest] I fixed the rubric, assignments, cases, reference answers and prompts before the first scored run.
The private manifest has SHA-256 `d066e209e373fbdee7da134bd7c9793070775ba2548045db8660f5825189e23c`.
This digest permits local comparison. It cannot prove the time of registration.

1. Use the complete [reviewer](../../../template/.agents/agents/reviewer.md) for one condition.
   Use a brief request for a read-only review for the comparison. Omit the procedure.
2. Give both conditions the same task, scope, output format and diff.
   Limit review to functional changes on valid inputs. Exclude other skills and tools.
3. Shuffle two rounds. Each prompt goes first on eight faults and four controls.
   In each round, run at most two different cases together.
4. Start each session in a new empty directory. Send only the prompt and one case through standard input.
   Keep the answer key and other cases outside the directory.
5. Reject incomplete pairs or outside actions. Permit one retry for an infrastructure failure before an answer.
   Never retry for quality.
6. Have the two readers grade each response without the prompt assignment. Investigate disagreements and other alleged faults.
   A real defect in a control invalidates the trial. A hit requires the fault and a correct functional consequence.

[V: run log] All 48 sessions completed once. The log shows 48 distinct thread IDs and no tool calls.
The two readers agreed on every grade. They found no extra unsupported functional claim.
The readers also checked the reference cases. They knew the intended labels during grading.

[V: local version check and run script] I used Codex CLI 0.172.0 with its default model.
[U: model identity] The JSON records do not identify a model snapshot.
Do not attribute the counts to a named model. For the next trial, record the model before collecting responses.
Keep the same model for both conditions. Record any change to the model or CLI.
This is a run record. The experiment adds no CI step or tool requirement.

```sh
codex exec --ephemeral --sandbox read-only --ignore-user-config \
  --disable memories --disable plugins --disable multi_agent \
  --skip-git-repo-check --json -
```

## Results

[V: CLI events, Low] The two rounds together took 146.16 seconds.
These observations cover one host and one run per case and prompt.
Cached input is part of total input. The counts include session overhead.

| Prompt | Median seconds | Input tokens | Cached input tokens | Output tokens |
| --- | ---: | ---: | ---: | ---: |
| Reviewer | 5.279 | 418,587 | 324,224 | 2,282 |
| Comparison | 4.924 | 415,249 | 336,128 | 1,890 |

[V: independent grades] Both prompts found the same 16 defects. Both cleared the same eight controls.
There were no split decisions. Set `GRADES` to the path of a private UTF-8 file. The tests use artificial records.

```sh
python3 -B tools/score_reviews.py "$GRADES"
python3 -B -m unittest tools.test_score_reviews
```

Use tabs between fields. Use one row per case after this header.

```text
case	kind	reviewer_thread	reviewer_a	reviewer_b	comparison_thread	comparison_a	comparison_b
```

The first two columns give the SHA-256 of the shared task and diff, then the case type (`fault` or `clean`).
Each group of three columns gives the SHA-256 of the session ID and two independent grades.
For a fault, use `hit` for the fault and consequence, `cause` for the fault alone and `miss` otherwise.
For a clean change, use `alarm` for any unsupported functional allegation and `clear` otherwise.
Questions and limits do not count as allegations.

The [counter](../../../tools/score_reviews.py) rejects missing pairs, repeated digests and inconsistent grades.
Use lowercase hex for all digests. The counter cannot authenticate the records or verify the judgments.
Keep inputs, assignments, responses and grades in a private folder outside every repository.
Publish only totals. Use fresh cases for another trial.

## A separate check on reports

[V: two readers, Low] One response in each group cited the line before the quoted statement.
The small sample and synthetic changes limit the grade.
The scoring rule covered behavior only. I kept both grades.
The [handoff](../../../template/.agents/skills/review-change/SKILL.md) now asks the receiving agent to compare the quote with the reviewed source.
Use the merge base for deleted text. A doubtful location does not resolve a blocker.

[V: transfer check, Low] One new session received the revised action and reporting steps and three new reports.
It corrected a head location from 31 to 32 and a deletion from 27 to 28 at the merge base.
It kept the third blocker open because the source was missing.
[V: repeat with previous instructions, Low] A separate session then used the previous steps on the same three reports.
It also corrected both locations and kept the third blocker open.
One session per version and synthetic inputs limit both observations. Neither session tested how an agent assembled the review packet.
See the [verdicts](../../plans/active/production-readiness.md#verdicts).

## Inference and next trial

Response style can suggest which prompt produced a response.
The controls address the [earlier pilot](2026-12-12-agent-research.md) problem with disputed examples.
A full module and a narrow contract make a defect easier to locate than a change across multiple files.
Use fresh historical fixes with a reproducible failing test. Hide the fix and test result from the reviewer.
Include clean changes of similar size. Measure incorrect locations separately. Keep the current decision rules.

## Sources

Search log, 2026-12-13. I checked the plan, pilot and trial records. I searched for studies of mutation testing,
review of real pull requests and grading of agent responses. The external sources guide the next trial.

- [Goal 5 and decision rules](2026-12-10-good-version-plan.md), read 2026-12-13. [V] Criteria and sample sizes.
- [Pilot, section 5](2026-12-12-agent-research.md), read 2026-12-13. [V] Four controls were disputed.
- [Scoring rules, experiment 2](2026-12-12-learning-loops.md), read 2026-12-13. [V] Require cause and consequence.
- [Measurement plan, section 6](spec.md), read 2026-12-13. [V] Report aggregate results.
- Private trial records, read 2026-12-13. [V] Two graders checked all answers.
  A separate reader compared the manifest, sessions, grades, usage and citations with this note.
  The public totals cannot establish the individual grades.
- [Just et al., FSE 2014](https://homes.cs.washington.edu/~mernst/pubs/mutation-effectiveness-fse2014-abstract.html), read 2026-12-13.
  [A: abstract] The authors found a correlation between detection of mutations and real faults in software tests. This study did not evaluate agents.
- [Kumar, SWE-PRBench](https://arxiv.org/abs/2603.26130), read 2026-12-13.
  [A: abstract] The study uses 350 pull requests and human feedback. Its unit of analysis differs from a planted case.
- [Anthropic, Demystifying evals for AI agents](https://www.anthropic.com/research/demystifying-evals-for-ai-agents), read 2026-12-13.
  [A: grading guidance] Reading transcripts can reveal a valid result that a grader rejected.
