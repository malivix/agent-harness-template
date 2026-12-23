# Harness standard

Status: **Decided**
Owner: the owner
Date: 2026-12-05

Claude Code and Codex share `AGENTS.md`. Only the owner changes a rule.
See `[project] runner_version` in `harness/project.toml` and each pack's supplement.
This guide covers local work and continuous integration (CI).
See [quality measures](quality-measures.md) for limits, [standards](README.md) for rule format and [agent conduct](agent-conduct.md#autonomy-tiers) for authority.

## 1. File tree

| Group | Paths |
| --- | --- |
| Agent map | `AGENTS.md` (limits in [QM-96](quality-measures.md#311-harness-and-agent-process)), `CLAUDE.md` (first line `@AGENTS.md`), a nested `AGENTS.md` per folder whose rules differ, `ARCHITECTURE.md` |
| Build and lint config | Owned by the language packs. Each pack supplement lists its files. Every build uses the locked dependency set. |
| Git and CI | `CODEOWNERS` (path from `harness/project.toml` `[forge] codeowners`), `.github/workflows/ci.yml`, `.github/workflows/scheduled.yml` |
| Harness data | `harness/project.toml`, `gates.toml`, `policy.toml`, `quality.toml`, `tools.toml`, `architecture.toml`, `allowlist.toml`, `components.toml`, `harness.lock` |
| Harness code | The `harness` binary, installed outside the repository. Engine changes go to the template repository |
| Agent files | `.agents/skills/<name>/SKILL.md`, `.agents/agents/{fresh-reader,reviewer}.md`, `.claude/settings.json`, `.claude/rules/*.md`, `.codex/config.toml` and `.codex/rules/project.rules`. The Claude folders for skills and agents link to the shared folders. |
| Ignored by git | The paths in `harness/project.toml` `[paths]`: `.harness/tools/`, `.harness/state/`, `.harness/ledger/`, the scratch folder with `quality/<step>.json`, `.artifacts/{verify,blocked}/<time>/`, `.worktrees/<branch-slug>/` |

Add `harness/ratchets/*.toml` or `harness/perf.toml` with the step that needs it.
`verify` reads stages from `harness/quality.toml`.
Compare the settings with [quality measures](quality-measures.md) and tool settings during review ([HAR-10](#har-10-every-step-has-one-qm-row)).

After a settings change, run `harness sync`. It writes only inside the project, never into a Git folder.
It writes the managed block and settings for selected agents.
GitHub projects with Git get CODEOWNERS and workflows.
Use `harness sync --check` to detect drift ([DOC-07](docs.md#doc-07-generated-files-are-never-edited-by-hand)).
For a `.harness-new` copy, follow `upgrade-harness`.

Start each `.claude/rules/<area>.md` with a `paths:` list of applicable files.
Give each frequent rule one line, ID first. Omit links. Keep the 40-line limit.

If present, `harness/components.toml` links each hook, step or skill to a failure.
After a model change, test one component at a time.
Apply [HAR-15](#har-15-keep-a-harness-change-only-on-evidence) before you propose removal.

### 1.1 Runner layout

Each command, check and parser has a module. Test each check with a planted fault ([HAR-12](#har-12-each-check-proves-it-can-fail)).
See `harness/architecture.toml` for unit flags (layer, `core`, `io`).

## 2. AGENTS.md and CLAUDE.md

### 2.1 AGENTS.md

For `AGENTS.md`, `agents-md` checks section order and [QM-96](quality-measures.md#311-harness-and-agent-process) limits.
`links` checks paths in backticks. See `[agents]` in `harness/project.toml`.

Start with a title and one sentence. Use this order.

1. `## Safety` for mandatory rules
2. `## Commands`
3. `## Where things live` without a table
4. `## How to work` with up to seven steps
5. `## Rules easy to get wrong here` (optional)
6. `## Done means`

The project owns text outside `<!-- harness:managed:start -->` and `<!-- harness:managed:end -->`.
For different local rules, add a nested `AGENTS.md`. The nearest file takes precedence.
Use uppercase `AGENTS.md` for maps only. `check:links` rejects other case forms.

### 2.2 CLAUDE.md

`harness sync` puts `@AGENTS.md` first. Add Claude instructions below it.
`check:agents-md` rejects lines that repeat `AGENTS.md`.

## 3. Harness commands

Read the selected tier's summary and rows. A successful command can skip steps.

| Moment | Command | Read in the output |
| --- | --- | --- |
| Start a change | `harness workon <type>/<name>` | Last line: the worktree path. |
| Before a commit | `harness verify fast` | Pass: the last line only. Each FAIL row gives diagnostics and a log path. |
| One failing step | `harness verify <tier> --step <id>` | Use the original tier. For `lint@api`, select `lint`. |
| A risky change or a CI failure | `harness verify full` | Read the full tier separately. The run record lists deferred and skipped steps. |
| The spec looks wrong | `harness blocked "<reason>"` | Last line: the report path. |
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

- Create a branch and worktree. The command never commits, pushes, merges or deletes branches.
- In a workspace, select `<repo>`. Without Git, edit in place. `verify` uses snapshots.
- Match `^(<types>)/[a-z0-9][a-z0-9._-]*$`. The runner fixes `<types>` at `feat|fix|chore|docs|refactor|test|perf|ci|build`.
  Changing `[commits] branch_types` in `harness/project.toml` cannot extend this list.
- Without `--from`, the runner uses `origin/<default_branch>` if available, then the local default branch.
  Never start the reference with `-`.
- `--remove` keeps the branch. Local edits or unpushed commits prevent removal.
- After it creates a worktree, `workon` runs `[workspace] workon_setup` from the default branch's `harness/project.toml` there: a program and its arguments, with no shell, a gate program's environment and a 600 s deadline. A `--from` ref cannot change the command. Its stdout comes before the path, which stays the last line, and its stderr goes to `.artifacts/workon/setup.log`. A setup that fails, times out or cannot start prints a warning, the worktree stays, and the exit code is 0.

### 3.3 verify fast and verify full

```text
harness verify <fast|full|scheduled> [--staged] [--pre-commit] [--ci] [--step <id>]... [--all-units] [--rerun]
```

- `--staged` selects staged files for pre-commit. With Git, other edits can trigger a private copy of the index.
  A matching checkout can use ignored build folders. A staged run gives no proof for a clean commit.
- `--pre-commit` runs every in-process check except `commits` and only the program steps with `pre_commit = true`, such as the format step.
  Tests, lint and the other program steps wait for the hand-run `verify fast` and CI. The run is partial.
  It prints no `code` row, as other partial runs. `pre_commit` on a check step or outside `[[fast]]` is a config error.
- `--ci` runs `defer_to_ci` steps (section 12.1).
- `--step` selects steps by ID. For `lint@api`, use `--step lint`.
  Examine each unit's result. A successful retry can include SKIP or DEFER.
- `--all-units` includes all packages and unit programs, even without changes. Use it after a change to a shared Cargo input when the workspace has a root package: the default run then tests only the root (R-138).
  Step selection, workspace filters, tool requirements and CI restrictions still apply.
  For example, `--step test-api` excludes `test-web`.
- `--all-crates` includes all packages but retains unit path filters.
- `--rerun` runs every step again. Without it, a local run reuses a program step's pass from the last 24 hours when nothing it reads changed: the command, its environment, the program, the runner, the merge base and the changed files that match `when_changed` or `[scope] build_inputs`. The run names the reused steps. CI, `--staged` and the scheduled tier never reuse a pass.
  Not compared: files that Git ignores, the target of a link, the Git history and index, and a tool that the program starts and the step does not name in `tool`. Set `reuse = false` on a step that needs them.

The runner passes arguments directly. npm scripts can use a shell.
The runner clears the environment, then adds permitted variables and `env`. With `--ci`, it applies `ci_env` last.
Before the steps start, each verify run checks each selected tool key once.
For a direct binary install, check the file against the SHA-256 in `harness/tools.toml`.
Check before and after the version command. Both hashes share its deadline.
A mismatch stops verification with exit 4. Run `harness tools install`.
Use a separate clone if the main checkout pins a different binary.
A Cargo release digest applies only to the prebuilt copy. A source build can differ.
Hash commands, version commands, installer downloads and package managers do not inherit `GH_TOKEN`.
The first selected step for each key supplies the version check's `timeout_s`.
The check and any local fallback share that limit and the remaining fast tier time.
Each stream can supply up to 128 MiB. A timeout or excess output stops verification with exit 4.
Each step keeps its own command and time limit.

For each tool version command, `init`, `tools install` and `doctor` use the first applicable `timeout_s`.
With `--tier`, use only that tier. Otherwise, check fast, full and scheduled in order.
Use the fast tier limit for a tool without a matching step and for each other doctor probe.
A timeout or excess captured output stops setup with exit 4.

Each missing tool gets a separate 480 s for the registry request, download and build together.
To change this limit, put `--timeout-s` last. Use 1 to 3600 seconds.
For example, run `harness tools install --tier fast --timeout-s 120`.
Send package output to stderr as it arrives. Each captured registry stream can supply up to 128 MiB.
Version checks keep their own limits. Keep a job timeout for the whole installation.
With no terminal on standard input, setup stops the process group on Linux and macOS.
If `init` reports installed files and a failed tool check, fix the cause.
Run `harness tools install` and `harness doctor`. Keep the lock file.

For pinned steps, `PATH` starts with the main checkout's `.harness/tools/bin`. Other steps can use project tools first.

Local runs in one checkout share `.artifacts/verify.lock`. A second run waits.
Keep the lock in place. Let earlier versions finish before you replace the runner.
Use separate checkouts for CI jobs. `--ci` takes no lock.

A step that exceeds `timeout_s` fails with `timeout`.
The `verify fast` deadline covers the tier ([QM-103](quality-measures.md#41-tier-budgets-qm-103)).
The budget warning adds the configured limits for each selected run, including each unit.
If the deadline prevents a step from starting, the step fails with `not started`.
In `timing.json`, check `steps[].deadline_before_start`. A zero time alone can also mean a very short run.

For `test-lists`, read the row in `gate.json` for missing comparisons.
The count covers names at the head. A missing tool or base folder can give `SKIP`.
A finding keeps its stage. If head lists ran but gave zero names in total, HAR-09 still applies.
A failed head command blocks the check. Other units can still report removed tests.
The header shows up to ten reasons and counts the rest. Recheck the listed commands locally for details.

Each `test-integrity` or `test-lists` base comparison uses a private worktree in the scratch folder.
Discard interrupted workers to reclaim abandoned worktrees. Keep separate CI checkouts for reports and head builds.
For each check, all list commands share the earlier step or tier deadline.
The runner waits for both output streams to close and the command to exit.
Each timed stream can supply up to 128 MiB. Cleanup can take more time.
Other built-in work can continue until it returns. The runner rejects late results.
A full-tier check without `timeout_s` has no step deadline. Both discovery checks omit it by default.

On Linux and macOS, run `HARNESS_SUPERVISE_LOCAL=1 harness verify fast` for local checks that start workers.
The same option applies to `full` and `scheduled`. Local checks keep the checkout lock.
A supervised checkout lock wait uses the 480 s setup limit. All ledger writes in one report share a separate 480 s limit.
The tier clock starts after the checkout lock is available. The ledger is a report.
A completed gate remains valid if the caller stops during a later ledger write.
CI-only steps still defer. If the caller stops the CLI, the verifier checks for cancellation before it publishes a gate.

On these systems, supervised local runs and `--ci` use `/bin/kill` to stop the active program group on timeout or cancellation.
The verifier sends up to two TERM requests so the program can stop its own test groups.
It then sends KILL to the original group. The timeout stays a failure.
If the group already exited, the last signal can report an error.
Other hosts and default local runs stop only the direct child on timeout. Detached workers can survive.
After `local-group-timeout`, `ci-group-timeout`, `step-reap-timeout` or an interrupted verifier, retry in a fresh checkout.
Use separate build and report folders.

Find step results in `<scratch>/quality/<step>.json` ([HAR-11](#har-11-read-results-from-parsed-output)).
A scratch setting change applies on the next run.
The runner keeps the last ten log folders in `.artifacts/verify/<time>/`.
A failed gate saves final FAIL and UNKNOWN rows in `failures.json`.
Read the summary and notes. Failure output includes diagnostics, fixes and log path within 40 lines ([HAR-13](#har-13-gate-output-fits-the-agents-context)).

For Rust `test-integrity`, `examined` counts test functions at the head.
In CI, use the larger of that count and the selected nextest cases at the head when all source files parse.
This includes generated tests without adding overlapping counts. The count cannot prove that tests ran.

For a Rust CI run with a merge base, read `steps[].phases_ms` in `timing.json` for `test-integrity`.
The runner times both nextest calls (`head_list`, `base_list`), `base_checkout`, `base_cleanup` and `compare`.
Comparison includes reading the lists and checking source. Only phases that ran have times. A time below 1 ms shows as zero.
A successful gate prints times before the totals if space permits. On a check error, look for `failed_phases` in the step log.
The log can contain partial times without a gate result.

On a successful CI gate, read `Slowest steps (ms)` before the totals if space permits.
It shows up to three started steps from the branch run. Equal times keep plan order.
For `test@#4`, read the fourth entry in `timing.json` for the unit name.
An ID longer than 32 characters appears as its position, such as `#4`.
Read the merge-base build time separately.

**Summary**

`N passed, N failed, N unknown, N deferred, N skipped. Logs: <path>`

| Row | When | Fails the run |
| --- | --- | --- |
| PASS | Exit 0 and no parsed failure. | no |
| FAIL | Non-zero exit, a parsed failure, a timeout, or the step could not start. | yes |
| UNKNOWN | `examined = 0` or no count, though the step has inputs ([HAR-09](#har-09-a-step-that-examined-nothing-fails)). | yes |
| DEFER | `defer_to_ci = true` without `--ci`. | no |
| SKIP | `scope = "changed-units"` and no unit changed, `when_changed` matched nothing, or the check needs history and the workspace has no version control (reason `no VCS`). | no |
| REPORT | `report_only = true`, and the check finished within its limit and the tier deadline. A timeout, a signal, a fault or a non-zero exit without findings is FAIL. A check that examined nothing is UNKNOWN. Also `links-online` with `--ci`, when Lychee reports timeouts and no error. | no |
| GATE-DIFF | The branch removed or changed a default-branch step. | no |

### 3.4 Other commands

| Command | Does |
| --- | --- |
| `harness check-harness`, `harness check <id>` | Check the harness or run a single built-in check. Use `verify` with the tier and step ID for an external program. |
| `harness tools install` | Installs every `harness/tools.toml` tool at its exact version into the main checkout's `.harness/tools/` and checks each SHA-256. `--skip-scheduled` leaves out a tool that only scheduled steps name. The pull request jobs pass it. |
| `harness commit-msg <file>` | Checks one commit message against [GIT-01](git-review.md#git-01-commit-headers-follow-conventional-commits) and [GIT-02](git-review.md#git-02-the-body-says-why-and-carries-the-required-trailers). |
| `harness blocked "<reason>"` | Writes `.artifacts/blocked/<time>.md`. The report identifies the latest completed gate when available. The turn ends as not verified ([AGT-05](agent-conduct.md#agt-05-when-the-spec-looks-wrong-stop-and-report-blocked)). In a headless run it also records each "ask" that became a deny. |
| `harness doctor` | Reports the toolchain probes, the tool pins and a tracked `core.hooksPath` folder. When the runner cannot read `harness/project.toml` and the file pins another `runner_version`, it reports both versions and prints the install command of the pinned runner. Use `harness sync --check` for generated files. A clean report cannot establish permission parity. |
| `harness init`, `harness sync`, `harness upgrade [--check]` | Install the template, write the generated files, and move to a new template version (install runbook `docs/runbooks/install-harness.md` of the docs pack). |

A retired command (`ratchet`, `bench`, `accept`, `pinned`, `lease`, `trust`, `improve`, `upstream`, `ledger verify`, `hook`) prints one line and exits 0. `accept`, `bench`, `lease`, `ledger verify` and `ratchet` exit 2, because their exit code was a verdict. Remove the call.

## 4. Hooks

The harness adds no agent hooks. `harness sync` removes earlier harness hooks and keeps project hooks.
It adds no Git hooks either: a tracked hook folder lets a branch that you check out run programs. `harness verify fast` and CI run the same checks.
For a hook of your own, use the untracked `.git/hooks` folder. `pre-commit` can run `harness verify fast --staged --pre-commit`: the in-process checks except `commits`, and the format step, in seconds. `commit-msg` can run `harness commit-msg "$1"`.

## 5. harness/gates.toml

Use `version = 1`, `[repo]` and one `[[fast]]`, `[[full]]` or `[[scheduled]]` table per step.
Packs supply steps. `harness/project.toml` names the default branch.

| Field | Type | Meaning |
| --- | --- | --- |
| `id` | string | Unique in its tier, kebab case. A QM row names it ([HAR-10](#har-10-every-step-has-one-qm-row)). |
| `program` | string | A bare program name. Pinned steps search `.harness/tools/bin` first. |
| `args` | list of strings | Passed as is. No globbing or variable expansion. |
| `check` | string | An in-process runner check instead of `program`. One of the two is required. |
| `parser` | string | How the runner reads the output: a pack parser, `exit-code`, `junit`, `sarif`, `lines` or `test-output`. |
| `tool` | string | A key in `harness/tools.toml`. A missing or wrong version exits 4. |
| `env` | table of strings | Fixed values for the program. These override inherited values. |
| `ci_env` | table of strings | With `--ci`, apply these after `env`. Use fixed, nonsecret values. Keep names unique across case. |
| `shard_args` | list of strings | Program steps only. Added to `args` in a `verify --shard <k>/<n>` run, with `{shard}` as `k` and `{shards}` as `n`, such as `["--partition", "count:{shard}/{shards}"]` for nextest. Without it the step runs whole in every shard. |
| `scope` | `"workspace"` or `"changed-units"` | Default `"workspace"`. |
| `packages` | `"all"` or `"lib"` | Default `"all"`. `"lib"` keeps only changed units with a library target, and needs `scope = "changed-units"`. |
| `when_changed` | list of globs | Skip unless a changed path matches. A `!` glob excludes paths: with `["**", "!**/*.md"]` a change of documents alone skips the step. A run with `--ci` ignores the `!` globs, because a test can read a document. |
| `timeout_s` | integer | Required for `program` steps. At most 3600. If fast limits exceed the tier deadline, the runner warns and keeps the deadline. |
| `reuse` | bool | `false`: a local run never takes the last pass of the step (section 3.3). Default true. |
| `defer_to_ci` | bool | Required true for a tool with `ci_only = true`. |
| `pre_commit` | bool | Default false. True runs the program step in `verify --pre-commit`, the pre-commit hook. Mark only a fast program step that takes about a second, such as a format check. In-process checks run there without it. An older runner refuses the key, so update the pinned runner first. |
| `report_only` | bool | True only when none of the step's QM rows has stage `gate`. It covers the findings of a check that finished, not a timeout ([section 3.3](#33-verify-fast-and-verify-full)). |

Use each placeholder as a separate argument. The runner expands it once.
It keeps placeholder text in unit names and paths unchanged.
For Cargo, the runner removes `--locked` only if the step folder has no lockfile locally or at the merge base.
The Git lookup uses the program deadline. A failed lookup stops the build.
The runner adjusts the flag before it inserts unit paths.
It keeps arguments after `--`.
`{packages}` selects changed units in pack syntax. `{core_packages}` selects units with `core = true`.
`{diff_file}` names the file with `git diff <merge-base>`. For `parser = "junit"`, use one `{junit}` argument instead of `report` to request a separate XML path per attempt.
For nextest with the `test` or `test-all` parser, use `--profile NAME --tool-config-file {nextest-junit}` to request a separate store.
Keep the profile's JUnit path at `junit.xml` and leave `store.dir` unset.
Other `{` text causes a configuration error.

`<scratch>/quality/<step>.json` lists the step ID, `examined`, state and findings.
Each finding gives the QM ID, path, line, value, limit and fix.
Only findings at the `gate` stage can fail a step. Execution errors can also cause failure.

## 6. Command rules and protected paths: harness/policy.toml

The runner generates Claude permissions and Codex prefix rules from the policy.
Tests compare examples only. Examine each tool's command prefixes and file patterns.

The template leaves Git commands to the user and branch rules to the forge.
Claude can edit policy and workflow files. Review the diff before merge.
The forge cannot restore discarded local work. Check local changes before you discard files.
Secret file, release, approval and administrator restrictions still apply.

Under `[defaults]`, `unmatched = "allow"` permits unmatched commands. With `"ask"`, Claude Code asks first.
Without a person available, deny the request and record it with `harness blocked`.

`[[protected]]` groups specify paths and tiers (section 8).
The runner reads `policy.toml` at the merge base. A branch cannot reduce its own protection.
The compiled minimum keeps `[critical]` paths in the review report.
These include policy, `gates.toml`, `quality.toml`, the runner pin, CI, `CODEOWNERS` and a `.githooks/` folder.

| Field | Meaning |
| --- | --- |
| `[[protected]] paths` | Globs from the checkout root, matched without case. `*` stays inside one path part. |
| `[[deny_content]]` `id`, `reason` | Required. The reason prints with each finding. |
| `[[deny_content]]` `paths` | Globs of the files the rule reads. |
| `[[deny_content]]` `adds_line` | A regex. A new line that matches it, against the merge base, is a finding. |

## 7. Quality gate

See [quality measures](quality-measures.md) for step IDs and [section 4.1](quality-measures.md#41-tier-budgets-qm-103) for tiers, budgets and network access.
Scheduled failures do not block a merge. See the run link in the job summary.
CI also opens an issue unless GitHub confirms that Issues is disabled.

### 7.1 Version policy

- Each pack pins its toolchain to the latest stable release. The pack supplement names the file and the components.
- Every outside tool has an exact version in `harness/tools.toml`, with a SHA-256 for binary installs. QM rows never carry a version.
- A tool or toolchain upgrade is its own commit, after the cooldown of [SEC-06](security.md#sec-06-a-new-version-waits-out-the-cooldown).

### 7.2 Harness checks

Built-in checks include `agents-md`, `links` (paths, case and anchors), `commits` ([GIT-01](git-review.md#git-01-commit-headers-follow-conventional-commits)),
`test-integrity` ([QM-40](quality-measures.md#35-tests-pass-integrity-and-hygiene)) and `protected-diff` (section 12.2).
Packs add checks such as Rust `unsafe-scope`. See each module's failure conditions and the runner's CI tests with planted faults.

## 8. Protected files

For GitHub repositories, `harness sync` generates `CODEOWNERS` from `harness/policy.toml`.
Use `CODEOWNERS` to identify the owner of each path.
Agents can edit protected files. Review each `protected-diff` finding.
T3 changes need the owner's approval ([autonomy tiers](agent-conduct.md#autonomy-tiers)).

| Paths | Why |
| --- | --- |
| `AGENTS.md`, `CLAUDE.md`, `.claude/rules/**`, `.claude/settings.json`, `.agents/agents/**`, `.codex/**` | Agent instructions, permissions and prompts |
| `harness/**`, `.github/workflows/**`, `CODEOWNERS` | The gate and its entry points |
| The pack's lint, format, toolchain and test runner config | Lints, thresholds, toolchain, test runner |
| `supply-chain/**`, `THREATS.md`, the pack's audit config and secret canary test | Supply-chain and security escape hatches ([security.md section 8](security.md#8-escape-hatches-in-supply-chain-config)) |
| `docs/standards/**`, `docs/quality/history.jsonl` | The rules and the quality record |
| `.gitattributes`, `.worktreeinclude`, `contracts/**`, `REUSE.toml`, `LICENSE*`, `LICENSES/**`, `vendor/**` | Git behavior, contracts, licences, vendored code |

`docs/decisions/**` requires T2 review. Tests have no code owner:
with the Rust pack, `test-integrity` ([QM-40](quality-measures.md#35-tests-pass-integrity-and-hygiene)) reports a removed or weakened test. With the other packs, `test-lists` reports a removed test.
`protected-diff` rejects unauthorized ADR acceptance ([HAR-05](#har-05-only-the-owner-accepts)).

Protect each [security exception file](security.md#8-escape-hatches-in-supply-chain-config) when you add it.
Compare the policy with the actual files. `harness doctor` does not verify that each path exists.

### 8.1 Shell writes

No harness hook checks edits or shell writes such as `sed -i`. The default sandbox, where available, has limits.
CI uses merge-base checks (section 12.1). Never commit `.harness/`, `.worktrees/` or `.artifacts/` paths.

## 9. Harness rules

### HAR-01 Run the gate before reporting done

- Rule: Report done only when the CI `required` job is green on the pull request and, unless the change is small, an independent review found no blocker. When the gate cannot pass for a reason outside the change, run `harness blocked "<reason>"`.
- Checked by: `review`.

### HAR-02 Work in a worktree

- Rule: In a Git repository, start with `harness workon`. Edit only inside the printed worktree. Without Git, use the project folder (`docs/layouts.md`, docs pack).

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
- A better number goes into the file in the fix's commit. The runner ships no ratchet step: the project's own step compares the values.
- A move in the bad direction is a protected edit that needs the owner's approval. A new repository starts empty.
- Code lines exclude blank lines, comments and test modules, as the pack defines them.

## 11. Skills and agents

### 11.1 Skills

Each skill is `.agents/skills/<name>/SKILL.md`: frontmatter with `name` and a `description` that says what the skill does and then "Use when ...", then numbered steps and a report form, within [QM-97](quality-measures.md#311-harness-and-agent-process). Skills: `ship-a-change`, `review-change`, `debug-a-failure`, `write-test`, `write-docs`, `improve-harness` and `upgrade-harness`.

### 11.2 The reviewer and the fresh reader

Use a new context for each agent. Neither one edits files.
The reviewer reads the diff, runs the code paths that can fail, and gives the location, the problem, the severity and the fix for each finding.
The fresh reader answers one question from one document and quotes the sentences that are not clear.
See [GIT-09](git-review.md#git-09-the-reviewer-works-in-a-fresh-context) through [GIT-11](git-review.md#git-11-review-covers-judgment-not-what-checks-cover).
In a client without subagents, start a separate read-only run with the same prompt file.

## 12. CI layout

| Job | Runs |
| --- | --- |
| `fast` | `harness verify fast --ci` |
| `full` | `harness verify full --ci`, with `--skip <id>` for each step of `[[ci.jobs]]`. Only full-tier jobs run `defer_to_ci` steps |
| each `[[ci.jobs]]` row | `harness verify full --ci --step <id>...` beside `full` (**Proposed**, R-331). With `shards = n`, jobs `<id>-1` to `<id>-<n>` each add `--shard <k>/<n>`. Each row has its own build cache key; only its first shard saves it |
| `required` | Uses `always()` on verification runs. Fails unless every verification job succeeded. The ruleset requires only this job (`harness/project.toml` `[forge] required_job`). |
| scheduled | `harness verify scheduled --ci` nightly and weekly. Reports failures as described in [section 7](#7-quality-gate). The `upgrade-check` job fails the run when `harness upgrade` to the pinned template revision is due. It opens no issue and does not look for a newer template |

- The workflow installs pinned tools, toolchain and runner. It calls `harness` for gate logic.
- See `[forge] ci_runner` in `harness/project.toml` for default job labels.
  Optional `required_runner` labels apply only to the required job.
- Actions use commit IDs. Checkout includes full history for the merge base.
- Only the owner changes default branch rules. Require `required` and linear history (`ruleset:linear-history`).
  The owner can require signed commits.

A slow full step can leave the `full` job for one of its own. Name it in `harness/project.toml`:

```toml
[[ci.jobs]]
id = "tests"
steps = ["test-all"]
shards = 2   # optional; the step needs `shard_args`
```

A step that reads another step's output in the same run, such as a coverage report, goes in the same row. In a sharded row it reads that shard's output only.
`verify --skip` takes no core step out of the merge-base run that its own job runs. `--step` and `--skip` are usage errors together, and an unknown ID is a usage error.

### 12.1 Merge-base checks

For pull requests, CI runs the default branch versions of `commits`, `test-integrity`, `test-lists` and `protected-diff`.

For a GitHub merge preview in a single repository, check out the event commit with full history.
Keep `GITHUB_REPOSITORY` set to the target repository in `owner/name` form.
Use a regular event file of at most 25 MiB.
The runner checks both parents against the event. The first parent must remain in the target branch history.
Use that parent for the comparison even if the PR merged while the job waited.
If the checkout disagrees with the event, start a new run from the correct checkout.

- For an **installed runner**, the pinned binary uses each configured core step from the default branch tip.
  This includes steps the branch removes, renames or weakens (R-28, **Proposed**).
- With a **local runner crate**, CI builds the runner at the merge base, unless its release build has the same sources (R-376).
  Cargo has 480 seconds and 128 MiB per output stream. A timeout or excess output gives `merge-base-build` and exit 4.
  Keep `RUNNER_TEMP` outside the checkout. Use disposable workers. An interrupted build can leave a worktree.
  The two verification passes keep their existing limits.
  The base runner runs the configured `commits`, `test-integrity` and `protected-diff` steps first.
  The branch reports those steps and runs the rest, including `test-lists` with default branch settings.

A failure in either run fails CI. The stricter quality stage applies.
The protected path check uses the policy at the merge base.

`protected-diff` lists core changes as `QM-108.core`.
Core paths include the `[critical]` list in `harness/policy.toml` and pack build inputs such as lockfiles and build settings.
The runner's compiled minimum includes the policy, gate, quality, tool and project files, CI workflows, CODEOWNERS and a `.githooks/` folder.

This protection excludes ordinary checks, tool settings and branches that omit the core run.
Independent agent review covers these cases before each merge.

### 12.2 Owner approval at the head commit

The owner decides the actions in [AGT-07](agent-conduct.md#agt-07-ask-before-acts-the-owner-decides).
A file path alone does not require approval in a new project.
For approval, the runner accepts a code owner review of the head commit.
It ignores comments and commit statuses. An outstanding request for changes from an owner prevents approval.

| Finding | Result |
| --- | --- |
| A protected path (`approval = "owner"` group) | CI: `QM-108.unapproved`, a report in the core pack. A local run: report row `QM-108.core-local` with the next step. |
| A core path (section 12.1) | CI: `QM-108.core`, a report in the core pack. A local run: report row `QM-108.core-local`. |
| A `test-integrity` finding | Report row `QM-40` (or `QM-40.unapproved` with a `Test-change:` trailer). |
| A path under `.worktrees/`, `.harness/` or `.artifacts/` | Fails. |
| An ADR moved to Accepted ([HAR-05](#har-05-only-the-owner-accepts)) | Fails unless a code owner approved the head commit. |
| A malformed commit header ([GIT-01](git-review.md#git-01-commit-headers-follow-conventional-commits)), a merge commit, or a `docs` or `chore` commit that touches `[commits] code_globs` ([GIT-04](git-review.md#git-04-one-logical-change-per-commit-and-the-type-matches-the-diff)) | Fails (`QM-91`). |

Existing projects keep their stages for `QM-108.unapproved` and `QM-108.core`.
A project can gate either row. The stricter stage still applies during a transition.
To merge, the agent still needs a successful `required` result.

**Proposed.** A submitted review comment starts no worker. Its jobs have separate names.
Check the result of the verification run for the head commit.
An approval, a request for changes or a review dismissal starts both tiers again.
With `[ci] rerun_on_review = false`, a review starts no run (**Proposed**, R-333). The approval rows then read reviews from the last run, so re-run the jobs by hand when a gating row waits for an approval.

### 12.3 CI caches

Generated workflows have no cache step unless `[ci] cache_paths` names folders (**Proposed**, R-328). Then the fast and full jobs restore them, each tier under its own key from `[ci] cache_key_files` (required; letters, digits and `._-/*` only, inside the checkout), and only a passing push to the default branch saves them.
`[ci] cache_when_changed` lists git glob paths, such as `["**/*.rs", "**/Cargo.toml", "Cargo.lock"]` (**Proposed**, R-332). A pull request then restores only when its merge commit changes a matching path, so a docs change downloads no build. Every other event restores.
If the project adds other caching, retain all checks and verify binary digests.
Save caches only on default branch pushes. Exclude the merge-base build. Exclude project units too, unless the build tool rebuilds a unit whose sources are newer than its outputs, as Cargo does after a fresh checkout; the generated cache relies on that.
Persistent hosts can retain toolchain or runner changes.

## Rules in language packs

| ID | Pack |
| --- | --- |
| HAR-04 | rust (`packs/rust/standards/harness.md`) |
