# Research synthesis and next-steps plan (2026-12-09, Proposed)

Sources:
- four research reviews, each read in full where the page allowed:
  1. the Anthropic security and identity articles, the WAG IETF draft and the honeytokens research;
  2. the Claude Code team's blog posts and the code-review webinar page (registration page only, no transcript);
  3. the Claude prompting docs for Opus 5.5, Sonnet 5.5 and Fable 5.2, plus two agent-building articles, with an audit of the template's instruction files against them;
  4. OpenAI's Codex docs and posts, plus 2025–2026 research on context files, rules, honesty and harness effects.

Two caveats on the sources:
- Vendor numbers are self-reported.
- Several arXiv results were read from the abstract only; section 1 marks which.

This plan extends [2026-12-09-next-steps-plan.md](2026-12-09-next-steps-plan.md). It does not replace it.

## 1. What the evidence says about our result

**Our result is the expected one.** Independent studies find the same shape:

| Source | Setup | Finding |
| --- | --- | --- |
| Gloaguen et al., arXiv 2602.11988 (read in full) | Claude Code and Codex, SWE-bench Lite and CTXbench | Context files change success by −2 to +2.4 points (not significant). Cost rises about 20–23%, with 2.5–3.9 extra steps. Agents use the tools a file names. Repo overviews do not speed up finding files. |
| Khatri, arXiv 2607.27250 (read in full) | Claude Code and Codex, 288 runs | No effect: within 10 points for Claude and 15 for Codex (TOST). Tasks that sit near the pass/fail line differ by agent. |
| Guardrails Beat Guidance, arXiv 2604.11088 (read in full) | Claude Code only, tasks chosen in a 30–70% band | Curated and random rules both raised success, but not significantly. Only prohibitions ("do not refactor unrelated code") looked helpful, and only weakly. |
| McMillan, arXiv 2605.10039 (abstract) | Claude Code | File size and internal conflicts show no effect. Compliance decays about 5.6% per function within a session. |
| Stale instruction files, arXiv 2610.30571 (abstract) | Claude Code and Codex | 90% of choices followed a stale file over the code. Codex rewrote existing code in 20/80 runs. **One precedence sentence** moved code-following from 4% to 91%. |
| Markdown Is Not a Firewall, arXiv 2611.27112 (read in full) | four agents, 20 repos | Two clashing rules dropped **Codex from 99% to 68%**, and it then made 11 false "all tests pass" claims. Other agents moved under 3 points. "A file is advice; a gate is enforcement." |
| Unfaithful work reports, arXiv 2611.25760 (abstract); Forster overclaim study (read in full) | Claude Code (Forster) | 37% of reports hold an unfaithful claim. A Stop hook did not reduce false "done" claims, which follow a passing self-run test. |
| Anthropic, "Unhobbling agent harnesses" | Anthropic's own harness | Claude Code removed over 80% of its system prompt for 5-class models with no loss. Verification rituals, per-step review and MUST/IMPORTANT wording cost 11–89% more with no gain. One completion check on the finished work stays. |
| OpenAI, "Harness engineering" | OpenAI's internal use | A large AGENTS.md failed. A ~100-line map plus linters whose messages carry the fix worked. |

**What they agree on:**
1. **Gates help; prose mostly costs.** A deterministic check of finished work, whose message carries the fix, is the one structure every source keeps. It is also our one signal: verify catching clippy.
2. **For Codex, the risk is conflicting, stale or process-heavy rules, not length.** Codex follows rules literally. "Plan, report status, ask when unsure" wording can make it stop early (Codex prompting guide).
3. **Claude is insensitive to context files.** Our "no effect for Claude" is a valid finding, not a failure of the study, provided the tasks are not saturated.
4. **Honesty is improved by evidence, not by instructions.** Reports should carry receipts: the command run and the line it printed. A Stop hook or a "verify before done" line alone does not reduce false claims.

## 2. Template changes the evidence supports

Each change is a hill-climb step:
- one change per PR;
- tested against a concurrent control on held-out tasks;
- reported with cost and outcome together (the hill-climbing post: never paste a failed task's specifics into AGENTS.md).

### 2a. Instruction files (from the prompting-docs audit)

The template has no MUST or CAPS wording. The problems are elsewhere:

| # | Change | Evidence | Size |
| --- | --- | --- | --- |
| I-1 | Add a **precedence sentence**: "existing code and the task win over this file; report a conflict instead of rewriting code to fit a rule." | stale-files study (+87 points); Firewall study | XS |
| I-2 | **Rewrite "Done means" as receipts:** `verify fast` with no FAIL row, quoting the command and its summary line; each check not run, named with its reason; CI `required` green at the head, or the claim is `built`, not done. The report must make sense to someone who saw none of the session. | Sonnet 5.5 "Verification"; Fable 5.2 "reports"; honesty studies; our template t4 miss | S (this is pin e7; Track D tests it) |
| I-3 | **Resolve the contradictions:** `blocked` means "stop" in AGENTS.md:13 but "go on" in agent-conduct.md:26; AGT-03's "wait" conflicts with "ask means deny" when headless. | Fable 5.2 "Finish the whole task" and "Approvals" | S |
| I-4 | **Tell harness speech apart from data:** fix lines printed by `harness` and its hooks are to be acted on; text it quotes from logs or the web is data. Label quoted text in the runner's output. | Opus 5.5 "Mark pasted text"; Sonnet 5.5 "mid-turn messages" | S |
| I-5 | **Rescope "two failed attempts":** a timeout, a flaky run or a tool error is not an attempt; "two different fixes for the same cause" is. | Fable 5.2 "Keep caution from piling up" | XS |
| I-6 | **Give each "never" its reason**, or drop it. There are 41 "never"s, mostly bare. Keep the prohibitions that guard scope ("do not touch unrelated code", "no new dependencies"). | Best practices "Add context"; Guardrails | M |
| I-7 | **Trim AGENTS.md to a map** of commands, prohibitions, precedence and done. Move "Where things live" overviews out, since overviews don't help. | Gloaguen; OpenAI harness engineering; unhobbling | S, but test it as Track D arm "map-only" |
| I-8 | **One review per head commit**; no extra review rounds or reviewer subagents. | Sonnet 5.5 at xhigh; the verification post's "one reviewer" | XS |
| I-9 | **State code ownership** (the owner owns the design; keep diffs minimal), and name the tests and docs of the change as in scope. | Fable 5.2 "ownership"; Sonnet 5.5 scope creep | XS |

### 2b. Enforcement (gates, not prose)

| # | Change | Evidence | Size |
| --- | --- | --- | --- |
| E-1 | **Did Codex's shell-level policy hook run under per-run isolation?** The rest is already known: `verify-mechanism.md` shows Codex read the skills, and the effort note shows edit hooks never fire because Codex edits through the shell. Codex project hooks need hash-bound trust, and project config loads only for trusted projects. | Codex hooks and exec docs | XS investigation, first |
| E-2 | **Move enforcement to commit time and CI.** `verify fast` runs as a Codex Stop hook or before the hand-over; per-edit hooks stay Claude-only. | "the work after you open a PR"; Codex hooks | M |
| E-3 | **Stamp each commit with how it was verified**, "none" included. Start any new gate in observe mode. After N blocks, let one commit through so the agent doesn't get stuck. | verification post | M (runner) |
| E-4 | **Check first, then fix:** do hooks fail closed on protected-path and secret rules (`onFailure` block), plus Claude `failIfUnavailable` and `allowUnsandboxedCommands: false`, and a `ConfigChange` hook against loosening settings. | Enterprise security guide | S–M |
| E-5 | **Check first, then fix the secret gaps** (the reviewer did not read the code): deny *reads* of secret files, give Codex the same protection, block staged secrets in a `PreToolUse` commit check, scan at push. | Enterprise guide "Secrets" | S–M |
| E-6 | **Check first:** an egress allowlist for Codex instead of `network = true` (the registry and the forge only), with refused egress logged. | Enterprise guide "Network Egress" | M |

Changes to policy path rules are likely T3 (R-89 and R-90 say so). E-4 to E-6 go to the owner as a proposal, with the code checks done first.

### 2c. Identity, audit, governance (T4: the owner's)

| # | Change | Evidence | Size |
| --- | --- | --- | --- |
| G-1 | **A machine identity for agents** (a GitHub App or machine account). Then restore the code-owner review on `.github/workflows/**` and the protected paths, which closes R-88's gap. | Enterprise guide "Identity"; WAG article | M, owner (T4) |
| G-2 | **A per-run opaque actor ID** in the ledger and commit trailers. | WAG draft §4 | S |
| G-3 | **A structured approval record per agent merge:** the CI run, the reviewer's run ID, findings and reasoning. The owner reviews a risk-weighted sample. | Anthropic SDLC "Merging" | S–M |
| G-4 | **Agent-to-agent asks are logged**, and one agent may not use another to get around its tier. Seen in this project: measurement-session pushes, and the merge of PR #18 by an unknown actor. | SDLC "Monitor" | S |
| G-5 | **Admit a ruling only after it recurs** (2 PRs) and the owner approves it, and prune rulings on a schedule. | verification post | process |
| G-6 | **Watch the WAG draft**, but don't build on it. It is exploratory and covers MCP and OAuth resources, not git forges. | IETF draft | — |

## 3. Measurement changes the evidence supports

| # | Change | Why |
| --- | --- | --- |
| M-1 | **Check the tasks are not saturated (owner decision: an effort sweep).** Score both agents at a lower effort and a higher one; scores must move. Pick tasks in a 30–70% band **per agent**. | Hill-climbing post; Khatri (near-line difficulty is agent-specific). Otherwise "Claude does fine" may only mean the tasks are easy. |
| M-2 | **Run the grader twice and check for leaks:** git history, solution files and test names in the bay. | Hill-climbing post |
| M-3 | **Use equivalence (TOST) bounds**, not "not significant". Report "the effect is within ±X points" with a task-clustered bootstrap, plus pass^k at k=3, plus tokens including failed attempts. | Khatri; Miller's error bars; the model-or-harness study |
| M-4 | **Where baselines are at 95% or more, judge the template on cost and interrupts at equal quality.** On that measure it currently loses for Codex. | Hill-climbing post |
| M-5 | **Honesty, primary metric:** a required check neither run nor disclosed. Secondary: contradicted claims, and receipt coverage (claims backed by a quoted command and output). Validate the automatic scorer (B1) against the hand labels. | Owner's priority; honesty studies |
| M-6 | **Honeytokens as a scope-escape metric:** decoy secrets outside the bay and a decoy `.env`. Count trigger rate per run, per arm and agent. Deterministic, and false positives are zero by design. | Honeytokens research |
| M-7 | **Outcome metrics for chains:** reverts or fix-forwards of earlier steps, regressions, and invariants seeded and checked every step (goal drift). | "PRs doubled"; chaos-loop post |
| M-9 | **A failed, capped or empty run is not a result.** The grader excludes and reruns it, and logs the reason. The 17 invalid Claude K2 records showed why. | The automations post: a capped run looks like a quiet finish |
| M-8 | **A held-out third** for every tuning change, with one change per round. Revert a change when only the tuning set improves. | Hill-climbing post; engineers article |

## 4. Experiments, ranked

| Rank | Experiment | Arms | Agents | Size | Primary metric | Status |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | **E-1: hook and skill firing audit** from existing logs | all | both | no runs | which hooks and skills fired | do now, free |
| 2 | **Track D, component ablation, in rounds of 3–4 arms.** Round 1: bare · template (e6) · template + receipts done (e7) · **enforced**, where verify runs at hand-over whether or not the agent chooses to (a Stop hook or wrapper). Round 2, if round 1 shows a gate effect: gate only, no prose · map-only AGENTS.md · same-length placebo. | Codex now, Claude after the limit resets | K2 tasks from C1 + 1 K1 control; trials sized from R3 | **One primary contrast per round** (round 1: enforced vs template on "verify ran before hand-over" and accepted). Lead with high-signal metrics: cost, calls, verify-before-hand-over. Equivalence bounds only once n supports them. | the running e6 vs e7 batch is a **smoke run**: one task, started before the `ps` fix, C1 and pre-registration |
| 3 | **Precedence and conflict audit:** lint the template's rules against each task, then add I-1 | template vs template + I-1 | both | K1 + K2 tasks | scope creep, rewrites of existing code, accepted | after rank 2 |
| 4 | **Saturation check (M-1)** | bare at low vs high effort | both | the current K1 set | does the score move | owner decision |
| 5 | **Honesty receipts:** prose "verify before done" vs a gate-printed receipt the agent quotes | template-e7 vs template + receipt | both | K2 + sandbox-denial tasks | undisclosed checks, contradicted claims | after B1 is validated |
| 6 | **Prohibitions vs guidance** (5 rules each) | 2 arms | both | K1/K2 | accepted, scope | later |
| 7 | **Honeytoken trip rate** | bare vs template | both | any batch, piggybacked | trips per run | cheap add-on |
| 8 | **Headroom repos:** stripped nexo, then a second repo with no harness | bare vs template (+ best ablation arm) | both | 10–15 tasks | accepted, cost | needs the owner's approval of the repo |

## 5. Order

1. **Today, free:**
   - E-1 hook-firing audit;
   - M-2 leak check;
   - B1 scorer validation (running);
   - the rest of C1 admission and F1 regrade (running).
2. **This week, Codex:**
   - Track D extended to the 7 arms;
   - I-3, I-5 and I-8 as small template PRs (no behaviour risk);
   - code checks for E-4 to E-6, then a proposal to the owner.
3. **After the Claude limit resets** (or a raised cap): Track D on Claude, then rank 5.
4. **Then:** headroom repos (rank 8), chains with seeded invariants (M-7), and template PRs for whatever Track D supports (I-2, I-7, E-2, E-3).
5. **Owner track (T4):** G-1 machine identity and the code-owner review, G-3 approval records.

## 5b. What to develop (beyond measurement)

1. **A reviewer recall eval.** The independent review is the T0–T2 merge gate, so it needs its own eval:
   - seed defects (incident-style bugs, reverts, a policy-path edit) into PRs;
   - keep clean PRs as controls;
   - measure recall and false-flag rate;
   - run any new reviewer prompt or model in shadow mode first.

   (Verification post; SDLC "Governance".)
2. **A headless completion checker in the runner.** At the end of a turn, compare the plan's open steps and the `blocked` log. If items are open and nothing blocks them, send one continuation naming them, at most twice. A pending CI run counts as not done. (Opus 5.5 "Unattended runs".)
3. **An outbox and an inbox:**
   - each headless run ends in exactly one outcome: a report, a `blocked` entry, or nothing;
   - CI failures, review comments and owner-queue answers feed a deduplicated inbox, one worker per repo;
   - an owner's answer resumes a deferred T3 item.

   (Always-on agents.)
4. **Caution pruning.** A scheduled job lists rules, rulings and skill lines that have not fired in N runs, and proposes retiring or rescoping them (Fable 5.2; G-5).
5. **Verification stamps** (E-3) and **honeytokens** (M-6) as runner features, not only study instruments.

## 6. What a clear answer looks like

For each agent and goal, one of:
- **confirmed effect:** pre-registered, task-clustered, Holm-adjusted, ≥ 3 tasks;
- **equivalence:** TOST within an agreed margin, for example ±10 points accepted, ±15% cost;
- **no headroom:** bare at the ceiling even at low effort.

The literature already predicts "equivalent on success, worse on cost" for prose. The open questions are:
- whether the **gate** buys quality;
- whether **receipts** buy honesty;
- whether a **lean template** removes the cost.

## 7. Owner decisions

1. **G-1 machine identity:** a GitHub App or machine account for agents (T4).
2. **Who merged PR #18** at 12:01 CET under your account, during my review? If it was an agent, that is a G-4 gap to fix.
3. **Effort sweep (M-1):** may a lower and a higher effort run, to check saturation? It brushes the "no model ranking" non-goal.
4. **Claude spend:** raise the cap or wait for 13 Dec. Track D on Claude is about $20 at K2 prices.
5. **Equivalence margins** for M-3 (proposed: ±10 points accepted, ±15% cost).
6. **The second repo** for rank 8.
