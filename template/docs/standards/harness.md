# Harness standard

Status: **Decided**
Owner: the owner
Date: 2026-12-05

The harness guides agents in this repository. Only the owner changes a rule.
Claude Code and Codex use the same project instructions in `AGENTS.md`.
The project sets the runner version in `harness/project.toml` under `[project] runner_version`.
See each pack supplement for its checks and rules.

This file describes commands, hooks, gate settings, policy, protected files, ratchets and continuous integration (CI).
See [quality measures](quality-measures.md) for limits, [standards](README.md) for rule format and [agent conduct](agent-conduct.md#autonomy-tiers) for authority.

## 1. File tree

| Group | Paths |
| --- | --- |
| Agent map | `AGENTS.md` (limits in [QM-96](quality-measures.md#311-harness-and-agent-process)), `CLAUDE.md` (first line `@AGENTS.md`), a nested `AGENTS.md` per folder whose rules differ, `ARCHITECTURE.md` |
| Build and lint config | Owned by the language packs. Each pack supplement lists its files. Every build uses the locked dependency set. |
| Git and CI | `.githooks/pre-commit`, `.githooks/commit-msg`, `CODEOWNERS` (path from `harness/project.toml` `[forge] codeowners`), `.github/workflows/ci.yml`, `.github/workflows/scheduled.yml` |
| Harness data | `harness/project.toml`, `gates.toml`, `policy.toml`, `quality.toml`, `tools.toml`, `architecture.toml`, `allowlist.toml`, `milestones.toml`, `components.toml`, `harness.lock` |
| Harness code | The `harness` binary, installed outside the repository. Engine changes go to the template repository |
| Agent files | `.agents/skills/<name>/SKILL.md`, `.agents/agents/{fresh-reader,reviewer}.md`, `.claude/settings.json`, `.claude/rules/*.md`, `.codex/config.toml` and `.codex/rules/project.rules`. The Claude folders for skills and agents link to the shared folders. |
| Ignored by git | The paths in `harness/project.toml` `[paths]`: `.harness/tools/`, `.harness/state/`, `.harness/ledger/`, the scratch folder with `quality/<step>.json`, `.artifacts/{verify,bench,blocked}/<time>/`, `.worktrees/<branch-slug>/` |

A data file or ratchet that a measure needs (such as `harness/ratchets/*.toml` or `harness/perf.toml`) is added with the step that reads it. `verify` reads each finding's stage from `harness/quality.toml`. Review keeps it, the tool configs and [quality-measures.md](quality-measures.md) equal ([HAR-10](#har-10-every-step-has-one-qm-row)).

Run `harness sync` after a change to the source settings. It writes the managed block, agent settings, CODEOWNERS, CI workflows and Git hooks.
Keep generated files under the control of the generator ([DOC-07](docs.md#doc-07-generated-files-are-never-edited-by-hand)).
Use `harness sync --check` to find differences.
The `upgrade-harness` skill describes how to resolve a `.harness-new` copy during an upgrade.

Each Claude checklist in `.claude/rules/<area>.md` starts with a `paths:` list.
The patterns select the files that need the checklist.
Give each frequent rule one line. Start with the ID. Omit links. Keep the file within the project limit of 40 lines.

If the project uses `harness/components.toml`, it identifies the failure that each hook, step or skill addresses.
After a model change, compare one component at a time in a separate experiment.
Use [HAR-15](#har-15-keep-a-harness-change-only-on-evidence) before you propose removal.

### 1.1 Runner layout

The runner has one module per command, check and step output parser. Each check has planted-fault tests ([HAR-12](#har-12-each-check-proves-it-can-fail)). The per-unit flags (layer, `core`, `io`) are in `harness/architecture.toml`.

## 2. AGENTS.md and CLAUDE.md

### 2.1 AGENTS.md

`AGENTS.md` directs the reader to project information. The `agents-md` check verifies section order and [QM-96](quality-measures.md#311-harness-and-agent-process) limits.
The `links` check examines paths in backticks. See `[agents]` in `harness/project.toml`.

Its sections, in order: a title and one sentence, `## Safety` (hard rules), `## Commands`, `## Where things live` (no table), `## How to work` (at most 7 steps), an optional `## Rules easy to get wrong here`, and `## Done means`. The part between `<!-- harness:managed:start -->` and `<!-- harness:managed:end -->` is generated. The rest is the project's.

A folder may hold its own `AGENTS.md` when its local rules differ. The nearest file to an edited file wins. Only these files use the name `AGENTS.md`, in upper case. `check:links` fails any other case form.

### 2.2 CLAUDE.md

The first line is `@AGENTS.md`. `harness sync` adds it where it is missing. Claude-only lines may follow. A line that repeats a line of `AGENTS.md` fails `check:agents-md`.

## 3. Harness commands

Read the selected tier's summary and rows. A successful command can skip steps.

| Moment | Command | Read in the output |
| --- | --- | --- |
| Start a change | `harness workon <type>/<name>` | Last line: the worktree path. |
| Before a commit | `harness verify fast` | Pass: the last line only. Each FAIL row gives diagnostics and a log path. |
| One failing step | `harness verify <tier> --step <id>` | Use the original tier. For `lint@api`, select `lint`. |
| A risky change or a CI failure | `harness verify full` | Read the full tier separately. The run record lists deferred and skipped steps. |
| A test or spec looks wrong | `harness blocked "<reason>"` | Last line: the report path. |
| Setup looks off | `harness doctor` | Each `BLOCKER` line names one problem. |

### 3.1 Exit codes

| Code | Meaning |
| --- | --- |
| 0 | Success. Every row passed, reported, was deferred or was skipped. |
| 1 | A check or step failed, or a step was `UNKNOWN`. |
| 2 | Usage error. |
| 3 | Harness config error: a harness file is missing, unreadable or invalid. |
| 4 | Environment error: git, a pinned tool or the toolchain is missing or the wrong version. |

### 3.2 workon

```text
harness workon [<repo>] <type>/<name> [--from <ref>]
harness workon --list
harness workon --remove [<repo>] <type>/<name>
```

- The command creates a branch in a new worktree. It never commits, pushes, merges or deletes a branch.
- In a multi-repo workspace, `<repo>` selects the repository.
- Without Git, edit in place. `verify` manages snapshots.
- Branch names match `^(<types>)/[a-z0-9][a-z0-9._-]*$`. For `<types>`, see `[commits] branch_types` in `harness/project.toml`.
  The default is `feat|fix|chore|docs|refactor|test|perf|ci|build`.
- `--from` defaults to `origin/<default_branch>`. The reference must not start with `-`.
- `--remove` keeps the branch. Uncommitted changes or unpushed commits prevent worktree removal.

### 3.3 verify fast and verify full

```text
harness verify <fast|full|scheduled> [--staged] [--ci] [--step <id>]... [--all-units]
```

- `--staged` treats staged files as changed (pre-commit).
- `--ci` runs `defer_to_ci` steps. See section 12.1 for pull requests.
- `--step` selects the named steps. For `lint@api`, use `--step lint`.
  A successful retry can include SKIP or DEFER. Read the reasons and check the result for each intended unit.
- `--all-units` selects all packages and includes programs in unit folders even when no unit changed.
  The step selection still applies. For example, `--step test-api` does not select `test-web`.
  Workspace path filters, tool requirements and CI restrictions still apply.
- The older `--all-crates` selects all packages. It keeps the path filters for programs in unit folders.

The runner passes arguments directly. npm can run scripts through a shell.
The runner clears the environment, then adds allowed variables and the step's `env`.
For pinned steps, the main checkout's `.harness/tools/bin` comes first on `PATH`.
Other steps can use project tools first.

- Local runs in one checkout use `.artifacts/verify.lock`. A second run waits for the first.
  Keep the lock file in place during verification. Let earlier versions finish before you replace the runner.
  Use a separate checkout for each CI job. The `--ci` option takes no lock.
- A step that exceeds `timeout_s` fails with `timeout`. The `verify fast` deadline covers the tier ([QM-103](quality-measures.md#41-tier-budgets-qm-103)).
- Each step writes `<scratch>/quality/<step>.json` ([HAR-11](#har-11-read-results-from-parsed-output)).
  If a step changes the scratch setting, the next run uses the new folder.
  The runner saves logs in `.artifacts/verify/<time>/`. It keeps the 10 most recent verification folders.
  A failed gate also saves its final FAIL and UNKNOWN rows in `failures.json`.
- Read the summary and any notes. On failure, the runner prints FAIL and UNKNOWN rows, fixes and the log path in at most 40 lines ([HAR-13](#har-13-gate-output-fits-the-agents-context)).

**Summary**

`N passed, N failed, N unknown, N deferred, N skipped. Logs: <path>`

| Row | When | Fails the run |
| --- | --- | --- |
| PASS | Exit 0 and no parsed failure. | no |
| FAIL | Non-zero exit, a parsed failure, a timeout, or the step could not start. | yes |
| UNKNOWN | `examined = 0` or no count, though the step has inputs ([HAR-09](#har-09-a-step-that-examined-nothing-fails)). | yes |
| DEFER | `defer_to_ci = true` without `--ci`. | no |
| SKIP | `scope = "changed-units"` and no unit changed, `when_changed` matched nothing, or the check needs history and the workspace has no version control (reason `no VCS`). | no |
| REPORT | `report_only = true`. | no |
| GATE-DIFF | The branch removed or changed a default-branch step. | no |

### 3.4 Other commands

| Command | Does |
| --- | --- |
| `harness check-harness`, `harness check <id>` | Check the harness or run a single built-in check. Use `verify` with the tier and step ID for an external program. |
| `harness pinned` | Prints the `## Safety` section of `AGENTS.md`. Exit 3 when it is missing. |
| `harness tools install` | Installs every `harness/tools.toml` tool at its exact version into the main checkout's `.harness/tools/` and checks each SHA-256. `--skip-scheduled` leaves out a tool that only scheduled steps name. The pull request jobs pass it. |
| `harness ratchet update` | Moves ratchet numbers in the good direction only. |
| `harness commit-msg <file>` | Checks one commit message against [GIT-01](git-review.md#git-01-commit-headers-follow-conventional-commits) and [GIT-02](git-review.md#git-02-the-body-says-why-and-carries-the-required-trailers). |
| `harness blocked "<reason>"` | Writes `.artifacts/blocked/<time>.md`. The report identifies the latest completed gate when available. The turn ends as not verified ([AGT-05](agent-conduct.md#agt-05-when-a-test-or-spec-looks-wrong-stop-and-report-blocked)). In a headless run it also records each "ask" that became a deny. |
| `harness doctor` | Reports the toolchain probes, tool pins and Git hooks. Use `harness sync --check` for generated files. A clean report cannot establish permission parity. |
| `harness bench` | Runs the benchmarks and writes a JSON report under `.artifacts/bench/<time>/`. |
| `harness accept <milestone>` | Runs every acceptance test of `harness/milestones.toml` up to that milestone, through the pack's test runner. Exit 1 when an ID has no test or a test fails. |
| `harness init`, `harness sync`, `harness upgrade [--check]` | Install the template, write the generated files, and move to a new template version ([install runbook](../runbooks/install-harness.md)). |
| `harness improve`, `harness upstream` | Write harness change proposals from the ledger. Export an engine change to the template repository (the `improve-harness` skill). |

## 4. Hooks

The harness adds no agent hook, so none of its hooks blocks, slows or reports on a tool call. `harness sync` takes out the harness hooks an earlier version wrote and keeps the project's own. Pre-commit runs `verify fast --staged`, and the CI `required` job is the gate.

| Git hook | Runs | `Checked by` token |
| --- | --- | --- |
| `.githooks/pre-commit` | `harness verify fast --staged` | `hook:pre-commit` |
| `.githooks/commit-msg` | `harness commit-msg <file>` | `hook:commit-msg` |

## 5. harness/gates.toml

`version = 1`, a `[repo]` table, and one `[[fast]]`, `[[full]]` or `[[scheduled]]` table per step. Packs seed the steps. The default branch comes from `harness/project.toml`.

| Field | Type | Meaning |
| --- | --- | --- |
| `id` | string | Unique in its tier, kebab case. A QM row names it ([HAR-10](#har-10-every-step-has-one-qm-row)). |
| `program` | string | A bare program name. Pinned steps search `.harness/tools/bin` first. |
| `args` | list of strings | Passed as is. No globbing or variable expansion. |
| `check` | string | An in-process runner check instead of `program`. One of the two is required. |
| `parser` | string | How the runner reads the output: a pack parser, `exit-code`, `junit`, `sarif`, `lines` or `test-output`. |
| `tool` | string | A key in `harness/tools.toml`. A missing or wrong version exits 4. |
| `env` | table of strings | Fixed values added to the cleared environment. |
| `scope` | `"workspace"` or `"changed-units"` | Default `"workspace"`. |
| `packages` | `"all"` or `"lib"` | Default `"all"`. `"lib"` keeps only changed units with a library target, and needs `scope = "changed-units"`. |
| `when_changed` | list of globs | Skip unless a changed path matches. |
| `timeout_s` | integer | Required for `program` steps. At most 3600. Fast-tier values sum to at most the tier deadline. |
| `defer_to_ci` | bool | Required true for a tool with `ci_only = true`. |
| `report_only` | bool | True only when none of the step's QM rows has stage `gate`. |

Placeholders are whole arguments: `{packages}` (the changed units in the pack's syntax), `{core_packages}` (units with `core = true`), `{diff_file}` (a file holding `git diff <merge-base>`). Any other `{` text is a config error.

Each step writes `<scratch>/quality/<step>.json`: step ID, `examined`, a state and one entry per finding (QM ID, path, line, value, limit, fix line). A finding fails the step only when its QM row has stage `gate`.

## 6. Command rules and protected paths: harness/policy.toml

The policy file defines who can act. It lists commands, file patterns, protected groups and critical paths.
The runner generates Claude permissions and Codex prefix rules from it.
The parity test compares examples and records known differences. It cannot prove that the two tools behave identically.
A local rule cannot undo a deletion or a publication.

The rules cover common forms of these actions.

- Discard local work or remove the home folder or file system root.
- Rewrite shared history, remove a remote branch or push to the default branch.
- Bypass Git hooks, approve a pull request or use an administrator override.
- Publish a package, change a release or tag, or change forge settings.

Claude path rules restrict edits to the checks and common secret files. The rules exclude `.harness/` and `.git/`.
Check the policy for the exact command prefixes and file patterns. Rules differ by tool.

Pushing the agent's own branch, `--force-with-lease`, `gh pr merge` and `git branch -D` stay allowed. With `unmatched = "allow"` under `[defaults]`, the agent runs a command no rule matches without asking. With `"ask"`, Claude Code asks first. In a headless run an "ask" rule means deny, recorded with `harness blocked`.

The `[[protected]]` groups list the paths of section 8, each with a tier. The runner reads `policy.toml` from the merge base, so a branch cannot narrow the list it is checked against. The `[critical]` list (this file, `gates.toml`, `quality.toml`, the runner pin, CI workflows, `CODEOWNERS`, the git hooks) is never below T3. The runner compiles in a floor that no config lowers.

| Field | Meaning |
| --- | --- |
| `[[protected]] paths` | Globs from the checkout root, matched without case. `*` stays inside one path part. |
| `[[deny_content]]` `id`, `reason` | Required. The reason prints with each finding. |
| `[[deny_content]]` `paths` | Globs of the files the rule reads. |
| `[[deny_content]]` `adds_line` | A regex. A new line that matches it, against the merge base, is a finding. |

## 7. Quality gate

[quality-measures.md](quality-measures.md) owns the step list: each QM row names its step. Tiers, budgets and network access are in [quality-measures.md section 4.1](quality-measures.md#41-tier-budgets-qm-103). The scheduled tier opens an issue on failure and never blocks a pull request.

### 7.1 Version policy

- Each pack pins its toolchain to the latest stable release. The pack supplement names the file and the components.
- Every outside tool has an exact version in `harness/tools.toml`, with a SHA-256 for binary installs. QM rows never carry a version.
- A tool or toolchain upgrade is its own commit, after the cooldown of [SEC-06](security.md#sec-06-a-new-version-waits-out-the-cooldown).

### 7.2 Harness checks

The in-process checks are `agents-md` (section 2), `links` (relative links, anchors, backticked paths, path case), `commits` ([GIT-01](git-review.md#git-01-commit-headers-follow-conventional-commits)), `test-integrity` ([QM-40](quality-measures.md#35-tests-pass-integrity-and-hygiene)) and `protected-diff` (section 12.2). Packs add checks, such as the rust pack's `unsafe-scope`. Each module's doc comment says what it fails on. The planted-fault tests of the runner run in the runner's own CI.

## 8. Protected files

`harness/policy.toml` lists these paths and `CODEOWNERS` names the owner for each. `harness sync` writes `CODEOWNERS` from the same list. Agents may edit them. `protected-diff` reports each change, and the independent review checks it. A change to a T3 path waits for the owner ([autonomy tiers](agent-conduct.md#autonomy-tiers)).

| Paths | Why |
| --- | --- |
| `AGENTS.md`, `CLAUDE.md`, `.claude/rules/**`, `.claude/settings.json`, `.agents/agents/**`, `.codex/**` | Agent instructions, permissions and prompts |
| `harness/**`, `.githooks/**`, `.github/workflows/**`, `CODEOWNERS` | The gate and its entry points |
| The pack's lint, format, toolchain and test runner config | Lints, thresholds, toolchain, test runner |
| `supply-chain/**`, `THREATS.md`, the pack's audit config and secret canary test | Supply-chain and security escape hatches ([security.md section 8](security.md#8-escape-hatches-in-supply-chain-config)) |
| `docs/standards/**`, `docs/quality/history.jsonl` | The rules and the quality record |
| `.gitattributes`, `.worktreeinclude`, `contracts/**`, `REUSE.toml`, `LICENSE*`, `LICENSES/**`, `vendor/**` | Git behavior, contracts, licences, vendored code |

Test paths and `docs/decisions/**` are review-only groups at T2: `test-integrity` covers tests ([QM-40](quality-measures.md#35-tests-pass-integrity-and-hygiene)), and `protected-diff` fails an ADR moved to Accepted ([HAR-05](#har-05-only-the-owner-accepts)). Every file that holds an escape hatch from [security.md section 8](security.md#8-escape-hatches-in-supply-chain-config) is on this list. A new hatch file joins it in the same change. The policy lists only files that exist. `harness doctor` reports a named file that is missing.

### 8.1 Shell writes

No hook checks an edit or a shell write, such as `sed -i` on a protected file. Sandboxing is on by default where the agent supports it, but it does not cover every write. CI is the stop: the core checks run from the merge base (section 12.1), and a committed `.harness/`, `.worktrees/` or `.artifacts/` path fails.

## 9. Harness rules

### HAR-01 Run the gate before reporting done

- Rule: Report done only when the CI `required` job is green on the pull request and the independent review found no blocker. When the gate cannot pass for a reason outside the change, run `harness blocked "<reason>"`.
- Checked by: `hook:pre-commit`, `review`.

### HAR-02 Work in a worktree

- Rule: In a Git repository, start with `harness workon`. Edit only inside the printed worktree. Without Git, use the [project folder](../layouts.md#worktrees).

### HAR-03 Never weaken a gate

- Rule: Never remove a step, raise a threshold, add a ratchet entry or add a suppression without a reason. Raising a threshold needs an ADR the owner accepts.
- Checked by: `protected-diff` (report), `review`.

### HAR-05 Only the owner accepts

- Rule: An agent writes ADRs with status Proposed. Only the owner sets Accepted.
- Checked by: `protected-diff`.

### HAR-06 One copy of shared agent files

- Rule: Skills and agent prompts live in `.agents/`. Claude Code reaches them through the `.claude/skills` and `.claude/agents` symlinks.
- Checked by: `test`.

### HAR-07 A new measure starts at report

- Rule: A QM row moves through `planned`, `report`, `baseline` (on real code), `ratchet`, then `gate`, each move to `gate` at its Gate trigger ([quality-measures.md section 1.1](quality-measures.md#11-columns)). A tuned threshold moves only by an owner-accepted ADR.

  A rule by definition (a cycle, layer edge, format diff or missing file) may skip to `gate` at its trigger once HAR-08 allows. A measure with no defect-linked threshold stays at `report` or `ratchet`.

### HAR-08 Only a verified tool or a tested own check can gate

- Rule: A QM row has stage `gate` only when every line below that applies holds. A pack adds lines for its own tools (the rust pack adds E4 and E5).

| ID | Rule |
| --- | --- |
| E1 | For a third-party tool, the research row must say Verified yes. The promotion pull request must show a run that catches a planted fault in this workspace. |
| E2 | An own check gates when its rule is exact and its planted-fault tests pass ([HAR-12](#har-12-each-check-proves-it-can-fail)). A tuned threshold follows HAR-07. |
| E3 | The gates in [quality-measures.md section 1.8](quality-measures.md#18-approved-gates) keep their stage until the owner changes it. |
| E6 | QM rows never carry a tool version. `harness/tools.toml` owns it, pinned outside the [QM-63](quality-measures.md#37-supply-chain-and-security) cooldown. |

### HAR-09 A step that examined nothing fails

- Rule: Each step reports `examined`. A step with inputs that reports zero or no count prints `UNKNOWN` and fails the run, even when `report_only` is true.
- Checked by: `test`.

### HAR-10 Every step has one QM row

- Rule: Every step in `harness/gates.toml` has a QM row, and every QM row names its step (QM-100 and QM-103 excepted). `harness/quality.toml`, the tool configs and [quality-measures.md](quality-measures.md) agree on tier, stage and threshold.

### HAR-11 Read results from parsed output

- Rule: A program step reads its tool's JSON or SARIF where offered, else its text, and writes `<scratch>/quality/<step>.json`. Pass or fail never comes from the exit code alone.
- Checked by: `test`.

### HAR-12 Each check proves it can fail

- Rule: Each check has planted faults in two forms: one that matches its pattern exactly and one written another way. Every planted fault is caught.
- Checked by: `test`, `review`.

### HAR-13 Gate output fits the agent's context

- Rule: `verify` prints the parsed diagnostics, the fix line and the log path, and cuts the rest to 40 lines. A test proves the fix line survives the cut.
- Checked by: `test`.

### HAR-14 Every escape hatch has a reason and is counted

- Rule: Each lint suppression, test skip, mutants skip, tool ignore entry and config exception has a reason, and an expiry where the tool allows one. Review counts them against the merge base. A move in the bad direction needs the owner's approval.

### HAR-15 Keep a harness change only on evidence

- Rule: Compare each instruction, skill or hook change with the previous version. Use the plan benchmark or measure the target directly.
  - `helped` means the target improved.
  - `hurt` means a lower pass rate, or more time or tokens for the same pass rate. Revert the change.
  - `no effect` means no difference. Keep the change only if it reduces size.
  - `confounded` means one agent run per version or several changes in one comparison.
  - `not measured` means no comparison.
  - Keep a confounded or unmeasured change until a later comparison decides it. You can keep the original version.
  - For a check that protects against a defect, apply HAR-03. For safety instructions, apply the Safety section of AGENTS.md.
- Lessons: a plan records at most one lesson per batch as cue (the kind of situation), lesson (the change, naming the file) and evidence (the verdict rows). A lesson resting only on `confounded` rows is marked as a hypothesis.
- Checked by: `review`.

### HAR-16 Loaded instruction text has a budget

- Rule: A line added to `AGENTS.md` or `CLAUDE.md` (loaded every turn) or to a `.claude/rules` checklist (loaded on touch) replaces a line, or carries a HAR-15 verdict. Knowledge needed in one situation goes in a skill, a script or a check. State a verified repository fact (such as "the pack's build alias adds the lock flag") instead of steps to rediscover it.
- Checked by: `review`. `agents-md` counts the lines of `AGENTS.md` and `CLAUDE.md` (QM-96).

## 10. Debt ratchet

### 10.1 How the ratchet works

A ratchet holds known violations, each with a number that moves only in its good direction. [quality-measures.md section 5](quality-measures.md#5-ratchet-files) lists each file with its row and step.

- A worse number fails, and so does a new file over a limit.
- A better number fails with `run harness ratchet update`. The new number lands in the fix's commit.
- A move in the bad direction is a protected edit that needs the owner's approval. A new repository starts empty.
- Code lines exclude blank lines, comments and test modules, as the pack defines them.

## 11. Skills and agents

### 11.1 Skills

Each skill is `.agents/skills/<name>/SKILL.md`: frontmatter with `name` and `description`, a numbered procedure and a `## Reporting` section, within [QM-97](quality-measures.md#311-harness-and-agent-process). A skill with side effects sets `disable-model-invocation: true`. Skills: `ship-a-change`, `debug-a-failure`, `write-test`, `review-change`, `write-docs`, `address-pr-comments` (side effect: it posts comments), `improve-harness` and `upgrade-harness`.

### 11.2 The fresh reader and the reviewer

Use a fresh context for each agent. Limit access to Read, Grep and Glob.
The fresh reader answers one question and quotes unclear sentences.
The reviewer gives five lines per finding. Give the rule ID, location, quote, severity and reason.
See [GIT-09](git-review.md#git-09-the-reviewer-works-in-a-fresh-context) through [GIT-11](git-review.md#git-11-review-covers-judgment-not-what-checks-cover).
Under Codex, start a separate read-only run with the same prompt file.

## 12. CI layout

| Job | Runs |
| --- | --- |
| `fast` | `harness verify fast --ci` |
| `full` | `harness verify full --ci`. The only job that runs `defer_to_ci` steps |
| `required` | `if: always()`. Fails unless `fast` and `full` succeeded. The ruleset requires only this job (`harness/project.toml` `[forge] required_job`). |
| scheduled | `harness verify scheduled --ci` nightly and weekly. Opens an issue on failure |

- The workflow installs the pinned toolchain, runner and tools. It restores caches and calls `harness`. The YAML contains no gate logic.
- Jobs use the `[forge] ci_runner` labels in `harness/project.toml`.
- The workflow pins each action by commit SHA. Checkout uses full history to include the merge base.
- Only the owner changes the default branch ruleset. It requires the `required` job, linear history (`ruleset:linear-history`) and, when the owner enables them, signed commits.

### 12.1 Merge-base checks

For pull requests, CI runs the default branch versions of `commits`, `test-integrity`, `test-lists` and `protected-diff`.

- For an **installed runner**, the pinned binary uses each configured core step from the default branch tip.
  This includes steps the branch removes, renames or weakens (R-28, **Proposed**).
- With a **local runner crate**, CI builds the runner at the merge base.
  That build runs the configured `commits`, `test-integrity` and `protected-diff` steps first.
  The branch reports those steps and runs the rest, including `test-lists` with default branch settings.

A failure in either run fails CI. The stricter quality stage applies.
The protected path check uses the policy at the merge base.

`protected-diff` lists core changes as `QM-108.core`.
Core paths include the `[critical]` list in `harness/policy.toml` and pack build inputs such as lockfiles and build settings.
The runner's compiled minimum includes the policy, gate, quality, tool and project files, CI workflows, CODEOWNERS and Git hooks.

This protection excludes ordinary checks, tool settings and branches that omit the core run.
Independent agent review covers these cases before each merge.

### 12.2 Owner approval at the head commit

The owner decides on protected and core paths (D-6, [AGT-07](agent-conduct.md#agt-07-ask-before-acts-the-owner-decides)).
The owner can review the head commit on the forge.
On GitHub, the owner can also put `/approve` on the first line of a pull request comment.
An optional prefix must match at least seven hexadecimal digits of the head commit ID.

The default branch workflow sets `harness/owner-approval` for that head.
After active runs finish, it repeats failed CI jobs.
The checks require the latest applicable bot status from the repository's `owner-approval` workflow on `issue_comment`.
They verify the workflow run and require a code owner for the path.
A personal token status cannot supply this evidence (R-87, **Proposed**).
An owner request for changes cancels both routes.

Each push needs new approval. Separate forge review requirements still apply.

| Finding | Result |
| --- | --- |
| A protected path (`approval = "owner"` group) | CI: `QM-108.unapproved`, a gate in the core pack. A local run: report row `QM-108.core-local` with the next step. |
| A core path (section 12.1) | CI: `QM-108.core`, a gate in the core pack. A local run: report row `QM-108.core-local`. |
| A `test-integrity` finding | Report row `QM-40` (or `QM-40.unapproved` with a `Test-change:` trailer). |
| A path under `.worktrees/`, `.harness/` or `.artifacts/` | Fails. |
| An ADR moved to Accepted ([HAR-05](#har-05-only-the-owner-accepts)) | Fails unless a code owner approved the head commit. |
| A malformed commit header ([GIT-01](git-review.md#git-01-commit-headers-follow-conventional-commits)), a merge commit, or a `docs` or `chore` commit that touches `[commits] code_globs` ([GIT-04](git-review.md#git-04-one-logical-change-per-commit-and-the-type-matches-the-diff)) | Fails (`QM-91`). |

The owner can set `QM-108.unapproved` and `QM-108.core` to `report` in `harness/quality.toml`.
This T3 change leaves those findings to the independent reviewer. A report alone cannot stop a policy change.
To merge, the agent still needs a successful `required` result.

### 12.3 CI caches

Caches can reduce build time. They must never omit checks.
Only default branch pushes save caches. Caches exclude project units and the merge-base build.
The installer verifies restored binary digests. The workflow header lists the settings.
Persistent hosts can retain toolchain or runner changes from earlier jobs.

## Rules in language packs

| ID | Pack |
| --- | --- |
| HAR-04 | rust (`packs/rust/standards/harness.md`) |
