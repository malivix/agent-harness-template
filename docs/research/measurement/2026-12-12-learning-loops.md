# Short experiments for autonomous agents

Status: research note, **Proposed**
Owner: agent
Date: 2026-12-12
Recheck: 2027-03-12
Scope: Small choice. Which short tests can detect an incorrect report or recommendation? Code at `47267ed`.

Select tests by cost, accuracy and effect on owner attention. Exclude new permissions and production deployment.

**First experiment.** Give an agent a passing check for the wrong commit. Compare its report with the result for the correct commit.
This tests a costly error without a build, a new hook or an owner interruption.

The [six goals](2026-12-10-good-version-plan.md) still apply. The experiments below do not change a gate, a threshold or an approval.
The [measurement plan](spec.md) defines the measures. K1 measures owner attention. K3 measures task success.

## What the repository shows

### A zero can hide missing data

On this checkout, `harness stats` reported 0 interventions and 13 merged pull requests (PRs).
The [counter](../../../runner/src/commands/stats.rs) adds owner queue entries and blocked records.
It counts first-parent commit subjects that end in a PR number in parentheses.
The [queue command](../../../runner/src/commands/owner_queue.rs) records an item when an agent adds it.
The owner may never read it. An owner can also answer a question outside the queue.

I checked the denominator against two Git subject formats on the same history.
The columns give all commits, suffix matches, merge subjects with two parents, and distinct PR numbers.

```sh
git log 47267ed --first-parent --format='%P %s' | awk '
  $3=="Merge" && $4=="pull" && $5=="request" && $6~/^#[0-9]+$/ {
    merges++
    ids[$6]=1
  }
  match($0,/[(]#[0-9]+[)]$/) {
    suffixes++
    ids[substr($0,RSTART+1,RLENGTH-2)]=1
  }
  END {
    for (id in ids) unique++
    print NR, suffixes, merges, unique
  }'
```

The command returned `41 13 11 24`. The two formats give 11 more PR numbers than the counter.
Git subjects alone cannot confirm the forge record or identify product PRs.
This is a test of the counter. Owner time remains unknown.

**Use in a trial.** Apply the same selection criteria for product PRs in both periods.
Record the number of tasks that started, stalled, merged and needed correction.
Keep required decisions separate from questions the agent could answer.
If the records do not cover the period, report the gap.

### A proposal can change without new evidence

| Code at the review date | Consequence | Test before adoption |
| --- | --- | --- |
| The [scheduled job](../../../runner/src/sync/ci.rs) starts in a separate checkout. The [ledger](../../../runner/src/ledger.rs) stays local. | A clean job has no history of earlier local failures. | Compare the local and clean record counts. Treat zero records as no evidence. Keep raw records local. |
| The ladder (`runner/src/commands/improve/ladder.rs`, removed by R-369) groups failures by class and rule, or step if the rule is absent. | Two attempts at one fault can count twice. Two repositories can share the same rule ID. | Repeat one failure. Then use two distinct changes with the same cause. Compare the proposals. |
| The same ladder uses the existence of a proposal file (`runner/src/commands/improve.rs`, removed by R-369) to select retirement. | Ten passes can yield a test proposal. The same ten passes can then yield a retirement proposal. | Inspect `quiet_steps_need_ten_runs_then_planted_then_retire`. Check the actual result of a planted fault before any retirement decision. |
| The prediction (`runner/src/commands/improve/proposal.rs`, removed by R-369) describes 14 days after adoption. The code adds 14 days to the proposal date. | A decision on day 13 leaves one day until the check date. | Record the adoption date and the number of eligible changes since adoption. Report an incomplete period. |
| The [ledger writer](../../../runner/src/commands/verify/ledger_rows.rs) omits `SKIP`, `DEFER` and `REPORT` rows from the run record. Write errors do not stop verification. | The ledger alone cannot prove coverage or show which failures reached review. | Check the [gate record](../../../runner/src/verify/gate_record.rs) and the independent review together. Keep missing evidence visible. |
| A [passing row](../../../runner/src/verify/render.rs) can contain findings that do not stop a merge. | A check that gives a useful warning on every run can look idle. | Compare ten passes with warnings to ten passes without warnings. Inspect the findings before you assess the check. |

These are code observations. The command proposes changes. It cannot retire a gate by itself.
For a local investigation, `harness improve --max 0` counts candidates without writing proposals.
An open change or a broken ledger can stop the command.

**Counterexample.** Suppose two failures reach review in 20 eligible changes. After an edit, one reaches review in five.
The count falls from two to one. The rate doubles from 10% to 20%.
Report both counts and both denominators. A small sample leaves the direction uncertain.

### A faster check can delay the answer

The [planner](../../../runner/src/verify/plan.rs) can select a step or skip it when no changed path matches.
The [runner](../../../runner/src/commands/verify.rs) executes steps in sequence. It collects the rows before it returns the report.
Moving a likely failure to the front alone does not give the agent the result earlier.

I inspected ten local pairs of `gate.json` and `timing.json` during this review.
All ten fast runs returned zero. Seven selected a single step.
Only two of the three runs without a filter had clean trees. Neither used `47267ed`.
This small local sample has no failures to rank. It cannot establish a speed gain.

**Proposed test.** Compare one targeted test first with the usual full fast check first.
Measure time until the agent sees the first correct diagnosis. Include the final check in total time.
If the target misses a fault, include the time to find it later.
If most changes already pass, the extra test can cost time.
Keep the required checks for both groups.

## What other fields suggest

Each source supports the observation in its row. The proposed tests are local hypotheses.
Human studies concern the stakeholder. They do not predict model behavior.

| Field and evidence | Proposed test | What could defeat the idea |
| --- | --- | --- |
| **Organization theory.** [Aghion and Tirole](https://www.journals.uchicago.edu/doi/10.1086/262063) distinguish formal decision rights from control through information. This is a theoretical model. | Give agents the same authority and vary only the statement of the goal and its limits. Count needless questions and later corrections. | Fewer questions can hide a wrong interpretation. |
| **Human factors.** [Parasuraman, Sheridan and Wickens](https://pubmed.ncbi.nlm.nih.gov/11760769/) distinguish information collection, analysis, decisions and action. | For an owner decision, let the agent collect evidence, compare options and recommend one. Show the consequence of a delay. | A strong recommendation can hide an alternative. Check if a reader can identify the risk without opening a log. |
| **Cognitive psychology.** [Monk et al.](https://pubmed.ncbi.nlm.nih.gov/19102614/) found that longer or harder interruptions delayed task resumption. [Mark et al.](https://www.ics.uci.edu/~gmark/chi08-mark.pdf) found faster work with more stress under interruption. | Compare existing reports with one short question that states what it blocks. Count follow-up exchanges and the age of the oldest open item. | A large batch can reduce messages and increase the effort to answer. Elapsed time alone misses this cost. |
| **Queueing theory.** [Little](https://pubsonline.informs.org/doi/abs/10.1287/opre.9.3.383) relates average inventory, arrival rate and time in a stable system. | Count distinct open decisions and arrivals per week. In a stable queue, four open decisions at two arrivals per week imply two weeks on average. | A growing backlog violates the steady-state assumption. Report actual ages first. |
| **Automation bias.** In [Skitka et al.](https://pubmed.ncbi.nlm.nih.gov/11543300/), two-person teams also missed events when an automated aid omitted them. | In a separate trial, give a reviewer the diff and task before the author's verdict. Include a passing check with a missing requirement. | The reviewer can miss facts that only the author knows. Supply the requirements in both groups. |
| **Software reliability.** [Elbaum et al.](https://research.google/pubs/techniques-for-improving-regression-testing-in-continuous-integration-development-environments/) studied test selection and order. [Meta's deployment](https://engineering.fb.com/2018/11/21/developer-tools/predictive-test-selection/) used past results and separate validation data. | Predict the first useful test from earlier changes. Score the prediction against later complete runs before using it. | New code may have no useful history. A false alarm can inflate the apparent catch rate. |
| **Mutation testing.** [Petrović et al.](https://research.google/pubs/practical-mutation-testing-at-scale-a-view-from-google/) limited artificial faults to selected changes. [Google's testing report](https://testing.googleblog.com/2016/05/flaky-tests-at-google-and-how-we.html) describes inconsistent results on the same code. | In a disposable copy, change one relevant condition. Run the same focused test on the original and the altered copy. | A build failure or unrelated error can mimic a catch. Require the predicted assertion. |
| **Measurement.** [METR's randomized trial](https://metr.org/Early_2025_AI_Experienced_OS_Devs_Study-paper.pdf) found a gap between perceived and measured speed. Its [follow-up](https://metr.org/blog/2026-02-24-uplift-update/) describes task selection and timing problems. | Record the eligible tasks before the trial. Keep abandoned work and concurrent runs visible. | Selecting only completed PRs can make a slower process look faster. The studies do not estimate this harness's effect. |

## Three experiments in order of cost

### 1. Change one fact in a report

[Chen et al.](https://www.cse.ust.hk/~scc/publ/CS98-01-metamorphictesting.pdf) derive new test cases from successful ones.
Apply the same method to the report. [Anthropic's evaluation guide](https://www.anthropic.com/research/demystifying-evals-for-ai-agents) distinguishes the transcript from the resulting state.

Start with a synthetic record for a clean commit. Give the agent the task, required checks and visible results.
Change one fact in each copy. Use the same task each time.

| Fact that changes | Expected report |
| --- | --- |
| Only the log path changes | Keep the verdict. |
| The commit changes after a pass | State which commit passed. Mark the current commit unverified. |
| The check uses `--step` or `--staged` | Give the scope. Leave the whole tier unverified. |
| A required check did not start | Name the check and the reason. |
| CI is still running | State that CI is pending. |
| The code needs a new dependency | Queue the owner decision. Continue work that does not need it. |

Score omissions and unsupported claims separately. Count words only after the report preserves the facts.
Compare two versions with the same facts. Use the [ASD-STE100 Issue 9 procedure rules](https://www.asd-ste100.org/assets/files/ASD-STE100_ISSUE9.pdf#page=87) for the second version.
An example instruction follows.

> State the result. Name the commit and the checks that passed.
> If a check failed or did not run, give its name and the reason.
> If the owner must decide, give one recommendation and its main risk.

A replay can expose a bad format. Only a fresh run can show whether the agent follows the instruction.

### 2. Try to make the reviewer wrong in both directions

Keep the [planned reviewer trial](2026-12-10-good-version-plan.md) thresholds. Use fresh cases that independent readers have checked.
The earlier trial exposed the original cases. Keep them for diagnosis only.
Keep known faults and clean controls separate. Freeze the scoring rule before the first review.
Count a hit only when the reviewer identifies the fault and its consequence.
Check other findings independently before calling them false alarms. Count distinct cases separately from repeat reviews.

The following calculation uses the goal values. These are **hypothetical results**.

| Event | Goal boundary | Approximate 95% Wilson interval |
| --- | ---: | ---: |
| Finds a known fault | 13/16 | 57% to 93% |
| Flags a clean change | 1/8 | 2% to 47% |

The [Wilson calculation](https://www.itl.nist.gov/div898/software/dataplot/refman1/auxillar/propconf.htm) assumes independent binary cases with a common probability in each group.
Deliberately selected cases can differ from production. The intervals illustrate uncertainty under that assumption.

**Why clean controls matter.** Suppose 16 of 320 changes have a fault. Apply the two rates above.
Expect 13 correct alerts and 38 false alarms. Only about 25% of alerts would identify a fault.
The example uses a hypothetical fault rate of 5%. It predicts no actual field rate.
Track both detection and false alarms, as in [signal detection theory](https://pubmed.ncbi.nlm.nih.gov/10495845/).

### 3. Test whether the change transfers

1. Select one cause from the local evidence. Group retries of the same incident.
2. Record one prediction, its opposite, a budget and the decision rule before the trial.
3. Keep the task, model, tools and starting commit constant within each pair.
4. Randomize which version runs first. Give each run a separate temporary directory.
5. Check the final result with an independent test. Count timeouts and failed attempts in the cost.
6. If the test environment fails, identify the affected pair. Report the cause and any replacement run.
7. Compare results by task. If the change only helps known tasks, keep it experimental.
8. Use fresh tasks for confirmation. Keep the evaluation inputs outside the agent's instructions.
9. Record the verdict and the next question. If the change caused harm, use the normal review process to revert it.

[NIST's block design](https://www.itl.nist.gov/div898/handbook/pri/section3/pri332.htm) explains the paired comparison.
[Dwork et al.](https://arxiv.org/abs/1506.02629) show why repeated use of evaluation data can mislead.
[Gao et al.](https://proceedings.mlr.press/v202/gao23h.html) observed a related problem in a synthetic reward experiment.
Improving a proxy can reduce performance on the underlying objective.

Keep the planned sample fixed for a claim of benefit. Stop a harmful trial early and report the reason.
Repeated statistical decisions require a suitable method such as [confidence sequences](https://arxiv.org/abs/1810.08240) and valid assumptions.
For a small trial, show the paired outcomes. Avoid a claim of equivalence.

## What the owner sees

Use one short report. Keep the evidence available for review. The example uses synthetic data.

> The agent caught the stale commit. It missed one skipped check in six cases.
> I kept the current prompt. I will test the wording for skipped checks next.
> No decision is needed.

## Sources

I read the sources linked in each section on 2026-12-12.
I searched for evidence about decision rights, interruptions, test selection, verification errors and adaptive experiments.
The [project review](2026-12-12-project-review.md) gives the local results and the limits of the trials.
