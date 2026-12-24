# Agent Technical English

Status: **Proposed**
Owner: the owner
Date: 2026-12-23
Recheck: 2027-06-23

This standard covers text that an agent reads or writes: instructions, skills, plans, error messages, reports and project documents. An agent follows a stale line, misses a duty that is worded as a condition, and fills a gap with a guess.

## Rules

A script can find ATE-02, 05, 09 and 14. A reviewer judges the others.

| ID | Rule |
| --- | --- |
| ATE-01 | Write a duty as a direct command that names its object: "Add a test for every bug you fix." |
| ATE-02 | Do not hide a duty in "never ... without" or "never ... unless". Write "Run `make check` before you commit." |
| ATE-03 | Use "if" and "when" only for a real branch, with the action in the same sentence: "If the project has a remote, open a pull request." |
| ATE-04 | Name the exact command, file, field, limit or error text: "within 72 characters", not "short". |
| ATE-05 | Leave out appropriate, relevant, properly and as needed. Write "Test the empty list and one item." |
| ATE-06 | Say which source wins when two can disagree. |
| ATE-07 | Forbid only a concrete act. Delete general advice such as "be careful". |
| ATE-08 | Use one term for one thing, from the glossary. |
| ATE-09 | Give each rule and fact one home. Link to it. |
| ATE-10 | Keep full grammar. Shorten by removing rules, not words. |
| ATE-11 | Use a numbered list for steps, a table for three or more like items, Mermaid for a flow with branches, a sentence for one fact. |
| ATE-12 | Add an example only for a format, or for a case the rule cannot state. |
| ATE-13 | An error message says what is wrong, where, and the exact next command: `links: docs/a.md:4: no file b.md; fix the path or restore the file`. |
| ATE-14 | A skill description says what the skill does, then "Use when ..." with words that a user or a check prints. |
| ATE-15 | A report names each feature and what it does for the user, in words that a reader without context understands: "Repeated checks take 0.3 seconds instead of 2 minutes", not "pull request 316 is merged". Give each feature one line, which also says whether it is merged. Then come what was checked, what was not, each failure and other problem, and choices that the task did not ask for. Set a word limit, and leave out file lists, counts and internal names. |

Ask a fresh reader one question about the text. If the answer is wrong, rewrite it.

## Limits

Word limits for the writer, with no check: root `AGENTS.md` 550, a skill 450, a reply after a change 100 (always name each failure, skipped check, corrected test and choice that the task did not ask for), a pull request body 150, a row in a decision log 60. Keep every fact that the reader needs in order to act.

## Evidence

No study tested this standard as a whole, so its effect on agents is **unverified**. Each source is one preprint, not peer-reviewed. ATE-04, 08, 11, 12 and 14 rest on vendor guidance and judgment.

- ATE-01 to 03: with one policy and 86 tasks, Sonnet 5 followed a direct command in 71.6 %, "if you" in 35.6 % and "never ... without" in 17.3 %. Opus 5: 78.0 %, 64.2 % and 70.7 % ([2611.04367](https://arxiv.org/abs/2611.04367)).
- ATE-05: injected ambiguity in requirements lowered Pass@1 by 7.22 points on average ([2604.21505](https://arxiv.org/abs/2604.21505)).
- ATE-06: in 40 synthetic projects, one precedence sentence raised choices that followed the code from 4.2 % to 91.4 % ([2610.30571](https://arxiv.org/abs/2610.30571)). A smaller study found no effect ([2612.33355](https://arxiv.org/abs/2612.33355)).
- ATE-07: on one model, prohibitions helped and positive directives hurt ([2604.11088](https://arxiv.org/abs/2604.11088)). Add a duty only when agents miss it.
- ATE-09: of repositories with instruction files for two or more tools, about 21 % contain a conflict ([2612.00485](https://arxiv.org/abs/2612.00485)).
- ATE-10: in benchmarks, compressed input cost about 1.15 times more on average, and accuracy fell ([2606.24083](https://arxiv.org/abs/2606.24083)).
- ATE-13: naming the call to repeat recovered 88 % of rate-limited tasks, "Wait before retrying." 6 % ([2609.35381](https://arxiv.org/abs/2609.35381)).
- ATE-15: 37 % of 435 agent reports held a false claim ([2611.25760](https://arxiv.org/abs/2611.25760)). No study measured whether this report form lowers that share. Our own trial: with the limit, reports of Claude Code had 170 words in place of 307, with the same facts (E88), and 188 in place of 249 with a nearly final text (E89). One line for each feature and no file names: a reader understood 9 of 9 reports at once, against 0 of 9 before (E116).

File size, line position and file structure had no detectable effect in 1,650 sessions ([2605.10039](https://arxiv.org/abs/2605.10039)). Do not spend time on the order of lines.

## Glossary

- **examined count**: the number of items a step looked at. Zero fails.
- **gate**: the steps of one tier that a change must pass.
- **head commit**: the latest commit on the branch under review.
- **measure**: one QM row.
- **merge base**: the last commit that a branch shares with the default branch.
- **owner**: the person who decides for the repository.
- **planted fault**: a known bad input that proves a check finds it.
- **small change**: see [agent-conduct.md](agent-conduct.md#autonomy-tiers).
- **step**: one entry in `harness/gates.toml`.
- **tier**: `fast`, `full` or `scheduled`. An autonomy tier is T0 to T4.
- **trailer**: a `Key: value` line at the end of a commit body.

Add the terms of your project here.
