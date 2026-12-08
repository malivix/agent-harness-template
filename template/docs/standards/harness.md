# Harness standard

Status: **Decided**
Owner: the owner
Date: 2026-12-05

The harness is the files, hooks and checks that guide an agent in this repository. Only the owner changes a rule. One set of files serves Claude Code and Codex, and `AGENTS.md` is the one instruction source. A hard rule is a check or a hook; prose holds only rules that need judgment. The gate runner is the `harness` binary; its version is pinned in `harness/project.toml` `[project] runner_version`. Language packs add steps, hooks and rules; each pack's standards supplement says what it adds to this file.

This file owns the mechanics: commands, hooks, `gates.toml`, `policy.toml`, protected files, ratchets and CI. [quality-measures.md](quality-measures.md) owns every measure and threshold; [README.md](README.md) owns the rule format; [agent-conduct.md](agent-conduct.md#autonomy-tiers) owns the autonomy tiers.

## 1. File tree

| Group | Paths |
| --- | --- |
| Agent map | `AGENTS.md` (limits in [QM-96](quality-measures.md#311-harness-and-agent-process)), `CLAUDE.md` (first line `@AGENTS.md`), a nested `AGENTS.md` per folder whose rules differ, `ARCHITECTURE.md` |
| Build and lint config | Owned by the language packs; each pack supplement lists its files. Every build uses the locked dependency set. |
| Git and CI | `.githooks/pre-commit`, `.githooks/commit-msg`, `CODEOWNERS` (path from `harness/project.toml` `[forge] codeowners`), `.github/workflows/ci.yml`, `.github/workflows/scheduled.yml` |
| Harness data | `harness/project.toml`, `gates.toml`, `policy.toml`, `quality.toml`, `tools.toml`, `architecture.toml`, `allowlist.toml`, `milestones.toml`, `components.toml`, `harness.lock` |
| Harness code | The `harness` binary, installed outside the repository; engine changes go to the template repository |
| Agent files | `.agents/skills/<name>/SKILL.md`, `.agents/agents/{fresh-reader,reviewer}.md`; `.claude/skills` and `.claude/agents` are symlinks to them; `.claude/settings.json`, `.claude/rules/*.md`; `.codex/config.toml`, `.codex/hooks.json`, `.codex/rules/project.rules` |
| Ignored by git | The paths in `harness/project.toml` `[paths]`: `.harness/tools/`, `.harness/state/`, `.harness/ledger/`, the scratch folder with `quality/<step>.json`, `.artifacts/{verify,bench,blocked}/<time>/`, `.worktrees/<branch-slug>/` |

A data file or ratchet that a measure needs (such as `harness/ratchets/*.toml` or `harness/perf.toml`) is added with the step that reads it. `verify` reads each finding's stage from `harness/quality.toml`; review keeps it, the tool configs and [quality-measures.md](quality-measures.md) equal ([HAR-10](#har-10-every-step-has-one-qm-row)).

`harness sync` writes the generated files from `harness/project.toml` and `harness/policy.toml`: the managed section of `AGENTS.md`, `CLAUDE.md`, `.claude/settings.json`, the `.codex/` files, `CODEOWNERS`, the CI workflows and the git hooks. Nobody edits them by hand ([DOC-07](docs.md#doc-07-generated-files-are-never-edited-by-hand)); `verify` fails when one differs from what `sync` would write. `harness upgrade` moves the template files to a new template version and writes a `.harness-new` copy next to each file edited here; the `upgrade-harness` skill settles them.

Each `.claude/rules/<area>.md` opens with a `paths:` glob list, so Claude Code loads it only when it reads or edits a matching file. It states each rule the agent most often needs there in one line, led by its rule ID, with no links; review keeps it at 40 lines or fewer (`harness/project.toml` `[agents] max_rules_lines`).

`harness/components.toml` names, per hook, step and skill, the failure it prevents. On a model upgrade, switch pieces off one at a time, rerun a few fixed tasks, and propose removing a piece whose removal changes nothing ([HAR-15](#har-15-keep-a-harness-change-only-on-evidence)).

### 1.1 Runner layout

The runner has one module per command, check and step output parser; the `hook` module serves section 4. Each check has planted-fault tests ([HAR-12](#har-12-each-check-proves-it-can-fail)). The per-unit flags (layer, `core`, `io`) are in `harness/architecture.toml`.

## 2. AGENTS.md and CLAUDE.md

### 2.1 AGENTS.md

`AGENTS.md` is a map, not a manual. `check:agents-md` enforces its sections, order and [QM-96](quality-measures.md#311-harness-and-agent-process) limits; `check:links` checks that each backticked path exists. The values come from `harness/project.toml` `[agents]`.

Its sections, in order: a title and one sentence, `## Safety` (hard rules; the `pinned` hook reprints it after compaction), `## Commands`, `## Where things live` (no table), `## How to work` (at most 7 steps), an optional `## Rules easy to get wrong here`, and `## Done means`. The part between `<!-- harness:managed:start -->` and `<!-- harness:managed:end -->` is generated; the rest is the project's.

A folder may hold its own `AGENTS.md` when its local rules differ. The nearest file to an edited file wins. Only these files use the name `AGENTS.md`, in upper case; `check:links` fails any other case form.

### 2.2 CLAUDE.md

The first line is `@AGENTS.md`. Claude-only lines may follow. A line that repeats a line of `AGENTS.md` fails `check:agents-md`.

## 3. Harness commands

Every command prints a one-line summary last.

| Moment | Command | Read in the output |
| --- | --- | --- |
| Start a change | `harness workon <type>/<name>` | Last line: the worktree path. |
| Before a commit | `harness verify fast` | Pass: the last line only. Each FAIL row gives diagnostics and a log path. |
| One failing step | `harness verify fast --step <id>` | The same, for that step. |
| A risky change or a CI failure | `harness verify full` | Last line; `gate.json` in the run folder lists deferred and skipped steps. |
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
harness workon --remove <type>/<name>
```

- Creates a branch in a new worktree. Never commits, pushes, merges or deletes a branch. In a multi-repo workspace, `<repo>` names the repository; with no version control the runner takes a snapshot instead.
- The branch matches `^(<types>)/[a-z0-9][a-z0-9._-]*$`, where `<types>` are the `harness/project.toml` `[commits] branch_types` (by default `feat|fix|chore|docs|refactor|test|perf|ci|build`).
- `--from` defaults to `origin/<default_branch>`; it must not start with `-`.
- `--remove` refuses when the worktree has uncommitted changes or unpushed commits. It keeps the branch.

### 3.3 verify fast and verify full

```text
harness verify <fast|full|scheduled> [--staged] [--ci] [--step <id>]... [--all-units]
```

- **Flags:** `--staged` takes the staged files as changed (pre-commit). `--ci` runs `defer_to_ci` steps and, on a pull request, the merge-base core checks first (section 12.1). `--step` runs only the named steps. `--all-units` treats every unit as changed.
- **Run:** each step is a program with arguments, never a shell. The environment is cleared, then refilled from an allowlist and the step's `env`. The main checkout's `.harness/tools/bin` goes first on `PATH`.
- **Lock:** a local run holds a lock in the scratch folder; a second local run waits. A `--ci` run takes no lock.
- **Time:** a step past its `timeout_s` fails with `timeout`. `verify fast` has a deadline for the whole tier ([QM-103](quality-measures.md#41-tier-budgets-qm-103)).
- **Records:** each step writes `<scratch>/quality/<step>.json` ([HAR-11](#har-11-read-results-from-parsed-output)). Logs go to `.artifacts/verify/<time>/`; the last `[paths] keep_runs` run folders stay.
- **Output:** a clean run prints only the last line. A failing run prints its FAIL and UNKNOWN rows with fix lines and log path, at most 40 lines in all ([HAR-13](#har-13-gate-output-fits-the-agents-context)).
- **Last line:** `N passed, N failed, N unknown, N deferred, N skipped. Logs: <path>`.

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
| `harness check-harness`, `harness check <id>` | `check-harness` runs the harness checks (`agents-md`, `links`); `check <id>` runs any one in-process check of section 7.2. Each problem prints `path:line: check-id: what is wrong; how to fix it`. |
| `harness hook <name>` | Runs one agent hook on the JSON payload on stdin. Always exits 0. |
| `harness pinned` | Prints the `## Safety` section of `AGENTS.md`. Exit 3 when it is missing. |
| `harness tools install` | Installs every `harness/tools.toml` tool at its exact version into the main checkout's `.harness/tools/` and checks each SHA-256. |
| `harness ratchet update` | Moves ratchet numbers in the good direction only. |
| `harness commit-msg <file>` | Checks one commit message against [GIT-01](git-review.md#git-01-commit-headers-follow-conventional-commits) and [GIT-02](git-review.md#git-02-the-body-says-why-and-carries-the-required-trailers). |
| `harness blocked "<reason>"` | Writes `.artifacts/blocked/<time>.md`. The turn ends as not verified ([AGT-05](agent-conduct.md#agt-05-when-a-test-or-spec-looks-wrong-stop-and-report-blocked)). In a headless run it also records each "ask" that became a deny. |
| `harness doctor` | Prints the toolchain, missing or wrong tools, the git hook state, the runner version against the pin, generated-file drift and Claude and Codex policy parity. `--quiet` prints nothing when healthy. Exit 4 on a blocker. |
| `harness bench` | Runs the benchmarks and writes a JSON report under `.artifacts/bench/<time>/`. |
| `harness accept <milestone>` | Runs every acceptance test of `harness/milestones.toml` up to that milestone, through the pack's test runner. Exit 1 when an ID has no test or a test fails. |
| `harness init`, `harness sync`, `harness upgrade [--check]` | Install the template, write the generated files, and move to a new template version ([install runbook](../runbooks/install-harness.md)). |
| `harness improve`, `harness upstream` | Write harness change proposals from the ledger; export an engine change to the template repository (the `improve-harness` skill). |

## 4. Agent hooks

No hook decides a tool call; the agent's permission mode and the command rules of section 6 do. Every hook reports only. Pre-commit runs `verify fast --staged`, and the CI `required` job is the gate.

### 4.1 How hooks run

Each hook runs the `harness` binary in the main checkout, found from the git common folder, so an edit that breaks a worktree's build cannot stop the hook that reports it. A hook still acts on the checkout of the payload's files or absolute `cwd`, and a payload with no absolute `cwd` places no relative path. The form assumes the git common folder is the `.git` folder of the main checkout, not a separate git folder or a bare repository. Hook state sits under `.harness/state/` in the main checkout. Claude Code and Codex use the same form:

```sh
cd "$(git rev-parse --path-format=absolute --git-common-dir)/.." && harness hook format
```

Every hook result, a usage error included, exits 0. A problem prints one line; `pinned` prints the Safety section, and `doctor --quiet` prints nothing on a healthy checkout. Pre-commit and CI still run the gate when a hook fails.

### 4.2 Hook events

| Event | Matcher | Hook | Effect |
| --- | --- | --- | --- |
| PostToolUse | Claude: `Edit\|Write\|MultiEdit\|NotebookEdit`. Codex: `^(apply_patch\|Edit\|Write)$` | `format` | Runs the pack's formatter on each edited file whose glob a pack rule matches, and writes back a change. |
| PostToolUse | Claude: `Edit\|Write\|MultiEdit`. Codex: as for `format` | `lint` | Runs the pack's linter on the units of the edited files, in the checkout that holds them, under the `harness/project.toml` `[hooks] lint_limit_s` limit. Hands the `path:line:col` diagnostics, at most `[hooks] lint_max_chars` characters in all, to the model as additional context; prints nothing when there are none. |
| PostToolUse, PostToolUseFailure | Claude: `Bash`, with an `if` rule per pack test command. Codex: the same where its hooks can filter | `test-runs` | Appends the failing test names of the run's output and of the pack's test report as one JSON line keyed by the checkout's path to `.harness/state/test-runs.jsonl` of the main checkout, trimmed to its newer half past `[hooks] test_record_max_bytes`. `fails-first` reads the lines of its own checkout. |
| SessionStart `startup` | none | `doctor` | Runs `harness doctor --quiet`. |
| PostCompact | none | `pinned` | Reprints the Safety section, for both agents where the agent offers the event. |

| Git hook | Runs | `Checked by` token |
| --- | --- | --- |
| `.githooks/pre-commit` | `harness verify fast --staged` | `hook:pre-commit` |
| `.githooks/commit-msg` | `harness commit-msg <file>` | `hook:commit-msg` |

## 5. harness/gates.toml

`version = 1`, a `[repo]` table, and one `[[fast]]`, `[[full]]` or `[[scheduled]]` table per step. Packs seed the steps; the default branch comes from `harness/project.toml`.

| Field | Type | Meaning |
| --- | --- | --- |
| `id` | string | Unique in its tier, kebab case. A QM row names it ([HAR-10](#har-10-every-step-has-one-qm-row)). |
| `program` | string | A bare program name, resolved on `.harness/tools/bin` first. |
| `args` | list of strings | Passed as is. No globbing or variable expansion. |
| `check` | string | An in-process runner check instead of `program`. One of the two is required. |
| `parser` | string | How the runner reads the output: a pack parser, `exit-code`, `junit`, `sarif` or `lines`. |
| `tool` | string | A key in `harness/tools.toml`. A missing or wrong version exits 4. |
| `env` | table of strings | Fixed values added to the cleared environment. |
| `scope` | `"workspace"` or `"changed-units"` | Default `"workspace"`. |
| `packages` | `"all"` or `"lib"` | Default `"all"`. `"lib"` keeps only changed units with a library target, and needs `scope = "changed-units"`. |
| `when_changed` | list of globs | Skip unless a changed path matches. |
| `timeout_s` | integer | Required for `program` steps; at most 3600. Fast-tier values sum to at most the tier deadline. |
| `defer_to_ci` | bool | Required true for a tool with `ci_only = true`. |
| `report_only` | bool | True only when none of the step's QM rows has stage `gate`. |

Placeholders are whole arguments: `{packages}` (the changed units in the pack's syntax), `{core_packages}` (units with `core = true`), `{diff_file}` (a file holding `git diff <merge-base>`). Any other `{` text is a config error.

Each step writes `<scratch>/quality/<step>.json`: step ID, `examined`, a state and one entry per finding (QM ID, path, line, value, limit, fix line). A finding fails the step only when its QM row has stage `gate`.

## 6. Command rules and protected paths: harness/policy.toml

`harness/policy.toml` holds the autonomy tiers, the command rules, the path rules, the protected paths and the critical list. `harness sync` compiles it into `permissions` in `.claude/settings.json` and `prefix_rule` entries in `.codex/rules/project.rules`, so the two agents match; a test checks each `match` and `not_match` example against both. A rewritten command can pass; the default-branch ruleset, CI and review are the stop.

The rules refuse: commands that discard work (`git reset --hard`, `git clean -f`, `git checkout .`, `git restore .`); force, mirror, prune and delete pushes, and pushes to the default branch; `rm -r` on `/`, `~` or `$HOME`; `--no-verify`, `git commit -n` and changes to `core.hooksPath`; `gh pr review --approve` and `gh pr merge --admin`; publishing, `git tag`, tag pushes and `gh release` writes; forge settings. The path rules deny edits to `.harness/**`, `.git/**`, `.env*`, `*.pem`, `*.key` and SSH keys. The `.harness/**` and `.git/**` rules (`enforced_by = "hook:edit-tools"`) are no `Edit(...)` denies in `.claude/settings.json`: Claude Code's sandbox would turn them into write denies for sandboxed Bash too, so the runner could not write its state and `git add` or `git commit` could not write `.git/index.lock`. The policy hook denies the edit tools of both agents there instead; a shell write passes.

Pushing the agent's own branch, `--force-with-lease`, `gh pr merge` and `git branch -D` stay allowed. A command no rule matches is "ask"; in a headless run "ask" means deny, recorded with `harness blocked`.

The `[[protected]]` groups list the paths of section 8, each with a tier. The runner reads `policy.toml` from the merge base, so a branch cannot narrow the list it is checked against. The `[critical]` list (this file, `gates.toml`, `quality.toml`, the runner pin, CI workflows, `CODEOWNERS`, the git hooks) is never below T3; the runner compiles in a floor that no config lowers.

| Field | Meaning |
| --- | --- |
| `[[protected]] paths` | Globs from the checkout root, matched without case. `*` stays inside one path part. |
| `[[deny_content]]` `id`, `reason` | Required. The reason prints with each finding. |
| `[[deny_content]]` `paths` | Globs of the files the rule reads. |
| `[[deny_content]]` `adds_line` | A regex. A new line that matches it, against the merge base, is a finding. |

## 7. Quality gate

[quality-measures.md](quality-measures.md) owns the step list: each QM row names its step. Tiers, budgets and network access are in [quality-measures.md section 4.1](quality-measures.md#41-tier-budgets-qm-103). The scheduled tier opens an issue on failure and never blocks a pull request.

### 7.1 Version policy

- Each pack pins its toolchain to the latest stable release; the pack supplement names the file and the components.
- Every outside tool has an exact version in `harness/tools.toml`, with a SHA-256 for binary installs. QM rows never carry a version.
- A tool or toolchain upgrade is its own commit, after the cooldown of [SEC-06](security.md#sec-06-a-new-version-waits-out-the-cooldown).

### 7.2 Harness checks

The in-process checks are `agents-md` (section 2), `links` (relative links, anchors, backticked paths, path case), `commits` ([GIT-01](git-review.md#git-01-commit-headers-follow-conventional-commits)), `fails-first` ([CODE-28](code.md#code-28-a-new-test-fails-first)), `test-integrity` ([QM-40](quality-measures.md#35-tests-pass-integrity-and-hygiene)) and `protected-diff` (section 12.2). Packs add checks, such as the rust pack's `unsafe-scope`. Each module's doc comment says what it fails on. The planted-fault tests of the runner run in the runner's own CI.

## 8. Protected files

`harness/policy.toml` lists these paths and `CODEOWNERS` names the owner for each; `harness sync` writes `CODEOWNERS` from the same list. Agents may edit them; `protected-diff` reports each change, and the independent review checks it. A change to a T3 path waits for the owner ([autonomy tiers](agent-conduct.md#autonomy-tiers)).

| Paths | Why |
| --- | --- |
| `AGENTS.md`, `CLAUDE.md`, `.claude/rules/**`, `.claude/settings.json`, `.agents/agents/**`, `.codex/**` | Agent instructions, permissions and prompts |
| `harness/**`, `.githooks/**`, `.github/workflows/**`, `CODEOWNERS` | The gate and its entry points |
| The pack's lint, format, toolchain and test runner config | Lints, thresholds, toolchain, test runner |
| `supply-chain/**`, `THREATS.md`, the pack's audit config and secret canary test | Supply-chain and security escape hatches ([security.md section 8](security.md#8-escape-hatches-in-supply-chain-config)) |
| `docs/standards/**`, `docs/quality/history.jsonl` | The rules and the quality record |
| `.gitattributes`, `.worktreeinclude`, `contracts/**`, `REUSE.toml`, `LICENSE*`, `LICENSES/**`, `vendor/**` | Git behavior, contracts, licences, vendored code |

Test paths and `docs/decisions/**` are review-only groups at T2: `test-integrity` covers tests ([QM-40](quality-measures.md#35-tests-pass-integrity-and-hygiene)), and `protected-diff` fails an ADR moved to Accepted ([HAR-05](#har-05-only-the-owner-accepts)). Every file that holds an escape hatch from [security.md section 8](security.md#8-escape-hatches-in-supply-chain-config) is on this list; a new hatch file joins it in the same change. The policy lists only files that exist; `harness doctor` reports a named file that is missing.

### 8.1 Shell writes

No hook checks a shell write, such as `sed -i` on a protected file. Sandboxing is on by default where the agent supports it, but it does not cover every write. CI is the stop: the core checks run from the merge base (section 12.1), and a committed `.harness/`, `.worktrees/` or `.artifacts/` path fails.

## 9. Harness rules

### HAR-01 Run the gate before reporting done

- Rule: Report done only when the CI `required` job is green on the pull request and the independent review found no blocker. When the gate cannot pass for a reason outside the change, run `harness blocked "<reason>"`.
- Checked by: `hook:pre-commit`, `review`.

### HAR-02 Work in a worktree

- Rule: A change starts with `harness workon` and edits only inside the printed worktree.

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

- Rule: A QM row moves through `planned`, `report`, `baseline` (on real code), `ratchet`, then `gate`, each move to `gate` at its Gate trigger ([quality-measures.md section 1.1](quality-measures.md#11-columns)). A tuned threshold moves only by an owner-accepted ADR. A rule by definition (a cycle, layer edge, format diff or missing file) may skip to `gate` at its trigger once HAR-08 allows. A measure with no defect-linked threshold stays at `report` or `ratchet`.

### HAR-08 Only a verified tool or a tested own check can gate

- Rule: A QM row has stage `gate` only when every line below that applies holds. A pack adds lines for its own tools (the rust pack adds E4 and E5).

| ID | Rule |
| --- | --- |
| E1 | A third-party tool gates only when its research row says Verified yes and the promoting pull request shows one run on this workspace catching a planted fault. |
| E2 | An own check gates when its rule is exact and its planted-fault tests pass ([HAR-12](#har-12-each-check-proves-it-can-fail)). A tuned threshold follows HAR-07. |
| E3 | The gates in [quality-measures.md section 1.8](quality-measures.md#18-approved-gates) keep their stage until the owner changes it. |
| E6 | QM rows never carry a tool version; `harness/tools.toml` owns it, pinned outside the [QM-63](quality-measures.md#37-supply-chain-and-security) cooldown. |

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

- Rule: Each lint suppression, test skip, mutants skip, tool ignore entry and config exception has a reason, and an expiry where the tool allows one. Review counts them against the merge base; a move in the bad direction needs the owner's approval.

### HAR-15 Keep a harness change only on evidence

- Rule: Measure a change to agent instructions, skills or hooks before and after, on the plan's benchmark or by timing or counting the exact thing it targets, and give it one verdict: `helped`, `hurt` (lower pass rate, or more tokens or time for the same pass rate), `no effect`, `confounded` (one agent run per side, or several changes behind one difference) or `not measured`. Revert a `hurt` change. Keep a `no effect` change only when it cuts size. A `confounded` or `not measured` change stays until a later run decides it. Keeping the base harness is a valid result. A check that guards a defect follows HAR-03, and a safety line follows AGENTS.md Safety, not this rule.
- Lessons: a plan records at most one lesson per batch as cue (the kind of situation), lesson (the change, naming the file) and evidence (the verdict rows). A lesson resting only on `confounded` rows is marked as a hypothesis.
- Checked by: `review`.

### HAR-16 Loaded instruction text has a budget

- Rule: A line added to `AGENTS.md` or `CLAUDE.md` (loaded every turn) or to a `.claude/rules` checklist (loaded on touch) replaces a line, or carries a HAR-15 verdict. Knowledge needed in one situation goes in a skill, a script or a check. State a verified repository fact (such as "the pack's build alias adds the lock flag") instead of steps to rediscover it.
- Checked by: `review`; `agents-md` counts the lines of `AGENTS.md` and `CLAUDE.md` (QM-96).

## 10. Debt ratchet

### 10.1 How the ratchet works

A ratchet holds known violations, each with a number that moves only in its good direction. [quality-measures.md section 5](quality-measures.md#5-ratchet-files) lists each file with its row and step.

- A worse number fails, and so does a new file over a limit.
- A better number fails with `run harness ratchet update`; the new number lands in the fix's commit.
- A move in the bad direction is a protected edit that needs the owner's approval. A new repository starts empty.
- Code lines exclude blank lines, comments and test modules, as the pack defines them.

## 11. Skills and agents

### 11.1 Skills

Each skill is `.agents/skills/<name>/SKILL.md`: frontmatter with `name` and `description`, a numbered procedure and a `## Reporting` section, within [QM-97](quality-measures.md#311-harness-and-agent-process). A skill with side effects sets `disable-model-invocation: true`. Skills: `ship-a-change`, `debug-a-failure`, `write-test`, `review-change`, `write-docs`, `address-pr-comments` (side effect: it posts comments), `improve-harness` and `upgrade-harness`.

### 11.2 The fresh reader and the reviewer

Both run in a fresh context with Read, Grep and Glob only. `.agents/agents/fresh-reader.md` answers one question from the given files and quotes each unclear sentence. `.agents/agents/reviewer.md` reviews a diff; each finding has five lines: rule ID, file and line, quoted line, severity, and one sentence on why ([GIT-09](git-review.md#git-09-the-reviewer-works-in-a-fresh-context) to [GIT-11](git-review.md#git-11-review-covers-judgment-not-what-checks-cover)). Under Codex, the skills start a fresh read-only Codex run with the same prompt file.

## 12. CI layout

| Job | Runs |
| --- | --- |
| `fast` | `harness verify fast --ci` |
| `full` | `harness verify full --ci`; the only job that runs `defer_to_ci` steps |
| `required` | `if: always()`; fails unless `fast` and `full` succeeded. The ruleset requires only this job (`harness/project.toml` `[forge] required_job`). |
| scheduled | `harness verify scheduled --ci` nightly and weekly; opens an issue on failure |

- The YAML installs the pinned toolchain, the runner and the tools, restores caches and calls `harness`. It holds no gate logic.
- Jobs run on the labels in `harness/project.toml` `[forge] ci_runner`.
- Actions are pinned by commit SHA. Checkout uses full history, so the merge base is present.
- The default-branch ruleset requires the `required` job, linear history (`ruleset:linear-history`) and, once the owner turns it on, signed commits. Only the owner changes it.

### 12.1 Merge-base checks

On a pull request, the core checks (`commits`, `test-integrity`, `test-lists`, `protected-diff`) run in the form the default branch gives them. A project that installs the runner (`[harness] crate_dir = ""`) trusts the pinned binary: its run takes each core step of the default-branch tip's `harness/gates.toml` in that form, even when the branch deleted, renamed or weakened it (ruling R-28, **Proposed**). A project with its own harness crate builds it at the merge base and runs the core steps from that build first; the branch's own config then runs the branch's whole `harness/gates.toml`, with the core steps as report rows. The run fails when either pass fails. Quality stages are the stricter of the default-branch copy and the branch copy. `protected-diff` reads its rules from the merge base's `harness/policy.toml`, never from the branch.

Core paths, a change to which `protected-diff` lists as `QM-108.core`: the `[critical]` list of `harness/policy.toml` and the pack's build inputs (such as the lockfile and build config). The runner compiles in a floor for this list: the policy, gate, quality, tool and project files, CI workflows, CODEOWNERS and the git hooks.

Not stopped by this model: an ordinary check, tool configs, and a branch that skips the core run. The independent agent review before each merge is the stop for these.

### 12.2 Owner approval at the head commit

No pull request needs the owner's approval, except for the T3 and T4 acts of [AGT-07](agent-conduct.md#agt-07-ask-before-acts-the-owner-decides). A change to a protected or core path is such an act (design D-6). The owner approves it by a review of the head commit on the forge, or on any pull request by commenting `/approve` (first line; `/approve <prefix>` with 7 or more hex digits must match the head). The `owner-approval` workflow, which `harness sync` writes and GitHub runs from the default branch, then sets the commit status `harness/owner-approval` on the head and reruns the failed jobs of the head's `ci` run, waiting first for a run still in progress. The status names its own workflow run, and the checks count it only when that run is the default-branch `owner-approval` workflow on `issue_comment` in this repository, so a workflow on a pushed branch cannot forge it. `protected-diff` and `test-integrity` count that status only when `github-actions[bot]` set it, it is the latest such status of the head, and the path has a code owner; a status set with a personal token never counts (ruling R-87, **Proposed**). An owner's changes request vetoes both routes. A new push needs a new approval.

| Finding | Result |
| --- | --- |
| A protected path (`approval = "owner"` group) | CI: `QM-108.unapproved`, a gate in the core pack. A local run: report row `QM-108.core-local` with the next step. |
| A core path (section 12.1) | CI: `QM-108.core`, a gate in the core pack. A local run: report row `QM-108.core-local`. |
| A `test-integrity` finding | Report row `QM-40` (or `QM-40.unapproved` with a `Test-change:` trailer). |
| A path under `.worktrees/`, `.harness/` or `.artifacts/` | Fails. |
| An ADR moved to Accepted ([HAR-05](#har-05-only-the-owner-accepts)) | Fails unless a code owner approved the head commit. |
| A malformed commit header ([GIT-01](git-review.md#git-01-commit-headers-follow-conventional-commits)), a merge commit, or a `docs` or `chore` commit that touches `[commits] code_globs` ([GIT-04](git-review.md#git-04-one-logical-change-per-commit-and-the-type-matches-the-diff)) | Fails (`QM-91`). |

A project may set the stage of `QM-108.unapproved` and `QM-108.core` to `report` in its `harness/quality.toml` (a T3 change itself), as nexo did; then a pull request can weaken `harness/policy.toml` or a core path with only a report row, and the independent agent review before each merge is the control. An agent merges only when `required` is green.

### 12.3 CI caches

A cache only speeds up a build; it never skips a check ([ci-cache.md](../research/background/ci-cache.md)). Only a push to the default branch saves a cache, a project unit is never cached, `tools install` rechecks each restored binary's SHA-256, and the merge-base build stays cold. The header comment of `ci.yml` gives each setting's reason. Limit: a self-hosted runner that keeps one host lets pull request code change the toolchain or the runner.

## Rules in language packs

| ID | Pack |
| --- | --- |
| HAR-04 | rust (`packs/rust/standards/harness.md`) |
