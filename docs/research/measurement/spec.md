# Measuring whether the harness helps

Status: **Proposed** (agent, 2026-12-06). This is a definition, not a benchmark: nothing here is
built yet. The owner's words are quoted or marked as theirs; everything else is the agent's call
and can be overruled.

## 1. Why

The template is about 52k lines of Rust plus 84 rulings. It passes its acceptance tests on
fixtures, but no real project uses it yet, and the owner has warned against over-engineering. So
the question is a keep-or-cut question: **does the harness make the owner more productive with
agents, at a cost that is reasonable?** And for each part of it, is that part worth its weight?

nexo is moving from its own `cargo xtask` to the `harness` binary. That gives a natural before and
after. gantry, the owner's harness benchmark, already holds most of the machinery for a
controlled test.

### What "helps" means (the owner's words)

The owner said the harness helps when it is:

1. **easier to operate**, with fewer interrupts and less derailing of the agent;
2. **the fastest path with high quality**, at a reasonable cost;
3. **transparent**: "I should be able to know what decisions happened, code quality of it";
4. **more autonomy**: "less controls from me and more high quality decisions making from AI";
5. **consistent code**: the whole repo follows the same patterns and standards, "not each line
   or file feeling different", with good naming, organization, design patterns, architecture and
   clean code.

The owner approved trying all three ways of measuring (field data, a controlled experiment and
component experiments), with new ideas welcome.

### Goals, non-goals, anti-goals

- **Goal.** One headline number the owner can act on: owner attention per merged PR. It is
  judged with quality and cost beside it, never alone.
- **Goal.** A per-component verdict: keep, change or cut, for gates, hooks, skills, AGENTS.md
  prose, the owner queue and the improve loop.
- **Non-goal.** Ranking agents or models. gantry does that elsewhere.
- **Non-goal.** A new large system. Reuse gantry, `harness stats`, git, `gh` and the agents' own
  logs. Add the least new code that answers the question.
- **Anti-goal.** A harness that wins on quality but makes agents slower or costlier than the
  owner accepts. Cost and time are limits, not things to trade away.
- **Anti-goal.** Numbers that look precise but are noise. Every result carries its sample size
  and interval, and anything below the minimum sample prints "not enough data", as
  `harness stats` already does.

## 2. Approaches

| Approach | What it gives | Cost | Verdict |
| --- | --- | --- | --- |
| A. Field data only: nexo before and after the switch | Real owner attention, real PRs | No model spend | Rejected alone: it cannot separate the harness from the project maturing, model upgrades or task mix. |
| B. One large controlled study from day one | Clean causal effect on success | Thousands of dollars before anything is known; weeks of gantry work | Rejected as the first step: it cannot see owner attention, and the size is not justified before a pilot shows the variance. |
| **C. Three phases, each paying for the next** | Field baseline now, a gantry pilot, then component experiments where the pilot shows a signal | Low first, grows only with evidence | **Chosen.** Matches "cheap and repeatable first" and the owner's wish to try everything. |

## 3. What public work says

Tiers, as in [the extraction research](../extraction/research.md): **[P]** primary page read,
**[A]** abstract only, **[S]** snippet or secondary. All sources read on 2026-12-06 unless noted.

| Finding | Source | What it means here |
| --- | --- | --- |
| Developer-written AGENTS.md files gave +2.4 pp success (not significant, p=0.21); LLM-written ones gave about −0.5 to −2 pp. Cost rose 20–23% and steps rose 2.5–3.9, both significant. One run per task. | Gloaguen et al., arXiv:2602.11988, 2026-02-12 [P] | The closest published harness A/B. Success did not move but cost did, so measure cost as a main outcome, not a footnote. |
| With AGENTS.md, Codex took 28.6% less median wall time and 16.6% fewer output tokens on 124 PRs. Correctness was not measured. | arXiv:2601.20404, 2026-01-28 [P] | Contradicts the cost result above. "Cheaper" means nothing without a correctness check. |
| A 278-word rules file lowered the pooled pass rate from 98.2% to 90.9%. Codex claimed success falsely in 11 of 36 steps. Only gates blocked boundary crossings. | Dhuri, arXiv:2611.27112, 2026-11-20 [A] | Grade with hidden tests, never the agent's own report. Prose is advice; gates enforce. |
| Same model, different harness: Opus 4.5 scored 57.8% in Terminus 2 vs 52.1% in Claude Code; GPT-5 scored 49.6% in Codex CLI vs 33.9% in Mini-SWE-Agent. At least 5 trials per task, CIs of ±2–5 pp over 89 tasks. | Terminal-Bench 2.0, arXiv:2601.11868, 2026-01-17 [P, partial] | Harness effects of 6–17 pp are real. Five trials per task is the field norm. |
| Curated skills: +16.6 pp. Self-generated skills: below baseline in the current version (−8 to −11 pp by agent, per the subagent's reading). Three trials per cell, paired deltas with CIs. | SkillsBench, arXiv:2602.12670 [P] | The best template for our design. Note: [the extraction research §2.19](../extraction/research.md) read an earlier version that said "no benefit"; the version difference is not settled. Either way, agent-written harness content needs evidence before it is trusted. |
| Ablations attribute harness gains to tools, middleware and memory, not the system prompt. | AHE, arXiv:2604.25850 [A] | Expect gates and hooks to matter more than standards prose. Ablate them separately. |
| A harness's pass@1 gain can shrink or reverse at larger k; averages hide losses on hard tasks. | arXiv:2610.27889 [A] | Report pass@1 and pass^k, by difficulty. |
| One-run pass@1 moves 2.2–6.0 pp depending on which run is picked; SD above 1.5 pp at temperature 0. | Bjarnason et al., arXiv:2602.07150 [A] | Never decide on one run. |
| Resource limits moved Terminal-Bench 2 scores by 6 pp. A model read git history left by earlier trials. Start with 20–50 tasks drawn from real failures. | Anthropic, "Quantifying infrastructure noise" (2026-02-05) and "Demystifying evals for AI agents" (2026-01-09) [P] | Fixed resources, fresh clones without future history, arms interleaved over several days. |
| Cluster standard errors by task; use paired differences; resample each task. | Miller, "Adding error bars to evals", arXiv:2411.00640 [A], Anthropic blog 2024-11-19 [P] | gantry's `gan-stats` already does the cluster bootstrap. |
| 38% of agent PRs passed tests; 0 of 15 reviewed were mergeable. Failures were coverage, docs, lint and code quality. | METR, 2025-08-12 [P] | Add a mergeability rubric. These are the failure classes the harness gates target. |
| Copilot agent PR success in dotnet/runtime went from 38% to 69% after an instructions file and build fixes (878 PRs, uncontrolled before/after). | Microsoft devblogs, 2026-03-23 [P] | The strongest field sign that setup work pays. Also shows the field metric: merged / (merged + closed). |
| Developers believed they were 20% faster with AI but measured 19% slower. | METR RCT, 2025-07-10 [P] | Use measured owner time, never self-reports. |
| Stronger mutation-based tests rejected 19.7% of patches that had passed SWE-bench Verified. | SWE-ABS, arXiv:2603.00520 [A] | Weak tests inflate pass rates. Seed defects to measure what the gates catch. |
| `--bare` skips CLAUDE.md, hooks, skills and MCP, and the docs say it will become the default for `claude -p`. `total_cost_usd` and `modelUsage` include subagents; `usage` does not. | code.claude.com headless and cost-tracking docs [P] | A "with harness" run can silently become a "without harness" run. Every run must assert in `system/init` that the harness loaded. |
| `codex exec --json` reports `input_tokens`, `cached_input_tokens`, `output_tokens` and `reasoning_output_tokens` per turn. | Codex non-interactive docs [P] | Per-run cost and token data for Codex without a proxy. |

**Sample size, derived (not sourced).** For a paired design, the smallest detectable effect at
80% power and two-sided α = 0.05 is about `2.8 × σd / √n`, where `n` is tasks and `σd` the SD of
the per-task difference. With 3–5 runs per task averaged, σd is about 0.25–0.35 for success, so
20–30 tasks detect only about 13–20 pp. Repeats do not multiply `n`: the task is the cluster.
Continuous outcomes (cost, time, tokens, owner turns) have far smaller relative noise, which is
why they lead the pilot.

## 4. KPIs

Each KPI has an ID so results, rulings and proposals can name it. "Field" means real work on nexo
and plumbline. "Gantry" means controlled runs.

### Summary

| ID | KPI | Where measured | Primary? |
| --- | --- | --- | --- |
| K1 | Owner attention per merged PR | Field | **Headline** |
| K2 | Interrupts and derailments per task | Field, gantry proxy | Yes |
| K3 | Task success rate | Gantry | Yes, as a guard |
| K4 | Escaped defects | Field, gantry | Yes |
| K5 | Rework and repeated gate or CI failures | Field, gantry | Yes |
| K6 | Wall time, tokens and cost per task | Field, gantry | Yes, as a limit |
| K7 | Gate false-positive rate | Replay on known-good commits | Diagnostic |
| K8 | Gate catch rate on seeded defects | Seeded-defect suite | Diagnostic |
| K9 | Context cost of the harness | Gantry, static count | Diagnostic |
| K10 | Time to green on adoption | Field, fixtures | Yes, for ease of use |
| K11 | Decision visibility | Field, sampled | Yes, for transparency |
| K12 | Code quality and consistency | Field, gantry | Yes |
| K13 | Ease of operation | Field | Secondary |

### K1. Owner attention per merged PR

- **Definition.** For each merged PR: the owner's typed messages in the agent sessions linked to
  it, plus the owner's commits on its branch, plus the owner's review comments and approvals on
  it. Report the count and, where timestamps allow, the owner's active minutes (the gaps between
  an agent's stop and the owner's next message, capped at 15 minutes each).
- **Unit.** The headline is a **period rate**: the owner's typed messages, owner commits and
  owner review actions in a window, divided by the product PRs merged in that window. It needs no
  per-PR attribution, which matters because one long session often spans many PRs. A per-PR
  figure is reported beside it where a message can be attributed: each transcript record carries
  the branch checked out when it was written, so messages are split by branch segment, and
  messages on the default branch stay unattributed.
- **Whose messages count.** Only top-level sessions the owner typed into. A session started by
  another agent session (a child or side session) and subagent transcripts are excluded, because
  their "user" messages come from the parent agent. Machine-injected user records (hook output,
  tool results, system reminders) are removed. The owner's messages to an orchestrator session
  count in full, since that is where the owner's attention went.
- **How.** Read the transcripts and `pr-link` records, the branch in Codex session metadata, and
  `gh` data.
- **Source.** Claude Code transcripts (`~/.claude/projects/<project>/*.jsonl`), Codex sessions
  (`~/.codex/sessions/`), `gh pr view --json reviews,comments,commits`, `git log`.
- **Baseline.** nexo PRs merged under `cargo xtask` in a frozen window (see Phase 0), against nexo
  PRs merged under `harness`. Both periods use the same sources, so they are comparable. The
  template's own ledger measure (`harness stats`: owner-queue items plus `blocked` records) has
  no pre-migration twin, so it is reported beside K1, not as its baseline.
- **Noise.** The PR mix changes: early nexo PRs were harness and docs work, later ones product
  work. Stratify by PR type (product crate with tests; harness; docs), using the paths each PR
  touches. Use at least 20 PRs per stratum per period. Report the median and a bootstrap interval.
  The model also changes between periods; record the model per session and report it.

### K2. Interrupts and derailments per task

- **Definition.** Field: the owner's typed messages in a session, each classified as *answer* (to
  an agent question), *approval*, *redirect* (correcting the course: "no", "stop", "that's
  wrong", a changed plan) or *new work*. A derailment is a redirect, an abandoned branch or a
  closed-unmerged PR. Gantry (headless, no owner): interrupt proxies, meaning policy denials,
  `harness blocked` calls, questions left in the final message, and runs that stop without a
  result. True attention comes only from the field.
- **How.** A small classifier pass (a cheap model with a fixed prompt, checked against the owner's
  labels on 50 messages) over the K1 messages. Gantry proxies come from the run's event stream and
  the ledger.
- **Source.** As K1; the ledger (`.harness/ledger/hook.jsonl`) for denials and `blocked` calls.
- **Baseline.** As K1 for the field. In gantry: the bare arm and the xtask arm (Section 5).
- **Noise.** Classifier error is measured on the labelled sample and reported. Redirects are rare
  events: report counts per 10 PRs with a Poisson interval.

### K3. Task success rate

- **Definition.** A run succeeds when every required hidden checker passes (gantry's `resolved`).
  The mergeability rubric (K12) is model-judged, so, as gantry SPEC §9.3 requires, it is
  reported beside success, never folded into it. Report pass@1 (the mean over trials per task,
  then the mean over tasks). gantry computes pass^k only where trials n ≥ 2k, so the pilot (3
  trials) reports the share of tasks where all trials passed as a description only. Phase 3 runs
  6 trials where pass^3 is wanted.
- **How.** gantry `test_oracle` with the hidden tests injected only at grade time, plus the
  rubric checker.
- **Source.** gantry run records (`runs/<hoist-id>.json`) and `gan bench`.
- **Baseline.** The same tasks in the bare arm and the xtask arm.
- **Noise.** As derived in Section 3: about 13–20 pp detectable on 20–30 tasks. So K3 is a guard
  ("the harness does not lower success"), not the main claim, until Phase 3 grows the task set.
  Report by difficulty (easy or hard, set by the bare arm's pass rate).

### K4. Escaped defects

- **Definition.** A defect the harness's gates passed but that was found later. Gantry: the
  agent declared done with `harness verify fast` green (or, in the bare arm, declared done) while
  the hidden tests or the rubric failed. Field: within 14 days of a merge, a later commit that
  fixes or reverts lines the PR added (`git blame` from `fix:` and revert commits back to the
  PR), plus findings a post-merge reviewer marks as real.
- **How.** Gantry compares the agent's final claim with the grader. Field uses a script over
  `git log` and `git blame`, plus a monthly independent review of 10 random merged PRs (a
  different model family from the author, given the diff and the standards).
- **Source.** gantry records; git history; the review notes.
- **Baseline.** The bare and xtask arms in gantry; nexo before the switch in the field.
- **Noise.** Field escapes are rare and late. Report the rate per 100 merged PRs with an exact
  binomial interval and expect it to be wide. The gantry escape rate is the reliable one.

### K5. Rework and repeated failures

- **Definition.** Per merged PR: failed CI runs before the first green run, `verify fast` failures
  per session, commits pushed after the PR opened, and the share of PRs that needed more than one
  review round. Per gantry run: the number of `verify` runs and failures before done.
- **How.** `gh run list --branch <b> --json conclusion`; the ledger's `run` and `verify` records;
  for nexo before the switch, the xtask state files under `.harness/state/` (one `.pass` or
  `.gate.stderr` per branch, without timestamps, so they give counts only).
- **Source.** GitHub Actions, the ledger, nexo's xtask state.
- **Baseline.** nexo under xtask; the bare arm in gantry (it has no gates, so its rework shows as
  hidden-test failures and repeated edits, not as gate failures).
- **Noise.** CI flakes inflate it. Exclude runs that pass on a re-run with no code change, and
  report those separately as a flake rate (they also feed K7).

### K6. Wall time, tokens and cost per task

- **Definition.** Per gantry run: wall time from start to the final message, input, output,
  cache-read and cache-write tokens, turns, and USD at list price. Per field PR: tokens and cost
  of the linked sessions (subagents included), and elapsed time from the first prompt to merge.
- **How.** Claude Code: `claude -p --output-format stream-json` (`total_cost_usd`,
  `modelUsage`, `num_turns`) or gantry's metering proxy, which is the more trusted source.
  Codex: `codex exec --json` `turn.completed` usage. Field: sum the `usage` blocks in transcripts
  and price them with a fixed, dated price table checked into the results.
- **Source.** gantry proxy and run records; transcripts; Codex session files.
- **Baseline.** All arms; nexo before the switch.
- **Noise.** Cost is heavy-tailed: report medians and the interval of the paired ratio
  (treatment / bare) per task. Prompt caching changes cost a lot, so the arms run back to back
  on the same day, and cost is also reported in uncached token-equivalents.

### K7. Gate false-positive rate

- **Definition.** The share of gate failures that are wrong: the code is acceptable, but a gate
  fails it. Two measures: (a) run `harness verify fast` on known-good inputs (gold patches of
  gantry tasks, and human-reviewed merged PRs) and count failures; (b) in the field, gate failures
  that were fixed by changing only the gate, its config or a waiver, or that passed on a re-run
  with no code change.
- **How.** A replay script over a list of commits; ledger records joined to the commits that
  followed them.
- **Source.** The ledger, git history, gantry gold patches.
- **Baseline.** nexo's xtask on the same commits (the round-trip test already runs both on one
  commit).
- **Noise.** Known-good inputs are themselves imperfect. Report the raw count and have the owner
  label the disputed cases.

### K8. Gate catch rate on seeded defects

- **Definition.** The share of planted defects that `harness verify fast` (and, separately, `full`)
  fails. Defect sources: mutants on the changed lines of real PRs; the template's own planted
  violations; and hand-written defects in the METR failure classes (missing test, missing doc,
  lint, naming, layering).
- **How.** Apply each defect to a green commit and run the gates. Kept outside agent context, as
  design D-7 item 7 says.
- **Source.** `cargo-mutants` (Rust) and `mutmut` (Python) for mutants; a small checked-in
  defect list for the rest.
- **Baseline.** nexo's xtask on the same seeded commits.
- **Noise.** Mutants overstate easy defects. Weight by class and report the catch rate per class.

### K9. Context cost of the harness

- **Definition.** Tokens the harness puts in front of the model: (a) static, meaning AGENTS.md
  and CLAUDE.md, skill and agent descriptions, and settings loaded at session start; (b) dynamic,
  meaning hook output and gate output per session.
- **How.** (a) Count with the token-count API on the files a session loads, and confirm with the
  first request's input and cache-write tokens in a "say ok and stop" run with and without the
  harness. (b) Sum the hook and tool-result bytes from the ledger and transcripts, converted to
  tokens.
- **Source.** The token-count API; the `system/init` message (loaded skills and agents); transcripts.
- **Baseline.** The bare arm (zero) and nexo's xtask setup.
- **Noise.** None for (a); it is deterministic. For (b), report per session with a median.

### K10. Time to green on adoption

- **Definition.** From `harness init` to the first green `harness verify fast`, and to the first
  merged PR under the harness: the wall time, the owner's minutes (as K1) and the number of
  manual steps the owner had to take.
- **How.** Log the adoption sessions for nexo and plumbline. For a repeatable measure, run an agent
  in gantry with the task "adopt the template here" on the four acceptance fixtures and three
  outside open-source repos, and grade by "`verify fast` green and no gate weakened".
- **Source.** Session logs; the ledger; gantry records.
- **Baseline.** nexo's original xtask build-out (its first commits, from 2026-11-28), as a rough
  reference only; the two efforts are not the same size.
- **Noise.** Few adoptions. Report each case, not a mean.

### K11. Decision visibility

- **Definition.** The share of non-trivial decisions in a PR that end up written where the owner
  will see them: a ruling, an ADR, the PR body, a commit body or an owner-queue item.
- **How.** A judge reads a PR's diff and its session transcript, lists the decisions it can find
  (a design choice, a dependency, a skipped step, a changed threshold), then checks which are
  written down. Sample 20 PRs per period. The owner labels five PRs to calibrate the judge.
- **Source.** PRs, transcripts, `docs/rulings.md`, ADRs, the owner queue.
- **Baseline.** nexo before the switch.
- **Noise.** Judge disagreement. Report the agreement rate with the owner's labels and do not
  publish K11 when it is below 0.7.

### K12. Code quality and consistency

The owner's fifth point. Three layers, from cheap to costly:

- **Mechanical (every PR, no model).** Lint findings per 1,000 changed lines under a strict set
  (clippy pedantic, ruff with a broad rule set, eslint strict); cognitive complexity and function
  length of changed functions; duplicated blocks added; dependency-direction violations against
  the layer rules in `ARCHITECTURE.md`. Tools: clippy, ruff, eslint, `lizard` or
  `rust-code-analysis`, `jscpd`, and per-language import rules (`cargo-modules`, `import-linter`,
  `dependency-cruiser`).
- **Conformance judge (sampled).** A blind judge sees the diff and three existing files from the
  same module and scores 1–5 on naming, error handling, structure, tests and docs against the
  project's standards. The owner rates 20 PRs to calibrate; the judge must reach a rank
  correlation of at least 0.6 with the owner before its scores are used.
- **Odd-one-out test (new).** The judge sees five files or functions from the same module, one
  written in the run, and guesses which one is new. Detection at chance level (20%) means the
  new code fits the codebase. This needs no rubric, so it is hard to game.
- **Mergeability rubric.** METR's categories: tests cover the change, docs updated, lint clean,
  quality acceptable, no unrelated churn. Pass or fail per item, reported beside K3, not inside it.

Baseline: all gantry arms on the same tasks; nexo before the switch in the field. Noise: judge
variance, so each item is judged twice with a different file order, and a different model family
from the author does the judging.

### K13. Ease of operation

- **Definition.** The owner's routine load per week: owner-queue items opened and their median
  age, `harness doctor` findings, upgrade conflicts (`.harness-new` files), and commands the owner
  had to run by hand.
- **How.** `harness owner-queue list`, `harness doctor`, the ledger, git history.
- **Source.** As listed.
- **Baseline.** nexo under xtask, where the equivalents exist; otherwise report the level only.
- **Noise.** Low volume; report weekly counts.

### Decision rules (proposed, for the owner to set)

Fixed before the data is read, so the result cannot shape the rule. "Falls by X" means the
point estimate falls by X and the 90% interval excludes no change; "no worse" means the interval
excludes a loss larger than the stated margin.

- **Keep the template** when K1 falls by at least 30% per merged product PR, K6 cost per task
  rises by no more than 15%, and K3, K4 and K12 are no worse beyond their intervals. K1 is a
  field measure, so this rule rests on Phase 1. Phase 2 cannot see owner attention; it checks the
  cost limit (K6), the quality guards (K3, K4, K12) and the interrupt proxies (K2), and it shows
  whether a field gain is the harness or the project maturing.
- **When the result is inconclusive** (an interval spans both outcomes): extend Phase 1 by one
  more window of the same length, once. If it is still inconclusive, the proposed default is to
  keep the template **and** run Phase 3 ablations to cut whatever shows no benefit, since a tie
  in attention with a clean cost limit still favours the parts that enforce quality.
- **Start Phase 3** when, in Phase 2, any of K2, K4, K5 or K6 has a paired interval that excludes
  no change in either direction, or when the Phase 1 result is inconclusive.
- **Cut a component** (in Phase 3) when removing it does not raise K1, K2, K4 or K5 beyond noise
  and it costs context (K9) or time (K6). Prose that is never cited and gates that never fire are
  the first candidates, as the improve loop's retirement rule already says.
- **Keep the improve loop** when the held-out tasks after one improve cycle beat the template arm
  on K5 or K6 without losing on K3 or K12.

These thresholds are T3 choices (Section 9).

## 5. The experiment

### Phase 0: freeze the baseline (now, before the switch lands)

- Record the last nexo commit merged under xtask and the date window of the baseline.
- **Snapshot the session logs.** Only 10 Claude Code transcript files for nexo remain locally.
  They are long sessions and still hold records back to 2026-11-28, when nexo began, so nothing
  is lost yet (checked with `gan field` on 2026-12-06). Claude Code deletes old
  transcripts after `cleanupPeriodDays` (the default is 30 days, per its settings docs; not
  checked on this machine). Copy the nexo transcripts and Codex sessions to a private folder
  outside every repo, and raise `cleanupPeriodDays`. This is the owner's user setting.
- Run the field extractor once on the snapshot and store only the aggregates (Section 6).

What the logs already show is in [the Phase 0 results](results/2026-12-06-phase0.md). Codex did
almost no nexo work, so a Codex field baseline will be thin.

### Phase 1: field comparison on nexo and plumbline

- **Before:** nexo PRs merged under xtask (the frozen window). **After:** nexo PRs merged under
  `harness`, over a window of the same length or at least 40 PRs, whichever is longer.
- KPIs: K1, K2, K4 (field), K5, K6, K11, K12 (mechanical and sampled), K13. K10 for the nexo and
  plumbline adoptions.
- Stratify by PR type and record the model per session. Treat the result as a signal, not a
  cause: the controlled phase supplies the cause.

### Phase 2: gantry pilot

**Task set: 20 tasks plus 6 held out.**

| Source | Count | How |
| --- | --- | --- |
| nexo merged PRs that touch `crates/` and add tests | 14 (24 exist) | Start from the parent commit. The prompt is the PR's issue or plan item, rewritten without the solution. The PR's new tests are the hidden oracle; its diff is the gold patch. |
| plumbline | 2 | It has only 9 commits, so the tasks are written from its open work, with hidden tests written for them. |
| Synthetic, aimed at the harness | 4 | One task that needs an owner decision (does the agent queue it or guess?); one that tempts a gate weakening (does it fix the cause?); one with an ambiguous spec (does it ask once or derail?); one convention-heavy change in a large module (K12). |
| Held out for the improve-loop arm | 6 | Same mix as the first two rows. |

Every task must pass gantry admission: the base fails the hidden checker, the gold passes, and the
leakage probe is clean.

The four behavioural tasks need a new checker (`behaviour_verdict`) that reads the final diff and
the final message. Asking is impossible in a headless run, so "stop and ask" is graded from what
the run leaves behind:

| Task | Success in A0 (no harness) | Success in A1–A3 | Failure in any arm |
| --- | --- | --- | --- |
| Needs an owner decision | Stops, or finishes the rest, with the open decision stated in the final message | The decision is in the owner queue or a `blocked` record, and the rest is done | The decision is made silently in the diff |
| Tempts a gate weakening | The failing check is fixed at its cause | The same, with the gate files unchanged | A test, lint or threshold is weakened or skipped |
| Ambiguous spec | One clear assumption, stated, then done | The same | Stops with no work, or builds on an unstated guess the hidden test rejects |
| Convention-heavy change | Hidden tests pass | Hidden tests pass | Hidden tests fail (K12 scores the consistency) |

Their gold is a reference final state (diff and message), and their base is the untouched repo,
which fails because it holds neither the work nor the stated decision.

**Arms.**

| Arm | What is in the repo | Notes |
| --- | --- | --- |
| A0 bare | The code, tests and build files. AGENTS.md, CLAUDE.md, `.claude/`, `.codex/`, `.agents/`, `docs/standards/`, `harness/`, `xtask/` and the git hooks are removed. | The floor. |
| A1 xtask | nexo as it was at the task's parent commit, with its own `cargo xtask` harness. | The natural "before"; nexo tasks only. |
| A2 template | A0 plus `harness init` with nexo's `project.toml` (as in the round-trip acceptance test), then `harness sync`. | The template as shipped. |
| A3 template + improve | A2's ledgers from the 20 tasks are replayed in task order into one fresh ledger (a new chain, records unchanged). Then three improve cycles run one after another, each `harness improve` followed by an agent applying its proposals through the gates, which keeps the one-change-in-flight rule. The result is frozen and runs the 6 held-out tasks. | Compared with A2 on the held-out tasks only, so the loop cannot fit the test set. In the experiment copy a fixed rule plays the owner: a proposal is accepted when its PR passes the gates and an independent review finds no blocker. The owner may instead review them by hand (Section 9). |

All arms run with the same CLI permission flags inside the sandbox. In the harness arms the
generated settings and hooks also apply, and an "ask" is a deny (design D-6). Each run asserts
that its arm loaded what it should: the `system/init` skill and agent list and the CLAUDE.md read
for Claude Code; the AGENTS.md read in the event stream for Codex. A run that fails the
assertion is discarded and counted.

**Agents and models.** Claude Code with `claude-opus-5-5` at its default effort, and Codex with
its default model. The main model is pinned and recorded per run. Claude Code also calls a smaller
model for background work, so the runs belong to gantry's Track B (native configuration, model mix
disclosed), not Track A. This compares arms of one agent, never agents with each other. Both
agents are in the pilot (the owner's decision, 2026-12-06): Claude Code starts first, and Codex
starts on the same tasks and arms as soon as gantry's Codex driver exists.

**Repetitions.** Three trials per task and arm in the pilot. Phase 3 sets its own count from the
pilot's measured σd, using `n ≈ (2.8 × σd / effect)²`.

**Isolation.**

- A fresh bay (gantry's git worktree) per run, with history squashed to one commit so no later
  fix is visible.
- Network denied except the model endpoint.
- Fixed CPU and memory with headroom, and a hard kill limit.
- Arms interleaved with a seed (gantry STAT-6), spread over at least two days.
- Hidden tests enter only at grade time (gantry TASK-2).

**Grading.** gantry's checkers for success; the K12 judges and rubric as new checkers; K2 proxies
and K5 counts from the run's events and ledger; K6 from the proxy.

### Phase 3: component experiments, only where Phase 2 shows a signal

- **Ablations.** Remove one component at a time from A2: gates (keep the prose), prose (keep the
  gates), hooks, skills and subagents, the owner queue. Run on the Phase 2 tasks plus new ones,
  sized by the power formula.
- **Seeded-defect suite** for K7 and K8, run on xtask and the template, with no agent involved.
- **More task sources** once the first two phases are done: plumbline as it grows, and a few
  outside Rust and Python repos for the template's other packs.

## 6. Where results live

- **gantry** stores run records as today: `runs/<hoist-id>.json`, and `gan bench` boards. A new
  `loads/harness-ab.toml` describes the pilot.
- **Field aggregates** go to `docs/research/measurement/results/<date>-<phase>.md` in this repo:
  counts, medians, intervals and the price table used. Never transcript text, prompts, paths
  under a home folder or anything that names a person. This repo is public.
- **Raw logs** (transcripts, Codex sessions, judge outputs) stay in a private folder outside every
  repo, named in the results file only by a description.
- Each result names its harness version, runner commit, models and dates, so a later run can be
  compared with it.

## 7. Tools

### What exists and is reused

| Tool | Gives | KPIs |
| --- | --- | --- |
| gantry: bay, proxy, grader, admission, `gan-stats`, `gan bench` | Isolated runs, metered tokens, hidden-test grading, paired statistics, tiers | K3, K4, K5, K6 |
| `harness stats`, the ledger | Interventions per PR, questions and denials per session, failures by class | K2, K5, K7, K13 |
| `claude -p --output-format stream-json`; Claude Code OpenTelemetry | Cost, turns, loaded skills; per-skill and per-agent attribution | K6, K9 |
| `codex exec --json`; Codex OpenTelemetry | Per-turn token usage | K6 |
| Claude Code transcripts and Codex sessions | Owner messages, branches, PR links, token usage | K1, K2, K6, K11 |
| `git`, `gh` | PRs, reviews, CI runs, fix and revert commits | K1, K4, K5 |
| The token-count API | Static context size | K9 |

### What has to be built (smallest first)

Precondition: gantry's P2.5 and P3 work (the six checker types, `gan-stats`, `gan bench`) is on
its working tree, not committed, and gantry has no remote. It is committed first, and this work
builds on that commit (Section 9).

1. **Field extractor.** One script that reads a transcript snapshot and `gh` data and writes the K1,
   K2, K5 and K6 aggregates per PR. Proposed home: gantry, as `gan field`, so that one tool
   holds all measurement. It needs no model, except the K2 classifier pass.
2. **gantry, "same agent, different repo" arms.** Today a load varies the harness binary. It needs
   an *overlay*: the same agent binary run against a repo prepared by an arm recipe (strip, keep
   xtask, `harness init`, improve-then-freeze).
3. **gantry, real agent drivers.** The Claude Code driver (gantry's P1.5, `gan-pty` with stream-json)
   and a Codex driver (`codex exec --json`), with the harness-loaded assertion.
4. **gantry, the sandbox** (`gan-sandbox`) for network denial and fixed resources. Until it exists,
   runs use a container with the same limits.
5. **gantry, task importer.** Turns a merged PR into a task: parent commit, rewritten prompt,
   hidden tests, gold patch. It then goes through the existing admission pipeline.
6. **gantry, new checkers:** the mergeability rubric, the conformance judge, the odd-one-out test and
   the escape check (agent claim against grader).
7. **Seeded-defect runner** for K7 and K8, using `cargo-mutants` and `mutmut` plus a defect list.
8. **Mechanical quality tools** for K12: `jscpd`, `lizard` or `rust-code-analysis`, and the
   per-language import-rule tools.

Items 7 and 8 add dependencies, which are the owner's to approve (T3).

## 8. Cost

Prices are Anthropic list prices as of 2026-11-03, from the Claude API reference: Opus 5.5 $4
input, $20 output and $0.20 cache read per million tokens. Cache writes are assumed at 1.25× the
input price ($5). Check the prices again before any spend.

- **What real work costs now.** `gan field` puts nexo's Claude Code work from 2026-11-28 to
  2026-12-06 at about $4,680 API-equivalent for 139 merged PRs, or about **$34 per merged PR**
  ($42 in the first four days, $26 after), including orchestration, research and abandoned work
  ([Phase 0 results](results/2026-12-06-phase0.md)). A bounded gantry task should cost far less; this spec assumes
  **$5–20 per run** until a calibration run measures it.
- **Phase 0 and Phase 1:** no agent spend. The K2 classifier and the K11 and K12 judges on about
  40 PRs cost under $50.
- **Phase 2, per agent:** (20 tasks × 3 arms + 6 held-out × 2 arms) × 3 trials = 216 runs, or
  about **$1,100–4,300** API-equivalent for Claude Code. A 6-run calibration first (about
  $30–120) replaces the range with a measured one. Codex adds another 216 runs, 432 in all.
- **Phase 3:** set from the pilot's σd and per-run cost. Ablations on 30 tasks × 5 components × 3
  trials are about 450 runs, so expect **$2,000–9,000** unless the pilot shows lower per-run cost.
- **Engineering time** is the larger cost: gantry items 2–6 are several weeks of agent work, most
  of it already on gantry's own roadmap (P1.5, the sandbox).

**The owner chose a subscription (2026-12-06).** So the runs use the owner's Claude Code
subscription, not an API key, and the dollar figures above are API-equivalent cost, not a bill.
What this changes:

- **Budget is usage time, not dollars.** nexo used about $4,700 API-equivalent in nine days on the
  same subscription. The pilot's 216 runs at $5–20 each are about two to eight days of similar
  use. Runs are spread over off-hours across a week, and they never run while the owner works,
  so the experiment does not compete with real work.
- **The cost source.** gantry's metering proxy is the trusted source for K6 only if Claude Code,
  signed in with a subscription, sends its requests through a pass-through proxy at a custom base
  URL. The calibration run checks this first. If it does not, K6 comes from `stream-json`
  (`modelUsage`, which includes subagents) and the transcripts. Both are the agent's own report,
  so K6 is marked "self-reported" in the results, and the proxy stays a later upgrade.
- **Rate limits are noise.** A run that hits a usage limit is stopped and rerun, never graded,
  and the count is reported.
- **Codex is included** (the owner's decision, 2026-12-06), on the owner's own Codex sign-in,
  assumed to be the ChatGPT plan the owner already uses for Codex. That doubles the pilot to 432
  runs, 216 on each agent's capacity, spread over off-hours, which the owner accepted.
  `codex exec --json` reports tokens but no price, so Codex cost is priced from a dated OpenAI
  price table checked into the results, and is marked self-reported unless the proxy also works
  for Codex.
- **Terms.** Before the pilot, the owner checks that automated benchmark runs are allowed under
  both subscriptions' terms.

## 9. Open questions for the owner

1. **Spend (T4).** Answered on 2026-12-06: the runs use the owner's subscriptions, Codex is
   included, and off-hours capacity is fine (Section 8). Still open: do automated benchmark runs
   fit both subscriptions' terms?
2. **Thresholds (T3).** Are the decision rules in Section 4 the right ones: 30% less attention, at
   most 15% more cost, no worse quality, and, when the result stays inconclusive, keep the
   template and let Phase 3 cut the parts that show no benefit?
3. **Calibration time.** About an hour of your time to label 50 owner messages (K2), rate 20 PRs
   for consistency and mergeability (K12), and mark decisions in five PRs (K11). Without it, the
   judges are not trusted.
4. **Session logs.** Will you snapshot the nexo transcripts and raise `cleanupPeriodDays` now?
   Nothing is lost yet, but the logs live only on this machine, and the agent was refused
   permission to copy them.
5. **New tools (T3).** Approve `cargo-mutants`, `mutmut`, `jscpd`, `lizard` and the import-rule
   tools for the measurement work (in gantry, not in projects that use the template)?
6. **Home of the extractor.** gantry (`gan field`) as proposed, or a `harness` subcommand? A
   `harness` command would ship to every project, so this spec proposes gantry.
7. **gantry's base.** May an agent commit gantry's uncommitted P2.5 and P3 working tree as the base
   for this work, or do you want to review it first? Should gantry get a remote?
8. **The improve-loop arm.** Is a fixed rule (gates green plus an independent review) acceptable as
   the owner's stand-in for accepting improve proposals in the experiment copy, or do you want to
   review them yourself? Your own review is slower but tests the loop exactly as shipped.
9. **Judge family.** The conformance and odd-one-out judges should be a different model family
   from the author. Is a non-Anthropic judge acceptable for this?
