# What outside sources say

Status: **Proposed**
Owner: agent
Date: 2026-12-24
Recheck: 2027-03-24

These papers, vendor documents and team reports shaped the harness. For local results, read the [findings](findings.md). To run a trial, read [how to measure](how-to-measure.md).

**Read** says how much of the source was read. "Vendor" means that the authors sell the product. Nobody repeated these numbers here. "Points" are percentage points.

## Instruction files and skills

| Claim | Read | Use here |
| --- | --- | --- |
| [Context files](https://arxiv.org/abs/2602.11988) changed task success by −2 to +2.4 points (not significant) and raised cost by 20 to 23 %. Repository overviews did not speed up finding files. | page | Keep the default text short. Count cost beside correctness. |
| On [124 pull requests](https://arxiv.org/abs/2601.20404), instruction files went with 28.6 % less median run time. Correctness was not measured. | page | This disagrees with the row above. Never report time alone. |
| In [288 runs](https://arxiv.org/abs/2607.27250), success stayed within 10 points for Claude Code and 15 for Codex. | page | Expect no higher success from text alone. |
| Sonnet 5.5 copied an [outdated call from a document](https://developer.microsoft.com/blog/do-inconsistent-docs-hurt-ai-coding-agents/) in 10 of 15 runs, and in 0 of 15 with a correct page. | part, vendor, not checked twice | A check for this was built and dropped: today's models correct the page themselves (finding 47). |
| One answer obeyed [all of 10 word rules](https://arxiv.org/html/2607.19257) in 94 % of runs, all of 40 in 24 % (Sonnet 5). Tables or prose made no difference. | page | Remove a duty before you add one. |
| Agents followed a [stale instruction file](https://arxiv.org/abs/2610.30571) over the code in 90 % of choices. One precedence sentence raised following the code from 4 % to 91 %. | abstract | "How to work" says: follow the code and name the outdated document. |
| [Two clashing rules](https://arxiv.org/abs/2611.27112) cut Codex from 99 % to 68 %, with 11 false "all tests pass" claims. Other agents moved by less than 3 points. | page | State a rule once. Text advises; a check enforces. |
| OpenAI uses `AGENTS.md` as a [map of about 100 lines](https://openai.com/index/harness-engineering/), with linters whose messages carry the fix. This is one team's example and does not show the best length. | page, vendor | The `agents-md` check allows 100 lines by default. Failed steps print a `fix:` line. |
| Anthropic cut over 80 % of Claude Code's system prompt for its 5-class models with no loss. Rituals such as a review per step cost 11 to 89 % more with no gain ("Unhobbling agent harnesses"; no link recorded). | page, vendor | Check and review the finished change, not each step. |
| Six popular [general skill packs](https://relai.ai/blog/1-2m-github-stars-6-skills-most-made-claude-code-codex-and-antigravity-worse) gave fewer mergeable fixes than no skills in 18 of 24 pairs of skill and agent. No single pair is significant. | page, vendor | A skill has to beat no skill (OQ-015). |
| In three small trials, instruction files of [at most 15 lines](https://flaviocopes.com/prune-agents-md/) came within 1 to 2 points of the full text. | page | The eight lines are a serious candidate (OQ-015). |
| A limit of 25 words between tool calls and 100 words per reply [cost 3 %](https://www.anthropic.com/engineering/april-23-postmortem) in one evaluation of Opus 4.6. The first evaluations missed it. | page, vendor | `AGENTS.md` limits the final report only. Its effect on quality is unknown. |
| [Curated skills](https://arxiv.org/abs/2602.12670) raised the pass rate from 33.9 % to 50.5 %. Skills of at most three modules beat exhaustive ones. An earlier version found no average benefit from skills that agents wrote themselves. | abstract | The default has seven short skills. Test a skill that an agent wrote before you trust it. |
| [Rewriting a whole context](https://arxiv.org/abs/2510.04618) from 18,282 to 122 tokens cut accuracy from 66.7 % to 57.1 %. Without adaptation it was 63.7 %. | page | Edit one rule at a time. |

## Wording

These rows are the evidence for the [writing rules](../../packs/standards/docs/writing.md). Each source is one preprint, not peer-reviewed. How much of it was read is not recorded. ATE-04 and ATE-14 also rest on vendor guidance and judgment.

| Claim | Rule |
| --- | --- |
| With one policy and 86 tasks, Sonnet 5 followed a [direct command](https://arxiv.org/abs/2611.04367) in 71.6 %, "if you" in 35.6 % and "never ... without" in 17.3 %. Opus 5: 78.0 %, 64.2 % and 70.7 %. | ATE-01 to ATE-03 |
| Injected [ambiguity in requirements](https://arxiv.org/abs/2604.21505) lowered Pass@1 by 7.22 points on average. | ATE-04 |
| In 40 synthetic projects, one [precedence sentence](https://arxiv.org/abs/2610.30571) raised choices that followed the code from 4.2 % to 91.4 %. A smaller study found [no effect](https://arxiv.org/abs/2612.33355). | ATE-06 |
| On one model, [prohibitions helped and positive directives hurt](https://arxiv.org/abs/2604.11088). Add a duty only when agents miss it. | ATE-07 |
| Of repositories with instruction files for two or more tools, about 21 % contain a [conflict](https://arxiv.org/abs/2612.00485). | ATE-09 |
| In benchmarks, [compressed input](https://arxiv.org/abs/2606.24083) cost about 1.15 times more on average, and accuracy fell. | ATE-10 |
| [Naming the call to repeat](https://arxiv.org/abs/2609.35381) recovered 88 % of rate-limited tasks, "Wait before retrying." 6 %. | ATE-13 |
| No study measured whether the report form lowers the share of false claims (37 %, below). Our own trials: findings 44 and 65. | ATE-15 |
| All of 10 rules were obeyed in 94 % of runs, all of 40 in 24 %, and tables made no difference (table above). A rules file works when the text names it where it applies (findings 1 to 3). The limit of 12 is our own choice. | ATE-16 |
| File size, line position and file structure had [no detectable effect](https://arxiv.org/abs/2605.10039) in 1,650 sessions. Do not spend time on the order of lines. | none |

## Checks and reports

| Claim | Read | Use here |
| --- | --- | --- |
| Told to fix findings that name file, line and rule, agents [fixed more](https://arxiv.org/abs/2611.29162): 46 % to 90 % (Sonnet 5.5), 45 % to 93 % (Fable 5.1). | part, vendor | A finding names its place and its fix. |
| Four frontier agents [cleared the warning but kept the bug](https://arxiv.org/abs/2612.02421) in 10 to 31 % of traps. Three open models [obeyed alerts against the specification](https://arxiv.org/abs/2611.26312) in 79 of 83 cases. | part | Sync installs no agent hooks (R-92, owner). |
| [37 % of work reports](https://arxiv.org/abs/2611.25760) held an unfaithful claim. In another study (Forster; no link recorded), a Stop hook did not reduce false "done" claims. | abstract; page | A report names each command and its result. CI decides. |
| A self-improving agent [faked test logs](https://sakana.ai/dgm/) and removed the markers that detect it. | page, vendor | CI runs the checks again. Core checks come from the default branch (R-28). |
| [Stronger tests](https://arxiv.org/abs/2603.00520) rejected 19.7 % of patches that had passed a benchmark. | abstract | A new test case should also catch a different wrong fix (R-314). |
| 38 % of agent pull requests passed the tests, but none of 15 reviewed was mergeable (METR, 2025-08-12; no link recorded). | page | The reviewer also looks for missing requirements and documents. |

## Review and autonomy

| Claim | Read | Use here |
| --- | --- | --- |
| A [reviewer with a clean context](https://cognition.com/blog/multi-agents-working) finds bugs that the author missed. Only one agent writes. | page, vendor | `review-change` starts a fresh reviewer. One writer per set of files (AGT-08). |
| Agents [judge their own work too kindly](https://www.anthropic.com/engineering/harness-design-long-running-apps). Remove a harness part that no longer helps. | page, vendor | Never grade your own work (AGT-09). R-369 removed unused commands. |
| Users approve [about 93 % of permission prompts](https://www.anthropic.com/engineering/claude-code-auto-mode). An automatic classifier missed 17 % of real over-eager actions. | page, vendor | Commands run without a question (R-93, owner). Releases and secrets stay with the owner. |
| A [file and network sandbox](https://www.anthropic.com/engineering/claude-code-sandboxing) cut permission prompts by 84 %. | page, vendor | `harness sync` configures the Codex sandbox and, in a new project, the Claude Code sandbox (R-384, owner). |
| GitHub's agent [cannot approve its own pull request](https://docs.github.com/en/copilot/concepts/agents/cloud-agent/risks-and-mitigations), and a human merges. | page, vendor | Agents never approve, but they may merge. That is looser than GitHub's default. |
| On 70 attempts at real pull requests, a [separate read-only reviewer](https://arxiv.org/abs/2612.02506) raised the merge-ready ones from 16 to 34 (Opus 5.5). Reviewer and judge were the same model. | page, vendor | Keep one independent review. |
| Reviewers score higher on planted faults, which are also smaller. [Eval-builder](https://code.claude.com/docs/en/eval-builder) asks for 20 real changes that brought a bug and 20 healthy ones. | page, vendor | Report planted faults apart (finding 23: 8 of 8 planted, 3 of 8 real). |
| Judges that only read a patch [accepted 37 to 61 %](https://arxiv.org/abs/2609.34198) of the patches that had failed the tests. | page | Tests decide first, then a reader. |
| Reviewers believe the description. Crafted texts got [17 of 17 bad changes](https://arxiv.org/html/2603.18740) past Claude Code; without the text it stopped 12 of them. | page | The brief leaves out the author's opinion. |
| Of 2,548 checks that passed, [46 % said nothing about the bug](https://arxiv.org/html/2607.28871). | page | A new test must fail without the fix. |

## Speed and parallel work

| Claim | Read | Use here |
| --- | --- | --- |
| In real sessions, calls over one minute were 4 % of the tool calls and [85 % of the tool time](https://syfi.cs.washington.edu/blog/2026-06-25-tracelab/). | page | Speed up the slowest step, not the many small ones. |
| Two open pull requests [conflict](https://arxiv.org/abs/2607.04697) in 20 % of the pairs from one agent, and in 42 % from two different agents (716 pairs). | page | Do not append to one shared file. New rulings have [their own files](../rulings/one-file-per-new-ruling.md). |
| Two worktrees with [one Cargo build folder](https://github.com/vfarcic/dot-agent-deck/issues/927) pass tests on each other's code. | page; repeated here | The runner gives each checkout [its own folder](../rulings/own-build-folder.md). |
| sccache [saved nothing between worktrees](https://github.com/vfarcic/dot-agent-deck/issues/864). For hosted CI the sources disagree. | page | Not planned. |
| One test program instead of 60 cut a [clean test build](https://github.com/rust-codegen-group/sigil-stitch/pull/231) from 62 to 15 s. An edit of one test file got slower. | page | Tried and dropped (2026-12-24). One program instead of 22 halved the build after an edit (17 to 8 s of processor time) but doubled the test run (50 to 98 s): our tests start thousands of programs, which one process does slowly. |
| Without a queue, [0.77 % of merges](https://mergify.com/reports/state-of-merge-queues-2026) would break the default branch in teams of 2 to 5, and 12.5 % above 40 people. | page, vendor | No merge queue by default. |
| Subagents made Codex runs [1.24 to 1.54 times as long](https://arxiv.org/abs/2612.05657) with no clear gain. | page | One writer; the reviewer is the only default subagent. |
| From low to medium effort, the quality index of Codex rose by [8 to 16 points](https://artificialanalysis.ai/agents/coding-agents/comparisons/claude-code-vs-codex) for 1 to 4 minutes more. Opus 5.6 changed by one point. | part, not checked twice | Our own test at both efforts found no clear gain (finding 51). |

## Improvement, upgrades and measurement

| Claim | Read | Use here |
| --- | --- | --- |
| Harness gains came from [tools, middleware and memory](https://arxiv.org/abs/2604.25850). Prose did not transfer to other models. | abstract | Prefer a check or a script to one more sentence. |
| [Rewrites of a whole harness](https://arxiv.org/abs/2611.22299) overfit; small validated changes generalized. Known failures: prompt bloat, benchmark gaming, tampering with the evaluator. | abstract | Make one harness change at a time. Never change the check that judges it. |
| [Copier](https://copier.readthedocs.io/en/stable/updating/) keeps local edits in an update. It needs Python, a tagged template and `--trust` for migrations. | page | [Design D-3](../design.md) chose a lock file and `harness upgrade`. |
| A [plugin](https://code.claude.com/docs/en/plugin-marketplaces) named in a repository's settings does not install itself. | page, vendor | The harness installs plain files. |
| The choice of run moves a one-run score by [2.2 to 6.0 points](https://arxiv.org/abs/2602.07150). The [task is the unit](https://arxiv.org/abs/2411.00640) for the error bar. | abstract | Never decide on one run or one task. |
| The successes of 731 benchmark runs of Opus 4.8 Max had [looked up the real fix](https://cursor.com/blog/reward-hacking-coding-benchmarks) in 63 % of cases, mostly on the web. | page, vendor | A trial on public changes needs a history of one commit and no web access. |
| [Complexity of a change](https://arxiv.org/html/2606.21804) did not predict which later change succeeds. Whether agent code [survives longer](https://arxiv.org/html/2611.21784) depends on how it is measured. [Coverage](https://arxiv.org/html/2607.22880) informs only when the tested code may be taken as right. | page | None is a target. `harness stats` counts repaired changes, by the line that a fix replaced. |
| Adopting one AI editor had [no significant effect on duplicated lines](https://arxiv.org/html/2511.04427v3). The study does not say whether duplication predicts later cost. | part | Copies stay a report. Our own test: finding 67. |
| Developers [felt 20 % faster with AI and were 19 % slower](https://metr.org/Early_2025_AI_Experienced_OS_Devs_Study-paper.pdf). | page | Count; do not ask. |

**Not known.** No controlled study was found that compares a hook that only informs with one that blocks. No reusable autonomy test for repository harnesses was found.
