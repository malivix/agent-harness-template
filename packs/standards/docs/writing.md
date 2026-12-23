# Agent Technical English

Status: **Proposed**
Owner: the owner
Date: 2026-12-23
Recheck: 2027-06-23

This standard covers text that an agent reads or writes: `AGENTS.md`, skills, prompts, plans, error messages, reports and project documents. It replaces the ASD-STE100 guidance and the WR rules. ASD-STE100 helps a human reader who does not know English well. An agent has other failure modes: it follows a stale line, misses a duty that is worded as a condition, and fills a gap with a guess.

```mermaid
flowchart LR
  A[Find the one home of the fact] --> B[Write the duty as a command]
  B --> C[Name the exact command, file or limit]
  C --> D[Cut what changes no action]
  D --> E{Fresh reader acts correctly?}
  E -- no --> B
  E -- yes --> F[Ship]
```

## Rules

Check: **S** a script can find it, **R** a reviewer judges it.

| ID | Rule | Write | Not | Check |
| --- | --- | --- | --- | --- |
| ATE-01 | Write a duty as a direct command that names its object. | Add a test for every bug you fix. | If you fix a bug, tests are useful. | R |
| ATE-02 | Do not hide a duty in "never ... without" or "never ... unless". | Run `make check` before you commit. | Never commit without checking. | S |
| ATE-03 | Use "if" and "when" only for a real branch. Put the action in the same sentence. | If the project has a remote, open a pull request. | If you change code, run the tests. | R |
| ATE-04 | Name the exact command, file, field, limit or error text. | Keep the header within 72 characters. | Keep the header short. | R |
| ATE-05 | Leave out words that let the reader decide what you mean: appropriate, relevant, properly, as needed, if necessary. | Test the empty list and one item. | Test relevant edge cases. | S |
| ATE-06 | Say which source wins when two can disagree. | The specification wins over existing code. | Follow the docs and the code. | R |
| ATE-07 | Forbid only a concrete act. Delete general advice. | Do not edit generated files. | Be careful. Double-check everything. | R |
| ATE-08 | Use one term for one thing. Take it from the glossary. | head commit ... head commit | head commit ... tip ... latest SHA | R |
| ATE-09 | Give each rule and fact one home. Link to it. | See Safety in `AGENTS.md`. | The same rule in three files | S |
| ATE-10 | Keep full grammar. Shorten by removing rules, not words that hold the sentence together. | Run the check before you commit. | run check pre-commit | R |
| ATE-11 | Choose the form by content: numbered list for steps, table for three or more like items, Mermaid for a flow with branches, a sentence for one fact. | | A paragraph that lists five options | R |
| ATE-12 | Add an example only for a format, or for a case the rule cannot state. | | Three examples of one rule | R |
| ATE-13 | An error message says what is wrong, where, and the exact next command. | `links: docs/a.md:4: no file b.md; fix the path or restore the file` | Check failed. Try again later. | R |
| ATE-14 | A skill description says what the skill does, then "Use when ..." with words that a user or a check prints. | Find the cause of a failing test. Use when `verify` prints FAIL. | Debugging helper. | S |
| ATE-15 | A report starts with the result. Then what changed, what was checked with its result line, and what was not checked. | Fixed. `make check`: 42 passed. Not checked: Windows. | A story of the work, then "all good" | R |

## Limits

| Text | Limit in words |
| --- | ---: |
| Root `AGENTS.md` | 550 |
| One skill | 450 |
| Reply after a change | 120, except failures and corrected tests, which are always complete |
| Pull request body | 150 |
| Row in a rulings or decision log | 60 |

These are limits for a writer, not checks. Do not cut a fact that the reader needs in order to act.

## Evidence

Read at the source on 2026-12-23. Each result is one preprint, not peer-reviewed. No study tested this standard as a whole, so its effect on agents is **unverified**.

| Rule | Measured result | Limit |
| --- | --- | --- |
| ATE-01 to 03 | Four wordings of one policy. Sonnet 5 followed the direct command in 71.6 % of tasks, "if you" in 35.6 % and "never ... without" in 17.3 %. Opus 5: 78.0 %, 64.2 % and 70.7 % ([2611.04367](https://arxiv.org/abs/2611.04367)). | One policy, 86 tasks |
| ATE-05 | Ambiguous requirements lowered Pass@1 by 7.22 points on average ([2604.21505](https://arxiv.org/abs/2604.21505)). | Ambiguity was injected |
| ATE-06 | Without a precedence sentence, 90.1 % of choices followed a stale instruction file. With one, choices that followed the code rose from 4.2 % to 91.4 % ([2610.30571](https://arxiv.org/abs/2610.30571)). | 40 synthetic projects. A smaller study found no effect of a similar sentence ([2612.33355](https://arxiv.org/abs/2612.33355)). |
| ATE-07 | The single rules that helped were prohibitions, and the ones that hurt were positive directives ([2604.11088](https://arxiv.org/abs/2604.11088)). This partly conflicts with ATE-01: add a duty only when agents miss it. | One model |
| ATE-09 | Of repositories with instruction files for two or more tools, about 21 % contain a conflict ([2612.00485](https://arxiv.org/abs/2612.00485)). With two conflicting lines in one message, the first won 72 to 95 % of the time ([2610.33201](https://arxiv.org/abs/2610.33201)). | Open models in the second study |
| ATE-10 | Compressed input cost about 1.15 times more on average, and accuracy fell ([2606.24083](https://arxiv.org/abs/2606.24083)). | Benchmarks, not repositories |
| ATE-13 | For a rate limit, "Wait before retrying." recovered 6 % of tasks. Naming the call to repeat recovered 88 % ([2609.35381](https://arxiv.org/abs/2609.35381)). | Tool-calling benchmark |
| ATE-15 | 37 % of 435 agent reports held a false claim ([2611.25760](https://arxiv.org/abs/2611.25760)). Whether this report form lowers that share is not measured. | |

ATE-04, 08, 11, 12 and 14 rest on vendor guidance and judgment.

**What does not matter much.** File size, position of a line and file structure had no detectable effect on adherence in 1,650 sessions ([2605.10039](https://arxiv.org/abs/2605.10039)). YAML, Markdown and JSON gave no significant difference in accuracy ([2602.05447](https://arxiv.org/abs/2602.05447)). So keep Markdown, cut text to save reading time, and do not spend time on the order of lines.

## Glossary

| Term | Meaning |
| --- | --- |
| agent | An AI coding tool, such as Claude Code or Codex, or a subagent that it starts |
| default branch | The branch that pull requests merge into (`[workspace] default_branch` in `harness/project.toml`) |
| examined count | The number of items a step looked at. Zero proves nothing and fails. |
| gate | The steps of one tier that a change must pass, run by `harness verify <tier>` |
| harness | The runner binary and its files, run as `harness <command>` |
| head commit | The latest commit on the branch under review |
| measure | One QM row: what is counted, by which tool, in which tier |
| merge base | The last commit that a branch shares with the default branch |
| owner | The person who decides for the repository |
| owner queue | `docs/owner-queue.md`, the decisions that wait for the owner |
| planted fault | A known bad input in a check's own tests that proves the check finds it |
| small change | Only documents, or one file with no public API, schema, dependency or security code |
| step | One entry in `harness/gates.toml`, with an ID |
| tier | `fast`, `full` or `scheduled`: which steps run and where. An autonomy tier is T0 to T4 ([agent-conduct.md](agent-conduct.md#autonomy-tiers)). |
| trailer | A `Key: value` line at the end of a commit body, such as `Test-change:` |
| worktree | A second checkout of the repository in its own folder, on its own branch |

Add the terms of your project here.

## Retired IDs

WR-01 to WR-18 are retired. ATE rules replace them. IDs are not used again ([STD-01](README.md#std-01-one-prefix-per-file-ids-never-reused)).
