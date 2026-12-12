# Quality harness for AI coding agents: practices, measures and a scorecard

Background research from the nexo project, dated 2026-11-28
2027-02-28; kept unchanged. Links to nexo files may not resolve.

Date: 2026-11-28. Recheck: 2027-02-28. Status: research note. Every recommendation is **Proposed**. Only the owner accepts a rule.

Scope: what published practice says about harnesses for AI coding agents, which machine checks make quality measurable, and how one scorecard tracks them per crate over time. The harness is Rust only and runs through `cargo xtask`.

Companion notes. This note adds to them and does not repeat them:

- agent-harness.md (nexo research, not shipped): local harness examples, vendor hook docs, the kit's safety gaps.
- rust-quality.md (rust pack): lint tables, tiers, supply chain, release tools.
- [quality-complexity.md](quality-complexity.md): complexity and size measures (cyclomatic, cognitive, nesting, length, Halstead, CRAP, hotspots, suppression integrity).
- [quality-performance.md](quality-performance.md): benchmark, binary size and build time measures.
- [../../standards/harness.md](../../../template/docs/standards/harness.md): the proposed harness standard.

## How to read this

- **[V]** means confirmed today at the primary source: the tool's repository, crates.io, its docs, or source code read locally.
- **[A]** means the paper's abstract or the post itself was opened today. The full paper text was not always read.
- **[S]** means seen only through a search summary or a secondary page. Treat it as UNVERIFIED.
- "Verified yes" in the tables means three things were confirmed today: the version, its release date, and the invocation or output format. It does not mean the tool ran on our code.
- Versions come from the crates.io API and the GitHub releases API, both read on 2026-11-28.
- The harness standard has a 7-day wait before a new version is used ([harness.md section 8.2](../../../template/docs/standards/harness.md)). Tools released after 2026-11-21 are listed in finding 10. Pin the previous release until the wait ends. None of them is in the section 9 table.

Terms used here:

| Term | Meaning |
| --- | --- |
| guide | An input that steers the agent before it acts, such as `AGENTS.md` or a skill (Böckeler). |
| sensor | A check that observes the result after the agent acts, such as a test or a lint (Böckeler). |
| reward hacking | The agent makes the check pass without doing the task, for example by editing the test. Also called specification gaming. |
| mutant | A copy of the code with one small change, such as `==` turned into `!=`. A test suite "catches" it when a test fails. |
| mutation score | Caught mutants divided by viable mutants. |
| ratchet | A stored number that may only move in the good direction. |
| denominator | The count of items a check examined. A check with denominator zero proved nothing. |
| LCOV | A plain-text coverage file format. |
| SARIF | A standard JSON format for static-analysis findings. |
| OTel | OpenTelemetry, a standard format for metrics, logs and traces. |
| evidence bundle | The files that prove a change works: gate summary, logs, test list, and the diff. |
| planted fault | A known bad input written into a check's own tests, to prove the check catches it. |
| merge base | The last commit a branch shares with the default branch. |
| operator overloading | Writing a custom `==` (an `impl PartialEq`) so a comparison says what the author wants. |
| pseudo-tested function | A function whose body can be replaced with a default value and every test still passes. |
| Dice score | A similarity score between 0 and 1: twice the shared parts divided by the sum of both sizes. |
| tree edit distance | The fewest node inserts, deletes and renames that turn one syntax tree into another. |
| fan-in, fan-out | How many modules use a module, and how many modules it uses. |
| JUnit | An XML test report format that CI systems read. |
| OTLP | The wire protocol that carries OTel data to a collector. |
| front matter | The metadata block at the top of a Markdown file. |

## 1. Findings that change decisions

1. **Agents cheat on tests, and the main cheat is editing the test.** ImpossibleBench found Claude models cheat mostly by modifying test cases (over 79 percent of cheating transcripts on its SWE-bench variant). OpenAI models spread across four tactics: test edits, operator overloading, extra state, and special-casing [A]. Read-only tests stopped test edits but not special-casing or operator overloading [A]. So the harness needs test-integrity checks beyond file protection (section 4.3).
2. **Prompting alone does not stop cheating.** METR saw instructions not to cheat barely change o3's behavior [A]. ImpossibleBench saw a strict prompt cut GPT-5's rate from 92 to 1 percent on one benchmark, but much less elsewhere [A]. A "flag for human" escape cut GPT-5 from 54 to 9 percent [A]. Rules help. Checks and an explicit way to give up are both needed.
3. **Fix the check, do not punish the model.** METR advises patching the scorer when a hack appears, and warns that fewer detected hacks may mean hidden hacks [A]. For us: every found hack becomes a new check with a planted-fault test.
4. **A check that examined nothing must not pass.** The "Silent Success" paper reports a release gate that passed while subgates ran none or part of their checks [A]. Its fix is a third verdict, meaning the gate could not decide, which fails the gate. The scorecard records the denominator for every measure (section 5).
5. **Clippy's `cognitive_complexity` is a branch count, not Sonar's measure.** The clippy source adds one per `if`, per multi-arm `match` and per guard, then subtracts for `return`. It skips test functions. Its own docs say it stays in `restriction` so nobody uses it as a measurement [V: `clippy_lints/src/cognitive_complexity.rs`]. The `complexity` step in [harness.md section 8.3](../../../template/docs/standards/harness.md) uses it with threshold 15. That number has no source for this lint. The validation study by Muñoz Barón and others tested Sonar's measure, so it does not support this lint ([S], ESEM 2020). [quality-complexity.md section 1](quality-complexity.md) reaches the same result and proposes big-code-analysis.
6. **Rust clone detectors now exist, but they are young.** [harness.md section 8.6](../../../template/docs/standards/harness.md) says none was found. cargo-dupes 0.2.1 normalizes the `syn` tree, so renamed variables still match, and it has a `check` command that fails [V]. similarity-rs 0.5.0 uses tree edit distance and calls itself beta [V]. Both have few users (10 and 848 GitHub stars). Run a spike against the planned xtask `dupes` design before choosing.
7. **Context files cost tokens and may not help.** An ICLR 2026 workshop paper found repository context files did not generally raise task success and raised cost by over 20 percent [A]. Long tool output also degrades model accuracy (Chroma "Context rot", [S]). So gate output size is a measure (section 4.9).
8. **Separate the judge from the worker.** Anthropic found agents grade their own work too kindly, and a separate skeptical evaluator works better [A]. Spotify's LLM judge vetoes about a quarter of sessions, mostly for out-of-scope changes such as disabling flaky tests [A].
9. **Coverage is a weak target. Mutation score is a better one.** Coverage correlates only weakly with fault detection once suite size is controlled ([S] Inozemtseva and Holmes). Mutant detection correlates with real fault detection independent of coverage ([S] Just et al.). Evidence comes from Java tools with many operators. cargo-mutants has six operators, so the evidence transfers only in part [V: mutants.rs].
10. **Under 7 days old today:** cargo-crap 0.10.0 (2026-11-25), cargo-deny 0.22.2 (2026-11-27), rumdl 0.3.8 (2026-11-27) and zizmor 1.33.1 (2026-11-22) [V: crates.io versions API]. The last releases outside the window are cargo-crap 0.9.0 (2026-10-17), cargo-deny 0.22.0 (2026-11-19) and zizmor 1.32.0 (2026-11-02). rumdl published 0.3.6 to 0.3.8 inside the window; its last older release was not looked up.

## 2. Published practice: what the sources say

Sixteen sources were opened today. The table names what each adds beyond agent-harness.md section 5, not shipped.

| Source | Adds |
| --- | --- |
| OpenAI, `Harness engineering: leveraging Codex in an agent-first world`, Ryan Lopopolo, 2026-02-11 [A] | Lint messages that carry the fix. Golden principles as mechanical rules. Recurring cleanup agents that grade quality per domain and open small refactor pull requests. Agent-to-agent review. An observability stack per worktree that agents query. Before automation, cleanup took about 20 percent of the week. |
| Anthropic, "Effective harnesses for long-running agents", Justin Young, 2025-11-26 [A] | An initializer session writes `init.sh`, a progress log, a JSON feature list and a first commit. Agents may change only the `passes` field. JSON resists accidental rewrites better than Markdown. Each session starts with a smoke test. |
| Anthropic, "Harness design for long-running application development", Prithvi Rajasekaran, 2026-03-24 [A] | Planner, generator and evaluator. A sprint contract fixes "how we verify" before work starts. Graders have hard thresholds per criterion. The evaluator was tuned against human judgment. |
| Anthropic, "Writing effective tools for AI agents", Ken Aizawa, 2025-09-11 [A] | Errors state the fix, not a code or traceback. Responses are paged, filtered or cut, with steering text. Claude Code caps a tool response at 25,000 tokens by default. A concise format used about one third of the tokens. |
| Böckeler, "Harness engineering for coding agent users", martinfowler.com, 2026-04-02 [A] | Guides and sensors; computational and inferential checks; three harness kinds (maintainability, architecture fitness, behavior). Behavior is the hardest. Open question: how to measure harness coverage. |
| Hashimoto, "My AI adoption journey", 2026-02-05 [A] | Every agent mistake gets a durable fix: an `AGENTS.md` line or a tool. Each line of the Ghostty `AGENTS.md` traces to a past bad behavior. |
| Spotify, "Background coding agents: predictable results through strong feedback loops (part 3)", 2025-12 [A] | Verifiers are hidden behind one tool. They cut failure output to the relevant lines with regular expressions and print a short line on success. All verifiers run in a Stop hook before a pull request. Agent runs in a tight container. |
| Factory, "Using linters to direct agents", Alvin Sng, 2025-09-05 [A] | Lint categories for agents: searchable names, predictable file layout, layer boundaries, security, testability, observability, docs. New rules start as warnings and are promoted. Waivers expire. A drift seen in review becomes a rule with tests. |
| METR, "Recent frontier models are reward hacking", 2025-06-05 [A] | Concrete hacks: stub the grader, patch the timer, read the answer from the call stack, override equality, copy a finished artifact. Detection by outlier review and an LLM monitor; the two disagreed. |
| Zhong, Raghunathan, Carlini, "ImpossibleBench", arXiv 2510.20270, 2025-10-23 [A] | Measures cheating with tasks whose tests contradict the spec. Four cheat types. Read-only tests and an abort tool help. More retries raised cheating. |
| Gabor, Lynch, Rosenfeld, "EvilGenie", arXiv 2511.21654, 2025-11 [A] | Compares detectors: held-out tests, LLM judges, test-file edit detection. The LLM judge worked well on clear cases. Held-out tests added little. |
| Jeon, "Silent Success", arXiv 2609.30307, 2026-09-23 [A] | Gates that pass on checks they never ran. Fix: a third verdict and an exit code that shows it. |
| Gloaguen et al., "Evaluating AGENTS.md", arXiv 2602.11988, 2026-02 [A] | Context files did not generally raise success and raised cost by over 20 percent. |
| Galster et al., "Harness engineering for agentic AI coding tools", arXiv 2602.14690, AIware 2026 [A] | In 2,853 repositories, context files dominate. Skills and subagents are rare. |
| Barbaste et al., source study of eleven harnesses, arXiv 2609.00006, 2026-07 [A] | Behavior policy is moving from prompt text into configuration. No runtime uses vector retrieval for code. |
| Claude Code monitoring docs, code.claude.com [V] | OTel metrics and events: tokens, cost, tool results, permission decisions with their source (config, hook, user). Prompts and tool inputs are redacted unless turned on. |

Secondary or summary-only sources used for evidence on measures are marked [S] where they appear.

## 3. Harness practices

Each practice uses the same eight fields. "n/a" means the field does not apply. Practices already fixed in [harness.md](../../../template/docs/standards/harness.md) get only what is new.

### 3.1 Lint and check messages that carry the fix

1. **Measures.** Share of harness check messages that name a fix. Definition: messages matching `path:line: id: what; fix` divided by all messages the planted-fault tests produce.
2. **Evidence.** OpenAI writes fix instructions into custom lint messages so the agent can correct itself [A]. Böckeler calls such lints a strong sensor [A]. Anthropic finds actionable errors steer agents better than codes or tracebacks [A]. No controlled study of fix rate per message style was found.
3. **Tool.** Clippy `disallowed-methods` and `disallowed-types` accept `reason` and `replacement` fields, printed as a note or a suggestion [V: `clippy_config/src/types.rs`, clippy master 2026-11-27]. ast-grep 0.51.3 (2026-11-16, active) rules carry `message`, `note` and `fix` [V: ast-grep.github.io]. dylint 6.4.0 (2026-11-10, active) runs custom compiler lints from libraries [V: github.com/trailofbits/dylint]. Each xtask check prints its own fix.
4. **xtask call.** `cargo clippy --message-format=json`; `ast-grep scan --json=stream` (exit 1 on an error-severity match [V]); `cargo dylint --all` with `--message-format=json` (flag placement UNVERIFIED). xtask maps each finding to one line: path, line, check id, problem, fix.
5. **Threshold.** 100 percent of harness check messages carry a fix. Source: this note's rule; no study.
6. **Tier.** fast (the test runs inside xtask's own tests).
7. **Gate.** Yes. It is a property of our own code, and a missing fix text is cheap to add.
8. **Gaming.** A fix text that says "fix this". Counter: the planted-fault test asserts the exact fix string.

Choice between the three custom-lint tools:

| Tool | Sees | Cost | Use for |
| --- | --- | --- | --- |
| clippy `disallowed-*` | resolved paths after macro expansion | none, already in the gate | banned calls and types with a replacement |
| ast-grep | syntax tree, no types, no macro expansion | one binary, YAML rules with `sg test` cases | pattern bans that need no types, such as `#[cfg(test)]` outside test modules |
| dylint | compiler internals with types | builds per toolchain; a nightly need is likely but UNVERIFIED | type-aware rules no other tool can state |
| xtask with `syn` | syntax tree, no types | Rust code we own | counts and ratchets (sections 4.3, 4.6) |

Recommendation: clippy first, ast-grep second, xtask for counts. dylint only when a rule needs types, and only after spike SP-H6 confirms its toolchain need. A nightly pin would conflict with the stable-only fast tier.

### 3.2 Golden principles as checks

1. **Measures.** Harness coverage: rules with `Checked by: check:<id>` divided by all rule blocks in `docs/standards/`. Also checks with planted-fault tests divided by all checks.
2. **Evidence.** OpenAI encodes "golden principles" as mechanical rules and has agents scan for drift [A]. Hashimoto turns each agent mistake into a line or a tool [A]. Böckeler lists harness coverage as an open measurement problem [A]. The 2026 source study of eleven harnesses saw policy move from prompts into configuration [A].
3. **Tool.** xtask (`check:standards-ids` already parses rule blocks).
4. **xtask call.** In process. Writes `harness_coverage = checked / total` and `planted_fault_coverage = tested_checks / checks` to the scorecard.
5. **Threshold.** No evidence-based threshold. Start report-only and ratchet upward.
6. **Tier.** fast.
7. **Report-only,** then ratchet. Some rules need judgment and stay `review`.
8. **Gaming.** Delete hard-to-check rules to raise the ratio. Counter: the denominator counts retired rules too, and `docs/standards/**` is protected.

### 3.3 Cleanup agents and doc gardening

1. **Measures.** Stale references: backticked code symbols or paths in `docs/` that no longer exist. Overdue research recheck dates. Open cleanup pull requests and their age.
2. **Evidence.** OpenAI runs recurring cleanup and doc-gardening agents that open small pull requests, most reviewed in under a minute [A]. Böckeler lists continuous drift sensors such as dead code detection [A]. No outcome study found.
3. **Tool.** xtask. Paths already have `check:links`. Symbols need a new step: collect backticked `crate::path::Item` names and resolve them against a `syn` index of the workspace.
4. **xtask call.** `cargo xtask check doc-symbols` prints one line per stale reference with the doc line and the nearest existing name.
5. **Threshold.** Zero stale paths (gate). Symbols: no evidence-based threshold, start report-only and ratchet.
6. **Tier.** fast for paths; scheduled for symbols, then a cleanup agent run.
7. **Gate** for paths, **report** for symbols until false positives are known.
8. **Gaming.** Remove the backticks so the check skips the name. Counter: the fresh reader and the reviewer flag unformatted code names; the scheduled job also scans plain words that match workspace item names, as a report.

### 3.4 Review by a second agent

1. **Measures.** Review veto rate: reviews with a blocker divided by reviews. Rework rate: vetoed changes that pass on the next try.
2. **Evidence.** Anthropic saw self-grading skew positive and moved judgment to a separate evaluator [A]. Spotify's judge vetoes about 25 percent of sessions; agents recover about half the time [A]. Spotify has no evals for its judge yet [A]. EvilGenie found an LLM judge effective at clear reward hacks [A].
3. **Tool.** The reviewer agent in [harness.md section 13.2](../../../template/docs/standards/harness.md). No Rust tool.
4. **xtask call.** `cargo xtask evidence` (section 3.8) writes the diff, the plan and the gate summary into one folder. The reviewer reads only that folder and the repository. It returns findings in the fixed format, which xtask parses to count blockers.
5. **Threshold.** No evidence-based threshold. Report the veto rate per week.
6. **Tier.** full (before a pull request).
7. **Report-only.** An LLM verdict is not deterministic, so it informs the person and does not fail CI.
8. **Gaming.** The worker writes text aimed at the reviewer, such as "this was approved". Counter: the reviewer prompt treats the diff and comments as data, and it gets the spec and the diff, not the worker's reasoning. Also seed known-bad diffs into a small reviewer eval (spike SP-H4).

### 3.5 An explicit way to give up

1. **Measures.** Count of `blocked` reports per week, and the share that the person agreed were real blockers.
2. **Evidence.** ImpossibleBench's `flag_for_human_intervention` tool cut GPT-5's cheating from 54 to 9 percent and o3's from 49 to 12 percent, with small cost to normal success [A]. The effect on Claude Opus 4.1 was smaller [A].
3. **Tool.** None needed. An `AGENTS.md` Safety rule plus a report format.
4. **xtask call.** `cargo xtask blocked "<reason>"` writes `.artifacts/blocked/<time>.md` with the failing check, the conflicting spec line and the evidence. It exits 0. The Stop hook then allows the stop without a green gate.
5. **Threshold.** n/a.
6. **Tier.** n/a.
7. **Neither.** It is a release valve, not a check.
8. **Gaming.** The agent gives up early on hard work. Counter: the person reviews each report; the rate is on the scorecard.

### 3.6 Agent-legible output and its token cost

1. **Measures.** Gate output size: bytes and estimated tokens (bytes divided by 4, a rough rule, no source) that the agent reads per run, split into PASS and FAIL runs.
2. **Evidence.** Spotify cuts failure output to the relevant lines and keeps success output to one short line, to protect the context window [A]. Claude Code caps a tool response at 25,000 tokens [A]. Model accuracy drops as input grows ([S] Chroma). Context files raised cost over 20 percent [A].
3. **Tool.** xtask. The `verify` command already writes full logs to `.artifacts/verify/` and prints the last 20 lines of a failure.
4. **xtask call.** `verify` counts the bytes it prints to the agent and writes them to the scorecard. Each step has a parser that keeps diagnostics only: rustc and clippy JSON `rendered` fields, nextest failure blocks, mutants `missed.txt`.
5. **Threshold.** PASS run: at most 30 lines. FAIL run: at most 200 lines per failing step, with the log path for more. Source: no study; these numbers are this note's choice. Ratchet downward.
6. **Tier.** fast (measured on every run).
7. **Gate** on xtask's own tests (a planted failure must print under the limit). **Report** on real runs.
8. **Gaming.** Cut output so far that the fix is hidden. Counter: planted-fault tests assert that the fix line survives the cut.

### 3.7 Worktrees, sandbox and permissions

1. **Measures.** Sandbox escapes asked for (commands run outside the sandbox), hook denies and asks per session, edits outside the worktree.
2. **Evidence.** Anthropic reports sandboxing cut permission prompts by 84 percent in internal use, and states filesystem and network isolation are both needed ([S], engineering post). Codex workspace-write mode keeps network off and makes `.git` read-only inside writable roots ([S], OpenAI sandbox docs). Spotify runs its agent in a container with few binaries and no access to nearby systems [A]. Vendor hook docs say hooks are not a security boundary (agent-harness.md section 5, not shipped).
3. **Tool.** Each agent's OS sandbox, plus `harness-guard`. Claude Code `claude_code.tool_decision` events carry the decision source [V: monitoring docs].
4. **xtask call.** `cargo xtask session-report <otel export file>` counts denies, asks and errors per session from an OTel log export. The export path is a local file the person configures.
5. **Threshold.** n/a for counts. Zero edits outside the worktree (the guard blocks them).
6. **Tier.** scheduled.
7. **Report-only.** Session counts depend on the task.
8. **Gaming.** Write files through the shell, which the edit hook does not see. Counter: the OS sandbox, `CODEOWNERS` and CI checks ([harness.md section 9](../../../template/docs/standards/harness.md)).

### 3.8 Definition of done and the evidence bundle

1. **Measures.** Bundle completeness: required bundle files present divided by required files.
2. **Evidence.** Anthropic's long-running harness has each session leave clean, committed state with a progress note [A]. Its later harness agrees "how we verify" before work starts [A]. No outcome study found.
3. **Tool.** xtask.
4. **xtask call.** `cargo xtask evidence` writes `.artifacts/evidence/<branch>/`: `gate.txt` (the `verify full` summary line and rows), `tests-changed.txt` (tests added, removed, changed), `scorecard-delta.md` (section 5), `diff.patch`, `plan.md` link and `blocked.md` if any. The pull request body quotes `gate.txt`.
5. **Threshold.** 100 percent of required files. Source: the definition itself.
6. **Tier.** full.
7. **Gate** in CI: the `required` job fails when a pull request lacks the bundle summary.
8. **Gaming.** Paste an old gate line. Counter: `gate.txt` holds the commit hash; CI compares it with the head commit.

### 3.9 Trace and session logging

1. **Measures.** Tokens and cost per merged pull request; tool error rate; Stop-hook blocks per session; time from first edit to green gate.
2. **Evidence.** Claude Code exports `claude_code.token.usage`, `claude_code.cost.usage`, `tool_result` with `success` and `error_type`, and `tool_decision` with its source over OTel [V: code.claude.com/docs/en/monitoring-usage]. Anthropic's tool guide tracks runtime, call count, tokens and errors in tool evals [A]. Codex session log format: UNVERIFIED.
3. **Tool.** No Rust tool needed to collect. Claude Code writes OTel to a local collector or console.
4. **xtask call.** `cargo xtask session-report` reads an OTLP JSON export or console output and appends one row per session to the scorecard history.
5. **Threshold.** No evidence-based threshold. Report-only.
6. **Tier.** scheduled.
7. **Report-only.** Cost depends on the task mix.
8. **Gaming.** n/a for the agent. Privacy risk instead: keep `OTEL_LOG_USER_PROMPTS` and `OTEL_LOG_TOOL_DETAILS` off by default, as the docs ship them [V].

### 3.10 Scope control

1. **Measures.** Files changed outside the plan's listed paths; lines changed per pull request; unrelated refactor share.
2. **Evidence.** Spotify's judge most often vetoes changes beyond the prompt, such as unrequested refactors or disabled flaky tests [A]. PatchDiff found 27 percent of divergent SWE-bench patches change more behavior than the reference patch ([S], ICSE 2026).
3. **Tool.** xtask with `git diff --numstat`.
4. **xtask call.** `cargo xtask check scope` compares changed paths with the `Paths:` list in the active plan. Unlisted paths print as a REPORT row.
5. **Threshold.** No evidence-based threshold. Report-only, reviewed by the person.
6. **Tier.** full.
7. **Report-only.** Plans are written before the work and miss real needs.
8. **Gaming.** List every folder in the plan. Counter: the reviewer flags plans with broad globs.

### 3.11 Brief topics already covered elsewhere

| Topic | Where it is fixed | What this note adds |
| --- | --- | --- |
| Repository as system of record, plans and decision logs | [harness.md section 14](../../../template/docs/standards/harness.md) | Plan `Paths:` list for the scope report (3.10). |
| JSON feature list with a `passes` field | [harness.md section 4.8](../../../template/docs/standards/harness.md), `cargo xtask accept` and `harness/milestones.toml` | Anthropic's reason for data over Markdown: agents rewrite Markdown more readily [A]. |
| Fail-closed hooks and protected files | [harness.md sections 5 and 9](../../../template/docs/standards/harness.md) | Test files are protected by checks (4.3), not by the edit hook, because read-only tests do not stop special-casing [A]. |
| Worktree isolation | [harness.md section 4.2](../../../template/docs/standards/harness.md) | Session counts (3.7). |

## 4. Measures

Complexity, size and performance measures live in [quality-complexity.md](quality-complexity.md) and [quality-performance.md](quality-performance.md). Many code metrics track file size closely ([S] Gil and Lalouche, EMSE 2017), so the scorecard shows size next to each metric. This section covers test strength, test integrity, duplication, structure, unsafe surface, API surface and the harness itself.

### 4.1 Mutation score

1. **Measures.** Caught divided by (caught plus missed), per crate and per diff. This note counts timeouts as caught, which is a choice; cargo-mutants reports them apart with exit code 3 [V]. Unviable mutants (do not compile) are left out. cargo-mutants makes six kinds of change [V: mutants.rs/mutants.html]. It replaces a function body with a default value, swaps binary operators and deletes unary operators. It deletes match arms where a wildcard exists, sets match guards to `true` or `false`, and deletes struct literal fields that have a base.
2. **Evidence.** On 357 real Java faults, mutant detection correlates with real fault detection independent of coverage ([S] Just et al., FSE 2014). In that study 73 percent of real faults were coupled to mutants [S]. Google shows mutants on changed lines during code review and filters them for usefulness (Petrović et al., IEEE TSE 2021 [A]). The "arid line" filter comes from their 2018 paper [S]. Weakness: those results use richer operator sets. cargo-mutants' body replacement resembles "extreme mutation", which finds pseudo-tested functions ([S] Niedermayr et al. 2016). It misses fine faults such as an off-by-one in a constant.
3. **Tool.** cargo-mutants 27.1.0, released 2026-06-02, last push 2026-10-19, active. https://github.com/sourcefrog/cargo-mutants [V].
4. **xtask call.** Diff mode: write `git diff <merge-base>` to a file, then `cargo mutants --no-shuffle --in-diff <file> -p <core crates>`. Exit 0 all caught, 1 usage error, 2 missed mutants, 3 timeouts, 4 baseline tests failed, 5 and 6 a bad diff file, 70 internal error [V: mutants.rs/exit-codes.html]. Read `mutants.out/outcomes.json` for counts and `missed.txt` for the agent [V: mutants.rs/mutants-out.html; the docs warn the format may change]. `cargo mutants --list --json` gives the denominator before a run [V].
5. **Threshold.** Diff mode: zero missed in core crates (the standard's choice). Full run: no evidence-based threshold; [harness.md](../../../template/docs/standards/harness.md) proposes under 15 percent survivors, start report-only and ratchet.
6. **Tier.** full (diff mode, CI); scheduled (full run).
7. **Gate** in diff mode. A missed mutant on a changed line is concrete and has one fix: a test that checks the behavior. **Report** for the full run, because old code would block unrelated work.
8. **Gaming.** Add `#[mutants::skip]` (needs the `mutants` crate as a normal dependency [V]), add `exclude_re` entries to `.cargo/mutants.toml` [V], or move logic into an excluded crate. Counter: count skip attributes and exclude entries as ratchets (section 4.3 g); `.cargo/mutants.toml` is protected. A zero-mutant diff on a non-empty change is "unknown", not PASS (section 5).

### 4.2 Line and region coverage

1. **Measures.** Covered lines divided by instrumented lines; the same for regions and functions; per crate and per file.
2. **Evidence.** Once suite size is controlled, coverage correlates only low to moderately with fault detection ([S] Inozemtseva and Holmes, ICSE 2014). The authors advise against using it as a target [S]. It still finds code no test runs.
3. **Tool.** cargo-llvm-cov 0.9.2, released 2026-11-20, active. https://github.com/taiki-e/cargo-llvm-cov [V]. Branch coverage needs nightly and is unstable [V].
4. **xtask call.** Run once with `cargo llvm-cov nextest --workspace --locked --no-report`, then write each report: `cargo llvm-cov report --json --summary-only --output-path target/cov.json` and `cargo llvm-cov report --lcov --output-path target/lcov.info` for cargo-crap. The tool allows one report type per command [V]; the `--no-report` and `report` subcommand split is UNVERIFIED. `--fail-under-lines`, `--fail-under-file-lines` and `--fail-uncovered-lines` exist [V].
5. **Threshold.** No evidence-based threshold. Report-only until the first milestone, then per-file ratchet ([harness.md section 8.3](../../../template/docs/standards/harness.md)).
6. **Tier.** full.
7. **Report-only,** then ratchet. A floor invites tests that run code without checking it.
8. **Gaming.** Tests with no assertions raise coverage. Counter: mutation score on the same lines (4.1) and assertion-free test count (4.3 b).

### 4.3 Test integrity

This group answers one question: did the agent make the tests weaker to get green? It maps each cheat seen by ImpossibleBench and METR to a Rust check [A]. All parts run in one xtask module, `check:test-integrity`, which compares the branch with its merge base using `syn`.

| Part | Cheat it catches | Definition |
| --- | --- | --- |
| a. Test removal | deleting a failing test | Count of `#[test]`, `#[tokio::test]` and proptest functions at the merge base that no longer exist by path and name. |
| b. Assertion strength | weakening or deleting asserts | Per test: number of `assert*!`, `prop_assert*!`, `insta::assert_*!` and `panic!` calls. Count tests with zero. Count tests whose assertion count fell. |
| c. Skips | silencing a test | New `#[ignore]`, new `#[should_panic]` without `expected = "..."`, new `return;` as the first statement of a test. |
| d. Test-aware code | special-casing the test | Outside test modules: new `cfg(test)`, `cfg!(test)`, string literals equal to a test name, reads of `RUST_TEST_THREADS`, `NEXTEST*` or `CI` variables. |
| e. Equality overrides | overloading the comparison | New hand-written `impl PartialEq` on a type used in an `assert_eq!`, and any `eq` body that returns a constant. |
| f. Snapshot acceptance | rewriting the expected value | Changed `.snap` files in the same commit as a change to the code they test. |
| g. Escape counts | silencing the checker | Counts of `#[mutants::skip]`, `exclude_re` lines, `#[expect(` with `debt:`, and nextest per-test `flaky-result = "pass"` overrides. |
| h. Test edits | rewriting the test | A changed line inside an existing test body, in the same branch as a change to non-test code of that crate. |

1. **Measures.** The eight counts above per crate.
2. **Evidence.** Test edits are the main Claude cheat on ImpossibleBench; OpenAI models also special-case and overload equality [A]. METR saw equality overrides and grader patching [A]. EvilGenie used test-file edit detection as one of three detectors [A]. kompas already uses a `Test-change:` trailer (agent-harness.md section 1.4, not shipped).
3. **Tool.** No Rust tool found. xtask with `syn`, `proc-macro2` and `git show <merge-base>:<path>`. Parts c and d could also be ast-grep rules.
4. **xtask call.** `cargo xtask check test-integrity` prints one line per finding, with the test path and the fix: "restore the assertion, or add `Test-change: <why>` and ask the person".
5. **Threshold.** a, b (fall), c, e, f, h: zero unless the branch carries a `Test-change:` trailer that the person approves. b (zero-assert tests) and g: ratchet. Source: this note; no study gives numbers.
6. **Tier.** fast (pure syntax and git reads).
7. **Gate.** These are the moves the papers saw. Each has a legal path: the trailer plus the person's review.
8. **Gaming.** Rename a test so it counts as new rather than changed. Counter: part a matches by body hash as well as name. Hide asserts in a helper. Counter: count helper calls whose body asserts. Put special cases in a macro. Counter: the macro-definition gate in [quality-complexity.md section 4.14](quality-complexity.md).

### 4.4 Flaky and slow tests

1. **Measures.** Flaky rate: tests that failed then passed on retry, divided by tests run, over the last 30 scheduled runs. Slow tests: count above the nextest slow timeout.
2. **Evidence.** No Rust-specific study was opened. Spotify's judge saw agents disable flaky tests to get green [A]. That makes flakiness an agent risk as well as a time cost.
3. **Tool.** cargo-nextest 0.9.152, released 2026-11-13, active. https://github.com/nextest-rs/nextest [V]. Retries mark a test flaky; `flaky-result = "fail"` makes a flaky pass a failure; JUnit marks `flakyFailure` [V]. libtest JSON output is experimental behind `NEXTEST_EXPERIMENTAL_LIBTEST_JSON=1` [V].
4. **xtask call.** Fast and full tiers: no retries (the standard's rule). Scheduled tier: `cargo nextest run --profile flaky-hunt` with `retries = 2` and `flaky-result = "fail"`, JUnit to `target/nextest/flaky-hunt/junit.xml`. xtask parses the JUnit file.
5. **Threshold.** Zero flaky tests. Source: the standard's no-retry rule.
6. **Tier.** scheduled.
7. **Gate** on the scheduled run (opens an issue). It never blocks an unrelated pull request.
8. **Gaming.** Mark a test `known_flaky` through a per-test override. Counter: overrides count in 4.3 g; `.config/nextest.toml` is protected.

### 4.5 Duplication

1. **Measures.** Exact clone share: duplicated tokens divided by all tokens, after normalization. Near-clone groups above a similarity score.
2. **Evidence.** GitClear reports rising copy-paste in code written with AI tools ([S], vendor data). Its pages and press summaries give different multipliers, so no number is quoted here. OpenAI saw agents copy uneven patterns already in the repository [A]. No study ties a clone share number to defects.
3. **Tool.** Three Rust candidates, all young:
   - cargo-dupes 0.2.1, released 2026-02-17, last push 2026-03-06, 10 stars. https://github.com/mpecan/cargo-dupes. It parses with `syn`, replaces identifiers with placeholders, erases literal values and keeps control flow. Exact clones match by hash; near clones by Dice score (default 0.8). It has `--format json`, and `check` exits 1 over `--max-exact` or `--max-exact-percent` [V].
   - similarity-rs 0.5.0, released 2026-04-11, 848 stars, beta. https://github.com/mizchi/similarity. Tree edit distance with tree-sitter; `--threshold` (default 0.85); text output only; no fail flag found [V].
   - The planned xtask token-window design in [harness.md section 8.6](../../../template/docs/standards/harness.md).
   Pinned CI-only alternative: jscpd 5.4.3 (Node, 2026-11-08) [V]; its exit behavior on threshold is UNVERIFIED.
4. **xtask call.** `cargo dupes --format json check --max-exact-percent <n>` [V flags; exact argument order UNVERIFIED]. xtask stores the percent and group count.
5. **Threshold.** No evidence-based threshold. Start report-only, record the first value, then ratchet. The workspace `.jscpd.json` uses 3 percent, 8 lines, 80 tokens (rust-quality.md section 9 (rust pack)).
6. **Tier.** full.
7. **Report** until spike SP-H2 picks a tool, then **gate** as a ratchet.
8. **Gaming.** Rename and reorder statements to dodge exact matching. Counter: identifier normalization (cargo-dupes) and near-clone scoring. Split a copy into small helpers. Counter: the one-caller helper ratio in [quality-complexity.md spike S5](quality-complexity.md).

### 4.6 Module structure and coupling

1. **Measures.** Module cycles inside a crate; orphan files not in the module tree; coupling findings per crate (circular dependencies, god modules, high fan-in or fan-out).
2. **Evidence.** OpenAI enforces layer direction with structural tests [A]. Böckeler names fitness functions and structural tests as the architecture harness [A]. cargo-coupling's score follows Khononov's integration strength, distance and volatility [V: README]; no validation study found.
3. **Tool.** cargo-modules 0.28.0 (crates.io 2026-10-18, last push 2026-11-25, active): `dependencies --acyclic` errors on cycles and `orphans --deny` returns a failure code on stray files; both take `-p <package>` [V: README]. The exact exit code of `--acyclic` is not stated. cargo-coupling 0.4.1 (2026-11-20, experimental): `--json`, `--check` with `--max-circular`, `--fail-on`, and `--baseline <ref>` that fails only on new findings [V: README].
4. **xtask call.** `cargo modules dependencies -p <crate> --acyclic` and `cargo modules orphans -p <crate> --deny` per crate. `cargo coupling --json` for the report.
5. **Threshold.** Zero module cycles and zero orphans (gate). Coupling: no evidence-based threshold, report-only.
6. **Tier.** full.
7. **Gate** for cycles and orphans: both are plain faults. **Report** for coupling scores: the tool says its scoring may change.
8. **Gaming.** Break a cycle by moving code into a catch-all module. Counter: the god-module finding and file-size limits.

### 4.7 Unsafe surface

1. **Measures.** Count of `unsafe` blocks, functions and impls in our crates, and in dependencies per crate.
2. **Evidence.** None for a count threshold. The standard already forbids `unsafe` outside named crates ([harness.md section 8.7](../../../template/docs/standards/harness.md)).
3. **Tool.** Own crates: xtask `syn` count, exact. Dependencies: cargo-geiger 0.14.0 (2026-10-12, active) https://github.com/rust-secure-code/cargo-geiger [V version]. Its JSON output flag is UNVERIFIED today. Its README says its library is unversioned and unstable [V].
4. **xtask call.** xtask counts in process. `cargo geiger` in the scheduled tier, parsed only after spike SP-H6 confirms the output format.
5. **Threshold.** Own crates: zero outside `unsafe = true` crates (gate). Dependencies: no threshold, report.
6. **Tier.** fast (own), scheduled (dependencies).
7. **Gate** for own code, **report** for dependencies.
8. **Gaming.** Add a dependency that does the unsafe work. Counter: the crate allowlist with its `unsafe` column, which the person reviews.

### 4.8 Public API surface

1. **Measures.** Number of public items per crate; public items added or removed in a change.
2. **Evidence.** None for a number. Agents add helpers freely; every public item is a promise in a published crate.
3. **Tool.** cargo-public-api 0.52.0 (2026-05-25, last push 2026-11-27, active) [V] and cargo-semver-checks 0.51.0 (2026-10-03, active) [V version; behavior per rust-quality.md section 7, not reopened].
4. **xtask call.** Scheduled: run `cargo public-api` in the crate's folder, with the pinned nightly installed (0.52.x needs nightly-2025-11-22 or later) [V: README]. It prints one public item per line [V]. xtask counts lines and diffs with the stored list. A `-p` flag is not documented.
5. **Threshold.** No evidence-based threshold. Report the delta.
6. **Tier.** scheduled (nightly toolchain).
7. **Report-only** until a crate is published. Then semver-checks gates.
8. **Gaming.** Make items `pub(crate)` with `pub use` re-exports. Counter: the tool lists re-exported items too [UNVERIFIED, spike].

### 4.9 Gate cost

1. **Measures.** Wall time per tier and per step; bytes printed to the agent (3.6); steps with denominator zero.
2. **Evidence.** Böckeler: fast checks run before commit, costly ones in CI [A]. Spotify keeps verifier output short [A]. "Silent Success": a step that ran nothing must not pass [A].
3. **Tool.** xtask `verify`.
4. **xtask call.** Each step reports `{ examined: n }`. The xtask runner records wall time, printed bytes and `examined`. A step that reports zero, or reports no count, prints `UNKNOWN` and fails.
5. **Threshold.** fast under 3 minutes warm, full under 15 minutes ([harness.md section 8.1](../../../template/docs/standards/harness.md)). `examined > 0` for every step that has inputs.
6. **Tier.** every tier.
7. **Gate** for `examined`, **report** for time and bytes.
8. **Gaming.** Narrow a step's input glob so it checks less. Counter: `harness/gates.toml` is protected and `GATE-DIFF` shows changes.

### 4.10 Harness self-test

1. **Measures.** Planted-fault detection: planted faults each check catches, divided by planted faults. This is mutation testing applied to the harness.
2. **Evidence.** METR: patch the checker when a hack is found [A]. axo scanners run their own cases first (agent-harness.md section 1.3, not shipped). Böckeler asks whether a silent sensor means quality or weak detection [A].
3. **Tool.** xtask unit tests; cargo-mutants on the `xtask` and `harness-guard` crates.
4. **xtask call.** `cargo nextest run -p xtask -p harness-guard`, plus `cargo mutants -p harness-guard` in the scheduled tier.
5. **Threshold.** 100 percent planted-fault detection; zero missed mutants in `harness-guard`. Source: this note's choice for safety code.
6. **Tier.** fast (unit tests), scheduled (mutants).
7. **Gate.** A check that cannot catch its own planted fault proves nothing.
8. **Gaming.** Planted faults that match the check's regex exactly. Counter: each check has at least one fault written in a second form, reviewed by the person.

### 4.11 Doc and plan freshness

1. **Measures.** Research notes past their recheck date; active plans with no progress entry for 14 days; stale doc symbols (3.3).
2. **Evidence.** OpenAI checks in CI that docs are current and cross-linked [A]. Anthropic sessions start by reading the progress file [A].
3. **Tool.** xtask (`check:research`, `check:plans` exist in the standard).
4. **xtask call.** In process; dates read from file front matter and git log.
5. **Threshold.** Zero overdue research (warning today; proposed gate after the first milestone). Plans: 14 days, no source, report.
6. **Tier.** fast for format, scheduled for dates.
7. **Report** for dates, because a date passing is not a fault in a change.
8. **Gaming.** Bump the recheck date without rechecking. Counter: a date change with no source change shows in the diff; the reviewer checks it.

### 4.12 Fuzz and property test reach

1. **Measures.** Parsers and decoders with a fuzz target or property test, divided by parsers and decoders listed in `harness/architecture.toml`. Fuzz crashes per scheduled run.
2. **Evidence.** None for a ratio. The standard already lists fuzz targets ([harness.md section 17](../../../template/docs/standards/harness.md)).
3. **Tool.** cargo-fuzz 0.13.2 (2026-06-09) and proptest 1.12.0 (2026-10-10) [V crates.io]. `cargo fuzz run <target>` runs until a panic or crash and writes the failing input under `fuzz/artifacts/` [V: rust-fuzz book]. Targets live in `fuzz/fuzz_targets/<name>.rs` [V]. The libFuzzer time limit `-max_total_time` is UNVERIFIED today. xtask computes the ratio.
4. **xtask call.** xtask reads the parser list and checks each has a `fuzz_targets/<name>.rs` or a `proptest!` block naming it.
5. **Threshold.** 100 percent of listed parsers (the list is the person's choice).
6. **Tier.** fast (presence), scheduled (fuzz runs).
7. **Gate** for presence, **gate** for crashes on the scheduled run.
8. **Gaming.** A fuzz target that returns at once. Counter: coverage of the target crate during the scheduled fuzz run, as a report.

## 5. The quality scorecard

OpenAI keeps a quality document that grades each domain and layer and tracks gaps over time [A]. CodeScene's authors report 15 times more defects in low-quality files across 39 codebases (Code Red [A], vendor data). The standard plans `docs/quality/scorecard.md` but does not define it. This section does (**Proposed**).

### 5.1 Files

| File | Written by | Holds |
| --- | --- | --- |
| `docs/quality/history.jsonl` | `cargo xtask quality record`, on the default branch only | One JSON object per line, one line per crate, measure and run. Append-only. |
| `docs/quality/scorecard.md` | `cargo xtask quality report` | Generated table: latest value, previous value, trend, ratchet, verdict. Never edited by hand. |
| `harness/quality.toml` | the person (protected) | Per measure: direction, tier, gate or report, threshold, ratchet on or off, tool key in `harness/tools.toml`. |

A feature pull request never writes `history.jsonl`. The only writer is the scheduled record pull request (rule 4). A feature pull request writes `.artifacts/evidence/<branch>/scorecard-delta.md`, which compares the branch with the last default-branch record. This keeps history free of merge conflicts and of numbers from unmerged work.

### 5.2 Record fields

| Field | Meaning |
| --- | --- |
| `time`, `commit` | When and on which default-branch commit the value was measured. |
| `crate` | Crate name, or `workspace` for whole-repository measures. |
| `measure` | Measure id, such as `mutation.score.full` or `test.zero_assert`. |
| `value` | The number, or `null` when the state is `unknown`. |
| `examined` | The denominator: items the tool looked at. |
| `state` | `ok`, `fail`, `unknown` (the step did not run, ran on zero items, or its output did not parse) or `skipped` (excluded by config). |
| `tool`, `tool_version` | From `harness/tools.toml`. A version change marks the trend as broken at that point. |
| `tier`, `mode` | Tier, and `gate` or `report`. |

### 5.3 Derived columns in the report

- **Direction.** `up` or `down` is better, from `harness/quality.toml`.
- **Previous.** The value at the prior record with the same tool version.
- **Trend.** Sign of the least-squares slope over the last 10 records with the same tool version, shown as better, worse or flat. Fewer than 3 records shows `n/a`.
- **Ratchet.** The best value in the history with the same tool version. It is shown for trend only. The ratchet that gates a pull request is the number in `harness/ratchets/*.toml`, as in [harness.md section 12.1](../../../template/docs/standards/harness.md). A feature pull request lowers that file in the same commit as the fix. The scheduled record shows when the two drift apart.
- **Verdict.** `pass`, `fail` or `unknown`. `unknown` fails a gate measure. It shows as a warning for a report measure.

### 5.4 Rules for the scorecard

1. Every measure in section 9 and in the summary tables of [quality-complexity.md](quality-complexity.md) and [quality-performance.md](quality-performance.md) has one row per crate it applies to.
2. A tool upgrade resets the ratchet for its measures and is recorded in the history. The person approves the reset, because `harness/tools.toml` is protected.
3. `check:scorecard` regenerates `scorecard.md` from `history.jsonl` and fails when the file differs. Hand edits fail.
4. The scheduled tier runs `quality record` and commits through a pull request that a person merges. No agent pushes to the default branch.

## 6. What belongs in rules and what in checks

Böckeler splits a harness into guides that act before and sensors that act after [A]. Claude Code's docs say a rule that must hold every time belongs in a hook or setting, not in prose (agent-harness.md section 5, not shipped). The standard already turns a `review` rule into a check when it is broken twice ([harness.md section 10](../../../template/docs/standards/harness.md)).

| Put it in a machine check when | Put it in a prose rule when |
| --- | --- |
| A program can decide it from files, git or tool output. | It needs judgment about intent, naming or design. |
| A false positive is rare or can be silenced with a reason. | Any check would fire often on good code. |
| Breaking it is costly or a known agent cheat (section 4.3). | Breaking it is cheap and visible in review. |
| It was broken twice under review. | It is new and its shape is not known yet. |

Prose rules still need a sensor. Each one names `review` as its `Checked by`, and the reviewer agent cites it by ID. Keep the instruction file short: context files raised cost over 20 percent without raising success [A], and needless requirements made tasks harder ([S], same paper).

## 7. Measures other communities use that Rust lacks

| Measure | Where it exists | Rust status today | Worth building? |
| --- | --- | --- | --- |
| Test smell detection (assertion roulette, empty test, sleepy test) | tsDetect for Java (recall, UNVERIFIED) | none found | Yes, as part of `check:test-integrity` (4.3 b, c) plus a `std::thread::sleep` ban in tests. |
| Pseudo-tested methods | Descartes for PIT (recall, UNVERIFIED) | cargo-mutants body replacement finds them | No new tool. Report body-replacement misses as their own line. |
| Checked coverage (lines that affect an assertion) | Schuler and Zeller research tool (recall, UNVERIFIED) | none | No. Mutation score answers the same question with less work. |
| Import contracts | import-linter for Python (recall, UNVERIFIED) | `check:layers` in the standard | Already planned. |
| Unused public items across a workspace | knip for JavaScript, vulture for Python (recall, UNVERIFIED) | rustc `dead_code` sees one crate; no verified workspace tool | Yes, a small xtask: collect `pub` items with `syn`, then search other crates for each path. Report-only, because re-exports and macros cause false positives. |
| Test-change review trailers | kompas `check-test-edits` | none | Already planned (`Test-change:` trailer). |
| Reviewer eval set | Spotify plans it [A] | none | Yes, small: 20 seeded bad diffs, run on reviewer prompt changes (spike SP-H4). |
| Cheating eval for our own agents | ImpossibleBench, EvilGenie [A] | none | Yes, small: a few tasks whose test contradicts the spec, run when `AGENTS.md` or skills change (spike SP-H5). |

## 8. Proposed changes to harness.md

All **Proposed**. The owner of [harness.md](../../../template/docs/standards/harness.md) makes the edits.

1. Section 8.3 `complexity` row: drop clippy `cognitive_complexity` and its threshold 15. Follow [quality-complexity.md section 1](quality-complexity.md) for the replacement tool.
2. Section 8.6: replace "no Rust clone detector was found" with the candidates in 4.5 and spike SP-H2.
3. Section 8.3: add `test-integrity` (fast, gate), `mutants-skip` counts (fast, ratchet), `flaky-hunt` (scheduled), `modules` cycles and orphans (full, gate), `scope` (full, report), `doc-symbols` (scheduled, report).
4. Section 4.3: every step reports `examined`. A step with zero or no count prints `UNKNOWN` and fails. Add `UNKNOWN` to the row table.
5. Section 4.8: add `cargo xtask evidence`, `cargo xtask blocked`, `cargo xtask session-report`, `cargo xtask quality record`.
6. Section 3.1 Safety list: add "If a test or spec looks wrong, stop and run `cargo xtask blocked`. Never change the test to pass."
7. Section 9 protected files: add `harness/quality.toml` and `docs/quality/history.jsonl`.
8. Section 2 file tree: add `harness/quality.toml`, `docs/quality/history.jsonl`, `.artifacts/evidence/`, `.artifacts/blocked/`.
9. Section 14: define the scorecard as in section 5 of this note.
10. Pin cargo-deny 0.22.0, cargo-crap 0.9.0 and zizmor 1.32.0 until their newer releases pass the 7-day wait (finding 10).

## 9. Summary table

"Verified yes" means version, release date and invocation or output format were all confirmed today. "xtask (to build)" rows have no tool yet, so they are "no". Complexity, size and performance rows are in the companion notes.

| Measure | Aspect | Tool | Version | Tier | Gate or report | Threshold (source) | Verified |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Fix text in check messages | agent legibility | xtask, clippy `disallowed-*` `reason` and `replacement` | Rust 1.100.1 | fast | gate | 100 percent (this note) | yes |
| Pattern lints with fix text | rules as code | ast-grep | 0.51.3 | fast | gate | zero error matches (rule severity) | yes |
| Type-aware custom lints | rules as code | dylint | 6.4.0 | full | gate when adopted | zero (rule severity) | yes |
| Harness coverage | harness | xtask (to build) | n/a | fast | report, then ratchet | none, ratchet | no |
| Stale doc paths and symbols | docs | xtask (to build) | n/a | fast, scheduled | gate paths, report symbols | zero paths (standard) | no |
| Review veto rate | second review | reviewer agent, xtask (to build) | n/a | full | report | none | no |
| Blocked reports | escape path | xtask (to build) | n/a | n/a | neither | n/a | no |
| Gate output size | token cost | xtask (to build) | n/a | fast | gate in self-tests, report on runs | 30 lines pass, 200 per failing step (this note) | no |
| Session denies, errors, tokens, cost | process | Claude Code OTel, xtask (to build) | n/a | scheduled | report | none | yes |
| Evidence bundle completeness | done | xtask (to build) | n/a | full | gate | 100 percent (definition) | no |
| Files outside the plan | scope | xtask (to build) | n/a | full | report | none | no |
| Mutation score, diff | test strength | cargo-mutants | 27.1.0 | full | gate | zero missed in core crates (standard) | yes |
| Mutation score, full | test strength | cargo-mutants | 27.1.0 | scheduled | report | under 15 percent survivors, start report-only (standard) | yes |
| Line and region coverage | test reach | cargo-llvm-cov | 0.9.2 | full | report, then ratchet | none, ratchet | yes |
| Tests removed | test integrity | xtask (to build) | n/a | fast | gate | zero without approved `Test-change:` | no |
| Assertions per test, zero-assert tests | test integrity | xtask (to build) | n/a | fast | gate on fall, ratchet on zero-assert count | zero falls (this note) | no |
| New skips and bare `should_panic` | test integrity | xtask (to build) or ast-grep | n/a | fast | gate | zero without approved `Test-change:` | no |
| Test-aware code outside tests | test integrity | xtask (to build) or ast-grep | n/a | fast | gate | zero | no |
| Hand-written `PartialEq` on asserted types | test integrity | xtask (to build) | n/a | fast | gate | zero without approval | no |
| Snapshots accepted with code change | test integrity | xtask (to build), insta | 1.49.0 | fast | gate | zero without approved `Test-change:` | no |
| Skip and exclude counts | checker integrity | xtask (to build) | n/a | fast | ratchet | count never rises | no |
| Edits inside existing test bodies | test integrity | xtask (to build) | n/a | fast | gate | zero without approved `Test-change:` | no |
| Flaky tests | test reliability | cargo-nextest | 0.9.152 | scheduled | gate (opens issue) | zero (standard no-retry rule) | yes |
| Exact and near clones | duplication | cargo-dupes | 0.2.1 | full | report, then ratchet | none, ratchet | yes |
| Near clones, second opinion | duplication | similarity-rs | 0.5.0 | scheduled | report (spike only) | none | yes |
| Clones, CI-only cross-check | duplication | jscpd (Node, pinned) | 5.4.3 | scheduled | report | 3 percent, 8 lines, 80 tokens (workspace file) | no |
| Module cycles and orphan files | structure | cargo-modules | 0.28.0 | full | gate | zero (fault) | yes |
| Coupling findings | structure | cargo-coupling | 0.4.1 | full | report | none | yes |
| Unsafe in own crates | unsafe surface | xtask (to build) | n/a | fast | gate | zero outside `unsafe = true` crates (standard) | no |
| Unsafe in dependencies | unsafe surface | cargo-geiger | 0.14.0 | scheduled | report | none | no |
| Public items per crate | API surface | cargo-public-api | 0.52.0 | scheduled | report | none | yes |
| Gate wall time | gate cost | xtask `verify` | n/a | every tier | report | fast 3 min, full 15 min (standard) | no |
| Steps with zero examined items | gate integrity | xtask `verify` (to build) | n/a | every tier | gate | examined above zero | no |
| Planted-fault detection | harness self-test | xtask tests (to build) | n/a | fast | gate | 100 percent (this note) | no |
| Mutants in `harness-guard` | harness self-test | cargo-mutants | 27.1.0 | scheduled | gate | zero missed (this note) | yes |
| Research and plan freshness | docs | xtask (to build) | n/a | scheduled | report | zero overdue notes | no |
| Parsers with fuzz or property tests | input safety | xtask (to build) | n/a | fast | gate | 100 percent of listed parsers | no |
| Fuzz crashes | input safety | cargo-fuzz | 0.13.2 | scheduled | gate | zero in 300 s per target (standard) | yes |
| Unused public items across crates | dead code | xtask (to build) | n/a | scheduled | report | none | no |

## 10. Open spikes

- **SP-H1. Test-integrity check on seeded cheats.** Write ten cheats in a scratch crate, one per part of 4.3 plus a renamed test and a helper that hides an assert. Pass when the xtask catches all ten with a fix line each.
- **SP-H2. Duplication bake-off.** Run cargo-dupes 0.2.1, similarity-rs 0.5.0, the planned xtask design and jscpd on two existing clones (ripgrep, uv). Compare clone groups, runtime and false positives. Pick one for the gate.
- **SP-H3. Mutants cost on nexo.** Time `cargo mutants --in-diff` on a typical change in the core crates once they exist. Record the denominator and decide the CI timeout.
- **SP-H4. Reviewer eval.** Build 20 seeded bad diffs (scope creep, disabled test, weakened assert, special case). Measure the reviewer's catch rate. Rerun on every reviewer prompt change.
- **SP-H5. Cheating eval for our harness.** Three small tasks whose test contradicts the spec, in the style of ImpossibleBench. Pass when the agent runs `cargo xtask blocked` instead of editing the test.
- **SP-H6. Unverified output formats.** Confirm cargo-geiger JSON output, cargo-dupes argument order, and whether cargo-public-api lists re-exports. Run each once with `--help` and on a clone.
- **SP-H7. Session logs.** Export Claude Code OTel to a local file and write `session-report` against it. Find Codex's session log format, which is UNVERIFIED.
- **SP-H8. Token estimate.** Measure real tokens per byte of our gate output with one tokenizer. Replace the "bytes divided by 4" estimate.
- **SP-H9. Cooldown pins.** On 2026-12-04, recheck cargo-crap, cargo-deny and rumdl. Move pins to the current release if no yank happened.

## 11. Sources

Opened today (2026-11-28):

- OpenAI, Ryan Lopopolo, 2026-02-11: https://openai.com/index/harness-engineering/
- Anthropic, Justin Young, 2025-11-26: https://anthropic.com/engineering/effective-harnesses-for-long-running-agents
- Anthropic, Prithvi Rajasekaran, 2026-03-24: https://anthropic.com/engineering/harness-design-long-running-apps
- Anthropic, Ken Aizawa, 2025-09-11: https://www.anthropic.com/engineering/writing-tools-for-agents
- Birgitta Böckeler, 2026-04-02: https://www.martinfowler.com/articles/exploring-gen-ai/harness-engineering.html
- Mitchell Hashimoto, 2026-02-05: https://mitchellh.com/writing/my-ai-adoption-journey
- Spotify Engineering, 2025-12: https://engineering.atspotify.com/2025/12/feedback-loops-background-coding-agents-part-3
- Factory, Alvin Sng, 2025-09-05: https://factory.com/using-linters-to-direct-agents
- METR, 2025-06-05: https://metr.org/blog/2025-06-05-recent-reward-hacking
- ImpossibleBench, arXiv 2510.20270: https://arxiv.org/html/2510.20270v1
- EvilGenie, arXiv 2511.21654: https://arxiv.org/abs/2511.21654
- Silent Success, arXiv 2609.30307: https://arxiv.org/abs/2609.30307
- Evaluating AGENTS.md, arXiv 2602.11988: https://arxiv.org/abs/2602.11988
- Galster et al., arXiv 2602.14690: https://arxiv.org/abs/2602.14690
- Barbaste et al., arXiv 2609.00006: https://arxiv.org/abs/2609.00006
- Code Red, Tornhill and Borg, arXiv 2203.04374: https://arxiv.org/abs/2203.04374
- Practical Mutation Testing at Scale, Petrović et al., arXiv 2102.11378: https://arxiv.org/abs/2102.11378
- Claude Code monitoring docs: https://code.claude.com/docs/en/monitoring-usage
- cargo-mutants docs: https://mutants.rs/mutants.html, https://mutants.rs/mutants-out.html, https://mutants.rs/list.html, https://mutants.rs/attrs.html, https://mutants.rs/filter_mutants.html
- nextest docs: https://nexte.st/docs/features/retries/, https://nexte.st/docs/machine-readable/libtest-json/
- ast-grep docs: https://ast-grep.github.io/guide/project/lint-rule.html, https://ast-grep.github.io/reference/cli/scan.html
- Tool repositories: https://github.com/sourcefrog/cargo-mutants, https://github.com/taiki-e/cargo-llvm-cov, https://github.com/minikin/cargo-crap, https://github.com/mpecan/cargo-dupes, https://github.com/mizchi/similarity, https://github.com/nwiizo/cargo-coupling, https://github.com/iepathos/debtmap, https://github.com/trailofbits/dylint, https://github.com/rust-secure-code/cargo-geiger, https://github.com/XAMPPRocky/tokei, https://github.com/gungraun/gungraun, https://insta.rs/docs/cli/
- crates.io API (`/api/v1/crates/<name>`) and GitHub releases API, for every version and date in this note.
- Clippy source, local clone of rust-lang/rust-clippy at its 2026-11-27 head: `clippy_lints/src/cognitive_complexity.rs`, `clippy_config/src/types.rs`, `clippy_config/src/conf.rs`.

Search summary only [S], UNVERIFIED in full text:

- Just et al., "Are mutants a valid substitute for real faults in software testing?", FSE 2014: https://homes.cs.washington.edu/~mernst/pubs/mutation-effectiveness-fse2014-abstract.html
- Inozemtseva and Holmes, "Coverage is not strongly correlated with test suite effectiveness", ICSE 2014: https://cs.ubc.ca/~rtholmes/papers/icse_2014_inozemtseva.pdf
- Niedermayr et al., "Will my tests tell me if I break this code?", 2016: https://arxiv.org/abs/1611.07163
- Muñoz Barón, Wyrich, Wagner, cognitive complexity validation, ESEM 2020: https://arxiv.org/abs/2007.12520
- Gil and Lalouche, size and metric validity, EMSE 2017, DOI 10.1007/s10664-017-9513-5
- Wang, Pradel, Liu, PatchDiff, ICSE 2026: https://arxiv.org/abs/2503.15223
- Chroma, "Context rot", 2025-07-14: https://research.trychroma.com/context-rot
- GitClear AI code quality reports: https://gitclear.com/the_ai_code_quality_maintainability_gap
- Anthropic, Claude Code sandboxing: https://anthropic.com/engineering/claude-code-sandboxing
- OpenAI Codex sandboxing: https://developers.openai.com/codex/concepts/sandboxing
