# Agent harness template: design

Status: **Proposed** (agent, 2026-12-05).

The owner can overrule decisions D-1 through D-9.
See the [rulings](rulings.md) for later decisions and their status.
The implementation notes describe the runner at commit `47267ed`.

## 1. Goal

Give any project the quality controls that nexo used.
These include rules with IDs, checks, skills, subagents, a gate runner, quality measures and continuous integration (CI).

The template has six goals.

1. Support all programming languages.
2. Support a folder without Git, a single repository, a monorepo and a folder of repositories.
3. Keep local edits during upgrades.
4. Improve the harness safely inside a workspace.
5. Let agents work independently. Group the few decisions that need owner approval.
6. Account for each nexo item. Record its destination or the reason for its removal in `provenance.toml`.

The inventory of nexo and earlier local harnesses stays outside this repository.
The [research notes](research/extraction/research.md) list the public sources.

## 2. Decisions

### D-1 One runner, written in Rust, shipped as one binary

The `runner/` crate contains the gate engine from nexo's `xtask`. It produces one binary, `harness`.
The binary runs without a Rust toolchain.

The design chose Rust for four reasons.

- A rewrite could lose tested behavior in about 37,000 lines of code.
  Tests cover typed steps, merge-base checks, quality rows and run records.
- A native binary starts quickly. The original design estimated 50 to 150 ms per interpreter call.
  The harness has since removed per-call agent hooks (R-92 and R-93).
- A static binary needs no separate runtime.
- An earlier local harness also uses Rust. Its lock and upgrade plan designs transfer directly.

The design rejected Python with `uv`. Ease of editing conflicts with D-7's controls on changes to the engine.

For version 1, run `(cd runner && cargo install --locked --path .)` in a local clone.
This lets rustup find the runner's toolchain file.
CI prepares [native binaries](guide/ci-tools.md#prepare-a-runner-bundle) for owner review. Only the owner can publish them.

**Installation and version checks.** A [required binary](guide/ci-tools.md#require-a-verified-runner) excludes custom installs and source builds (R-254).
By default, generated CI uses `[ci] install_harness` if the project sets it.
Otherwise, CI clones `[harness] template_repo` and installs from the commit in `[harness] runner_rev`.
With that commit, an adopter can [verify a private worker copy](guide/ci-tools.md#reuse-the-installed-runner)
before the source build. R-210 keeps the source checkout and the tool installer.
For a [compressed copy](guide/ci-tools.md#restore-a-compressed-runner), R-221 also checks the archive hash.
A [worker directory](guide/ci-tools.md#run-two-runner-revisions-on-one-worker) can hold several pinned builds during an upgrade (R-255).
A worker can [restore only the tools](guide/ci-tools.md#restore-only-the-template-tools) for routine jobs with a required binary (R-257).
The upgrade check still needs the full checkout.
In a Git checkout, retry an unknown revision or a failed branch query on the next Cargo build (R-309).
A detached HEAD needs no branch query retry.
Keep source archives without Git metadata eligible for normal build reuse.
Only `release:` and `github:` request a runner download. [Versioned releases](guide/ci-tools.md#publish-a-versioned-release) use `release:`.
For the installed `harness`, the generated commit install uses the fast setup limit.
Use [the pinned script](../runner/ci-install.sh) for a private `harness-ci` build when present.
An older commit keeps its original build command. See R-216.
An empty commit pin selects the tag `v<runner_version>` (R-30, R-81 and R-94).

`harness doctor` checks the configured toolchain, pinned tools and Git hooks.
For an installed runner, `verify --ci` checks the package version against `[project] runner_version` if set.
It reads the trusted copy of `harness/project.toml` (R-80). This version check cannot verify the source commit.

### D-2 Policy is data; template files are the same in every project

The original `xtask` compiled nexo policy into the engine as constants (xtask report, section 5).
The runner reads project data from files.

| File | Contents | Owner class |
| --- | --- | --- |
| `harness/project.toml` | name, owner, layout, units, VCS, forge, scratch paths, agent file limits, commit types and trailers | local |
| `harness/gates.toml` | steps per tier with `parser`, `scope` and `measure` | local, initially from packs |
| `harness/quality.toml` | quality rows with measure, stage, threshold and direction | local, initial values supplied |
| `harness/policy.toml` | autonomy tiers, command rules, protected and critical paths | local, protected rules from the merge base |
| `harness/tools.toml` | pinned tools and installation method | local, initial values supplied |
| `harness/harness.lock` | template version and digest of each installed file | generated |

Template standards, skills, agents, runbooks and checklists use no placeholders.
They refer to "the project" and "the owner" and use `project.toml` for values.
Most files stay identical across projects. Upgrades compare their digests.

`harness sync` generates the managed section of `AGENTS.md`, `CLAUDE.md`, `.claude/settings.json` and files under `.codex/`.
Depending on project settings, it also generates `CODEOWNERS`, CI workflows and Git hooks.
The `generated-drift` check fails when managed output differs from the expected files.

**Local settings.** A project's own top-level Codex keys take precedence.
The runner reports differences. It keeps existing Claude deny rules in `[agents] own_deny`.
Conflicts with project CI workflows and Git hooks can require manual resolution (R-82 and R-95).

### D-3 Upgrades use a lock file, not Copier

Copier would add a second generator and a Python dependency. Few files need generation (D-2).
The runner uses the lock and plan design from an earlier local harness (ADR-0037).

`harness upgrade --from <dir>` reads the template from a folder. Support for a Git reference is a later goal (R-14).
`harness.lock` records the template version and the file digests at installation.
Versioned migrations in `migrations/<version>.toml` handle renames and changes to key locations before the upgrade plan.

| Action | Result |
| --- | --- |
| `add` | Install the template copy at an absent path. A previous project copy can have different content. |
| `update` | Update a file that still matches its recorded digest. For a [merged path](packs.md), add missing TOML tables and keys or missing lines in other files. This action also applies to absent merged files. |
| `keep` | Leave the file unchanged. |
| `skip-edited` | Keep the local edit. Write the new template file beside it with the suffix `.harness-new`. |
| `skip-local` | Keep a file that belongs to the project. |
| `remove` | Delete an unchanged file that the template dropped unless `leave-linked` applies. |
| `leave-edited` | Keep a file that the template dropped if the local copy has edits. |
| `leave-linked` | Keep an unchanged Markdown file that another retained document needs. |

Both `leave` actions transfer the file to the project. Removing its lock entry counts as an upgrade.
If the plan removes a Markdown file, the runner examines regular Markdown files in the project.
It uses the planned text for additions and replacements. It follows local Markdown links through other dropped documents.
It reads only files from the plan or the project walker. A link cannot specify a new file to open.
The walker omits symbolic links, separate harness projects, caches and worktrees.
The scan cannot predict later edits from `sync`. It does not parse HTML or recover files that are already missing.
The preview lists possible file moves separately. Its file rows use paths before those moves.
A migration can rename a file before the runner applies the plan. Check links to the old path after each move.

`harness upgrade --check` prints the plan without changing files. Exit code 1 means an upgrade is due.
With a template repository and runner version, `ci.yml` runs `upgrade-check` on a clone of the pinned template.
This job stays outside `required` (R-30).

The agent runs the upgrade, resolves differences in `.harness-new` files and merges under D-6.
The preview reports pending copies beside files in the lock (R-117).
It also reports a change to the recorded defaults of an installed pack, even at the same version (R-197).
A pending copy alone does not make an upgrade due. A changed digest does.

### D-4 Layout is a setting

The `[workspace]` section of `project.toml` selects the layout and version control system (VCS).

```toml
[workspace]
layout = "repo"     # "folder" | "repo" | "monorepo" | "multi-repo"
vcs = "git"         # "git" | "none"
```

Local runs use one file lock per checkout at `.artifacts/verify.lock` (R-122).
A workspace run takes the lock of each selected checkout before it starts the checks.
The runner selects the scratch folder once per verification run (R-119).
It keeps gate results in `quality/` and report results in `quality-report/` under that folder.
If a step changes the setting, the next run uses the new folder.

Program steps inherit `CARGO_TARGET_DIR`, `CARGO_BUILD_TARGET_DIR` and `CARGO_BUILD_BUILD_DIR` (R-199).
A program step can set fixed values in `env`. With `--ci`, apply its `ci_env` last (R-238).
Set the tool search order after both tables. In this repository, `runner-clippy` and `runner-test`
set `CARGO_INCREMENTAL=0` only with `--ci` (R-300).
For recovery, use fresh target and intermediate folders for each checkout.
Rust test discovery and the merge base runner build each use a fresh `.harness-cargo` folder
in their own temporary worktree (R-201, R-202). Cleanup removes both folders with the worktrees.
The base runner reserves a fresh directory outside the checkout for each build (R-226).
Use the same path when free. If a folder or Git registration occupies it, use a unique path (R-307).
The Git registration query uses the inventory deadline when set. Otherwise it uses the base setup limit.
The runner removes only its own worktree. A stopped worker can leave files for the worker host to discard.
Both test inventories reserve private worktrees in project scratch space (R-227).
Each removes its own checkout. Never infer that a folder is stale from its commit ID.
The head keeps its own build for later tests.

**CI display (R-268, R-280).** For a successful whole Git gate, the top-level CI run can print
`Step results` after the timings and before the totals. Use v2 when a report-only step returns REPORT.
Include each such count from the step record, for example `REPORT:4=lint`. Use v1 otherwise.
A `links-online` row with timeouts and no error is a REPORT too (R-325). Its count is the timeout count.
A core step that becomes a report
keeps its original status. For example, `REPORT-PASS=commits` adds one report.
The line uses the final pass only. The merge base keeps its own result.
Keep all findings and timings first. Omit the line if the output has no room or the line exceeds 4096 bytes.
The [merge reader](guide/ci-tools.md#compare-step-results) checks the line when present.

**Folder without Git.** Each tier has its own file under `.harness/state/`.
Fast uses `snapshot.json`. Full and scheduled use `snapshot-full.json` and `snapshot-scheduled.json`.
The runner records file paths and digests at the start of verification.
It saves them only after a successful run of the complete tier.
A single step with `--step` does not update the snapshot. Checks that need history report `SKIP` with the reason "no VCS".

The runner writes each gate record and snapshot to a temporary file before renaming it (R-129).
It prepares the gate record first. It marks the snapshot as pending before replacing the snapshot file.
It publishes `gate.json` last. Only then can another reader use the new gate.
The runner clears the pending marker and records the completed run in the ledger.
A pending marker prevents the use of the new snapshot for a skip.
If the snapshot is pending or unreadable, the runner repeats eligible checks across the selected units.
A step that requires Git still reports SKIP. A focused retry leaves the snapshot unchanged.

A person runs `harness trust` at a terminal to record digests of `policy.toml`, `gates.toml` and `quality.toml`.
The record stays in the user's configuration directory. Its protection depends on the agent's write access there.
When the digests match, `verify` reports `no VCS, policy pinned`.
A missing record or a mismatch gives `advisory: no VCS, policy not pinned` (R-31).

Inside a Git checkout, the runner rejects a nested root without Git except in two cases (R-32).
The checkout ignores the folder or a workspace lists it as a repository.

The workspace and the child use the same tier for selection.
Version 1 held a shared result. Version 2 separated tiers but could combine distinct paths.
Version 3 preserves literal backslashes on Unix and requires UTF-8 file names (R-123).
After an upgrade, each tier treats every current file as changed.
It also uses the names in its version 2 snapshot to select checks for removed files.
An untiered `harness check` reads the fast snapshot. It leaves the snapshot unchanged.

**Group shutdown (R-281, Proposed).** On Linux and macOS, keep the timed-out step failed.
Give the runner up to two TERM requests to stop tests in other process groups.
A helper error does not cancel the next request. Wait up to 125 ms after the first helper
and 500 ms after the second. Limit each TERM helper wait to 250 ms.
Share 750 ms across both requests and pauses.
Always send KILL to the original group before reaping the leader. Reserve at least 250 ms of the
one-second signal budget for that helper. Process creation, scheduling and reaping can add time.
Tests in separate groups can survive. Isolate retries (R-166).

**Local verification (R-276, Proposed).** On Linux and macOS, `HARNESS_SUPERVISE_LOCAL=1` selects
the [same supervisor](../runner/src/verify/cancellation.rs) as CI for the `verify` command.
Use the socket for cancellation and stop active program groups as in R-191 and R-251.
Keep the local checkout lock, environment, snapshots, step deadlines and deferred checks.
Reuse the fast setup limit for the checkout lock. Share a separate setup limit across ledger waits in one report.
Check cancellation during those waits, before clearing records and between workspace checkouts.
The tier clock starts after checkout lock acquisition. A later ledger wait cannot undo a published gate.
Default local runs retain the terminal group. Isolate retries after interruption (R-166).

**Single repository.** Use the Git worktree as in nexo.

**Monorepo.** Each `[[unit]]` entry gives a `name`, `path` and `packs`.
A changed file selects the units that contain it. A shared build input outside the units selects all units.
A shared change also selects unit programs with local `when_changed` patterns. A folder glob such as `apps/*` expands to the actual folders.
A program step with `scope = "changed-units"` and `{packages}` in its arguments runs once per selected unit.
The `--all-units` option selects every package and includes the programs in each unit folder (R-115).
It keeps the actual change set for workspace checks. It does not select additional repositories or step IDs.
An empty package list cannot supply an argument. If no configured program can check the code, a whole tier reports UNKNOWN.

**Multi-repo workspace.** Git is optional at the root.
Each `[[repo]]` entry in `harness/workspace.toml` gives a `path`.
Each repository has its own `project.toml` and gates.
At the root, `harness verify fast` checks changed repositories and gives one report with results for each checkout.

`harness workspace list` looks for local standards, skills and policy before it looks at the root.
This lookup does not copy files. Inside a repository, `sync` reads the local policy.
Agents use `harness workon <repo> <branch>` to make a worktree for each Git change.
They edit folders without Git in place.

**Edit check limit.** `harness workspace check-edit <path>` reports whether the location follows the worktree rule.
There is no automatic hook to block an edit (R-92 and R-93).

### D-5 Language packs

Each pack has a `packs/<name>/pack.toml` file.
A pack can supply gate steps, quality rows, tool pins, additional standards and checklists for specific paths.
`init` combines the selected packs to create local files.
`upgrade` keeps local settings. It can write new pack defaults beside the local files with the suffix `.harness-new`.

| Pack | Scope |
| --- | --- |
| `core` | Common checks for all languages. This pack is always active. |
| `rust` | The nexo Rust setup, including lints, Clippy, cargo-deny, nextest, planted lint cases, `unsafe-scope` and `test-integrity`. |
| `python`, `typescript`, `go` | Baseline steps with generic parsers and a [Svelte check](packs.md#check-svelte-components). |
| `standards` | The rule files under `docs/standards/` except `agent-conduct.md`. No step reads them, nothing detects the pack, and a project opts in (R-342). |
| `docs` | The project documentation scaffolding: the doc index, ADR and plan templates, research and runbook folders, product pages, the improvement and layout guides, `ARCHITECTURE.md`, `SECURITY.md`, `THREATS.md`. No step needs them, nothing detects the pack, and a project opts in (R-343). |

To add a language, use [`harness upgrade --packs`](packs.md#add-a-pack-later).
Keep existing tool settings. Keep Cargo package selection for a root Rust pack unless the project specifies a provider.
A unit with its own program steps needs a configured check if the unit contains code.

Generic parsers include `exit-code`, `junit`, `sarif`, `lines` (regular expressions) and `test-output`.
With [`{junit}`](packs.md#isolate-junit-reports), the exporter and parser share one path per invocation (R-223).
For nextest, [`{nextest-junit}`](packs.md#isolate-nextest-reports) assigns one store per invocation (R-304).
Keep the selected profile. Read only its `junit.xml` in that store. Never fall back to a fixed path.
Fixed paths remain available. Both JUnit and nextest count one finding per test case with a failed attempt (R-224).
For both readers, each `failures` or `errors` count on the root or a nested suite must be zero for a clean result (R-303).
Decode XML references once. Allow a missing count. A repeated or unreadable count cannot establish a pass.
For nextest, match the root total to the cases that ran (R-247).
Each case needs a nonblank name and binary. Compare the pair after decoding XML references.
A duplicate invalidates the count.
Keep individual findings even when the count is invalid.
For nextest, read the first text segment of the selected failure or error (R-229).
If it has no panic marker, try the case’s stderr. An invalid location leaves the finding without a path or line.
`test-output` checks known test summaries. A reported failure takes precedence over a successful command exit.
A step that should examine inputs but examines none reports `UNKNOWN`.
The `test-lists` check compares test names at the head and merge base with commands from `[[test_list]]`.
It reports missing tests. Keep the reason for a missing comparison in the row header (R-230).
Count names from successful head lists. A zero total after collection fails HAR-09.
A failed head command still blocks the check. Compare the other units and record their findings.
Build the pinned search path once per check (R-231). Resolve the head’s project tools again for each list.
For each project tool, request only matching environment entries from the current Git index (R-232).
A timed language list shares its deadline and stream limits with that query on both revisions (R-233).
For Cargo, read the local lockfile state for each invocation (R-236).
Reuse a successful merge-base lookup for that path within the pass. Charge the query to the program deadline.
Rust also has a separate `test-integrity` check.
In CI, Rust lists the entire workspace on both revisions. Acceptance tests use the same package scope.
Check each nextest list in its own phase (R-245). Stop before checkout if the head list is invalid.
Reject repeated suite or case names within the same object. Require a known filter status for each case.
If the list gives a total, compare it with all cases before filtering.
When Rust source parses, CI reports the larger head count from source functions and selected nextest cases (R-228).
This lower bound avoids double counting. Keep the source count on a parse error.
A move must link one missing test to one new test in the expected packages (R-198).
A helper rename cannot explain a missing test.

**Retired hooks.** R-92 and R-93 removed agent hooks, pack rules for formatting and linting, and the `fails-first` step (QM-213).
`harness sync` removes earlier harness agent hooks and keeps project hooks. Git hooks and static permission rules remain.
For older settings, `harness hook <name>` exits with code 0 and takes no action.

### D-6 Autonomy by reversibility

`harness/policy.toml` defines the tiers. The runner generates Claude permissions and Codex rules from the same policy.
Both agents should give the same decision for each command.

| Tier | Scope | Who acts |
| --- | --- | --- |
| T0 | Read files and use local scratch space. | agent |
| T1 | Make reversible local edits, create branches and commit. | agent |
| T2 | Push an agent's own branch and open a pull request. Merge after `required` passes and an independent review finds no blocker. | agent |
| T3 | Change thresholds, add a dependency, accept an ADR or increase an escape-hatch count. | owner, in batches |
| T4 | Publish, tag, release, change forge settings or handle secrets or money. | owner only |

Actions determine authority. A protected path alone calls for review.
The runner defines a minimum list of critical paths in `CORE_FLOOR`.
These include policy, project settings, the runner pin, gates, quality rows, tools, CI workflows, `CODEOWNERS` and Git hooks.
No project setting removes these paths from the review list.

Agents put T3 items in `docs/owner-queue.md` and continue other work.
When the queue blocks all remaining work, the agent asks **one** question for all open items.
An approved plan or accepted ADR covers each step in it. Agents do not ask again for that decision.
The approval check for the head commit still applies to ADR acceptance and stricter projects.

**Local permissions.** A new project uses `unmatched = "allow"` (R-93).
Claude Code can run a shell command without asking if no deny rule matches.
MCP tools can still ask. An upgrade keeps the project's setting. This repository uses `unmatched = "ask"`.
In a headless run, policy treats `ask` as a denial. The agent records it with `harness blocked`.

The design favors a sandbox where the agent supports one.
Codex defaults to `workspace-write` with network access, `on-request` approval and `auto_review`.
Claude Code runs shell commands in its own sandbox (R-384).
Project settings can override these defaults (R-95).
Local permission rules, Git hooks, the ledger and `harness trust` can prevent or reveal mistakes.
A local agent with write access can change these controls.

**Parity limit.** The [parity test](../runner/src/policy/parity.rs) checks generated rules for core alone and core with Rust.
It models deny examples for both agents. It checks other `match` examples only for Claude.
A `not_match` example tests the patterns of its own rule. The new defaults have no known gaps in those examples. This repository keeps six local Git rule gaps.
The test does not run either agent. Acceptance test 4 remains a goal.

**Merge controls.** Git commands have no template deny rules. The forge controls branch history.
The default path checks report changes. CI still rejects local state and unauthorized ADR acceptance.
Only a code owner review can approve the head. Comment statuses have no effect.

The design recommends that the owner put `CODEOWNERS` on the default branch and require the `required` check and code-owner review.
The forge should dismiss stale approvals. A comment cannot replace a review that the forge requires.
Without branch protection, CI results and `CODEOWNERS` alone cannot prevent a merge.
The owner also configures `core.hooksPath` or connects the checks to existing Git hooks (R-95).

**Forge limit.** In this repository, the owner chose the `required` check alone (R-88).
A pull request that changes its CI workflow can then omit `protected-diff` and still pass `required`.

In Git, `harness sync` normally reads trusted project keys from the merge base.
These keys control CI, ownership and the commands that Git hooks call. R-80 lists the keys and fallback cases.

**Staged CI settings (R-262, Proposed).** An installed runner can use a proposal from
`[next_ci]` in the merge base's project file. The proposal stays inactive until a branch
removes it and applies the exact proposed runner revision and CI settings.
Reject a partial match or any other held keys. Keep the existing drift comparison on both PRs.
Without a proposal, R-80 applies unchanged.

**First binary upgrade (R-284, Proposed).** Older runners can reject a new project table.
Stage the [binary pins](guide/README.md#upgrade-an-older-binary) in `[core.runner_upgrade]` in the protected policy.
Only a change to trusted settings reads the proposal from the merge base.
Require the active revision, a new revision, new fingerprint and new archive digest.
Allow the delayed Rust switch. Apply the same exact comparison as R-262.
The branch must remove the proposal. Keep the installer, setup commands and other trusted values unchanged.

**Required job (R-252, Proposed).** The required job compares the fast and full results.
It uses the build workers unless `[forge] required_runner` selects other labels.
Both checks must succeed. The job name and dependencies stay the same.

### D-7 Self-improvement loop, report-first

nexo added a Stop hook, a scorecard and evidence gates.
Commit `bc22ba3` removed them because they interrupted the agent's work.
Each new item starts as a report in CI or a scheduled job.

1. **Ledger.** The runner appends records to `.harness/ledger/*.jsonl`.
   The design covers verification failures, `blocked` calls and near misses.
   Rules assign failure classes from a fixed list. Each record links to the previous record of its kind by hash.
2. **Proposals.** A scheduled `harness improve` reads the ledger and writes at most N proposals.
   Each proposal names one change by rule ID and predicts a result to check later.
   The defaults are three proposals and a check date 14 days later (R-20).
3. **Promotion ladder.**
   - Fix a cause that occurs once.
   - Write a rule or check for a cause that occurs twice.
   - Make a mechanical rule a gate.
   - Use a ratchet for a measure that must move in one direction.
   - Propose retirement for a rule that never detects a violation.
   - Plant a violation to test a check that has never failed.
4. **Adoption door.** A new check must detect a planted violation and pass the closest valid input.
   The check starts in the report stage.
5. **Protect the judges.**
   - In a single repository, verify a GitHub pull request merge checkout against its event.
     Use its first parent for the change set, runner pin and base build (R-250).
     Each pass reads gate definitions and quality stages from one target commit.
     For other Git runs, use that commit to find the merge base.
     If the target differs at the end of the history check, stop and retry (R-305).
     Keep the checkout, target and comparison commits together across PR passes (R-306).
     Check the refs before publishing the gate. The branch record includes any base failure.
   - A project with an installed runner trusts its pinned binary.
     Each core step keeps its form at the default branch tip, even if the branch deletes or weakens that step (R-28).
   - A project with a harness crate builds the merge-base copy in CI and runs core checks from that build.
     Examples include nexo's `xtask` and this repository's `runner/`.
     Request plain Cargo output. When Cargo ends with an error count, show a compiler error and its location if both fit
     in the last 4 KiB of stderr (R-308). Otherwise keep the last nonempty line.
     Cargo has a separate setup deadline for the base build (R-225). The two verification passes keep their own clocks.
     On Linux and macOS, the CLI starts one verifier in a separate process group (R-251).
     A private socket tells the verifier when the CLI exits. On cancellation, stop active program,
     test discovery and merge-base groups before reaping their leaders. Keep the existing clocks.
     Check for cancellation again before publishing the gate.
     Untimed CI lists and the base report use the same stream limits as timed CI commands.
     Discard the worker after interruption. A service outside the group needs its own cleanup.
     The base build uses `release` by default. To select `harness-ci`, the base crate manifest
     must declare both `[workspace]` and `[profile.harness-ci]` with `inherits = "release"`.
     Manifests over 1 MiB use `release`. Cargo reads the full manifest for each build.
     This repository selects that profile for the base runner (R-202), full and scheduled jobs.
     The fast job installs the branch with the dev profile. Clippy and tests can reuse its dependencies (R-239).
     Each [branch install](../runner/ci-branch.py) has a private folder and the R-216 setup limit.
     Local installs and project commands keep their settings.
   - The branch binary builds first and starts the merge-base run. This process does not isolate branch code.
     The `QM-108.core` report treats engine changes as core changes. D-6 describes owner approval and its limits.
   - A pull request must not change the check that grades it.
   - Only one harness change can be in progress at a time.
6. **Scope.** Agents can improve settings, packs, skills, rules and documentation in the workspace.
   Engine changes belong in this template repository. `harness upstream` exports a proposal.
7. **Measures.** Track interventions per merged pull request and questions per session.
   Measure the fraction of planted defects that checks detect. Keep the defect set outside the agent's context.
   Apply minimum sample sizes when reporting results.

**Implementation limits.** The [improvement guide](../packs/docs/project/docs/improve.md) describes the commands and the evidence each records.

- Git ignores the local ledger. A fresh scheduled job does not restore history from earlier jobs.
  In a linked worktree, proposal files can go to the main checkout.
- A failed scheduled job links to its run in the job summary (R-277).
  Check the repository setting before opening an issue. Only a successful read of `false` disables the alert.
  Keep the original job failure. Never copy gate output into the issue or summary.
  For the core scheduled link check, keep errors and timeouts in the CI log as
  [source positions](guide/ci-tools.md#find-failed-links-in-a-scheduled-run) at the measured commit (R-282).
  Suppress raw tool output there. Keep the check result even if the positions are unavailable.
  Keep v1 when it fits. Otherwise use line differences with a checksum within the same limits.
  Resolve positions locally against the recorded Git commit with `harness link-locations` (R-283).
- Within each repository, the runner groups failures by class and rule ID. It uses the step ID if the rule ID is missing.
  It counts a clean commit once. Without one, it counts a named session once. Unidentified attempts cannot establish recurrence.
  A session can contain several tasks. A task can span several commits. Confirm the cause before adoption.
- The ledger distinguishes clean passes from warnings, reports and missing evidence.
  A full command with `--report-only` leaves no gate record or run history.
- After ten or more clean executions and no other recorded outcome in the period, `improve` can propose a planted test.
  The runner has no verified source for a missed planted fault. It leaves retirement pending.
- `improve` writes proposals. It cannot adopt a change. The opt-in `in-flight` check reports overlapping work (no default step since R-344).
- `harness stats` counts owner items and `blocked` records as interventions.
  It counts distinct PR numbers per repository in first-parent squash and merge subjects.
  It excludes agent notes. Only events with a named session contribute to session rates.
  The command withholds rates when the denominator is below ten. It cannot measure the defect catch rate.

The original design drew on the abstract of Harness² (Xu et al., arXiv:2610.14224, submitted 2026-10-09)
and the `google-research/harness2` README. The design review on 2026-12-05 used two ideas.

- **Task-level recursion** tests proposed edits on the same task and combines the results.
  Here each pull request has one proposal. The gates and the prediction provide the checks.
- **Harnessing-level recursion** retains adopted changes and lessons that later evidence supports.
  Here the ledger, promotion ladder and retirement process serve that purpose.

The template design also calls for protected checks, a sandbox and rollback through Git.
D-4 and D-6 describe where those controls apply.

### D-8 Every nexo rule is kept, with a stage per profile

The original inventory counted 223 decided rules and 186 quality rows.
The goal is to preserve each ID and account for each item.

- Move Rust-only rules to `packs/rust/standards/` with the same IDs.
- Omit nexo product rules and record the reason in `provenance.toml`.
- Give each rule a stage in each profile (`baseline` and `strict`). The stages are planned, report and gate.

Section 6 of the standards report lists 15 differences between nexo's documentation and repository.
The resolutions in `provenance.toml` have **Proposed** status.
The original configuration reports identified four defects to correct.

- The Claude and Codex deny lists differed.
- Only `gates.toml` set `CARGO_BUILD_WARNINGS`.
- `CODEOWNERS` differed from `protected.toml`.
- Tests read nexo's real files.

**Implementation limit.** A provenance entry cannot prove that the runner enforces a rule or offers both profiles.
See D-6 for the remaining permission differences.

### D-9 Standalone, borrowing from an earlier local harness

This template uses files and runs without a daemon.
An earlier local harness supplied the designs for the lock and plan (0037), managed sections (0016) and drift check (0024).
It also supplied failure classes (0036), the autonomy map (0048) and coverage proofs (0050).
That product can later use this template to manage its files.

## 3. Repo layout

```
runner/                 Rust crate, binary `harness` (extracted xtask)
template/               files installed into a project (core pack content)
  AGENTS.md             with a managed section
  docs/standards/       agent-conduct.md; the other standards are the standards pack (R-342)
  docs/owner-queue.md   the owner queue; the other docs scaffolding is the docs pack (R-343)
  .agents/{skills,agents}/
  harness/              initial settings
packs/{core,rust,python,typescript,go,standards,docs}/
migrations/
fixtures/               acceptance projects
docs/                   this design, the guide, research, provenance.toml
  archive/background/   source material for this repository only
```

## 4. Acceptance tests

These tests define the goals. The [acceptance results](guide/acceptance.md) identify the earlier builds that ran them.

1. **Round trip.** Run the harness on nexo with a nexo `project.toml`.
   Compare `harness verify fast` with `cargo xtask verify fast` on the same commit. The verdicts must match.
2. **Layouts.** Run `init` and then `verify`. Both must pass on each fixture.
   - A Python folder without Git.
   - A Rust and TypeScript monorepo.
   - A multi-repo folder with one Git repository and one folder without Git.
3. **Upgrade.** Install v1. Edit a file that belongs to the template. Upgrade to v2.
   The edit must survive. The runner must write `.harness-new` and update unedited files.
4. **Policy parity.** The generated Claude and Codex rules must agree on every example in `policy.toml`.
5. **Provenance.** Check `provenance.toml` against `git ls-files` and the ID counts.
   It must cover every tracked non-product nexo file, rule ID, quality row, step, command, hook, skill and agent.

**Test scope.** The default provenance test checks actions and unresolved rows.
The comparison with nexo requires a checkout in `NEXO_DIR` and a separate run of the ignored test.

## 5. Stages

| Stage | Output |
| --- | --- |
| S0 | This design, `provenance.toml` and saved research |
| S1 | Language-neutral standards, document templates, skills, agents and policy |
| S2 | Runner extraction, `project.toml`, generic parsers, package providers and snapshots without Git |
| S3 | `init`, `sync`, `upgrade` and the lock file |
| S4 | Full Rust pack, then Python, TypeScript and Go packs |
| S5 | Multi-repo layout |
| S6 | Ledger, `improve` and the owner queue |
| S7 | Passing acceptance tests and the written guide |
