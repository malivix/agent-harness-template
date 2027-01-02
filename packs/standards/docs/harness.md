# Harness standard

Status: **Decided**
Owner: the owner
Date: 2026-12-05

This standard covers the `harness` command, its files in `harness/` and continuous integration (CI). [Quality measures](quality-measures.md) holds the limits.

## 1. Generated files

After a settings change, run `harness sync`. It writes the managed block of `AGENTS.md`, the `.claude` and `.codex` settings, `CODEOWNERS` and the workflows. `harness sync --check` finds drift.

Merge each `.harness-new` copy into your file, then delete the copy.

## 2. AGENTS.md and CLAUDE.md

`agents-md` checks that `AGENTS.md` exists, that `CLAUDE.md` imports it and that no `AGENTS.override.md` hides it. It checks lengths and required sections only when `[agents]` of `harness/project.toml` sets them.

The project owns the text outside `<!-- harness:managed:start -->` and `<!-- harness:managed:end -->`. The nearest `AGENTS.md` takes precedence. `CLAUDE.md` starts with `@AGENTS.md` and repeats none of its lines.

## 3. Harness commands

| Moment | Command | Read in the output |
| --- | --- | --- |
| Start a change | `harness workon <type>/<name>` | Last line: the worktree path |
| Before handover | `harness verify` | The last line: the result and each failed check. `error[<check>]` gives place, reason and what to do. |
| Single steps, also from a CI failure | `harness verify <step>...` | For `lint@api`, select `lint`. |
| The spec looks wrong | `harness blocked "<reason>"` | Last line: the report path |
| Setup looks off | `harness doctor` | Each `error[doctor]` names a problem and tells you what to do. |
| A tool is missing | `harness tools install` | `--skip-scheduled` leaves out tools for scheduled steps. |

To give each tool another limit than 1800 s, end the install command with `--timeout-s <1 to 3600>`.

### 3.1 Exit codes

- 0: no check failed.
- 1: a check failed or gave no result. This counts more than 4.
- 2: usage error.
- 3: a harness file is missing or invalid.
- 4: Git, a pinned tool or the toolchain is missing or has the wrong version. A missing tool stops only the checks that need it.

### 3.2 workon

```text
harness workon [<repo>] <type>/<name> [--from <ref>]
harness workon --list
harness workon --remove [<repo>] <type>/<name>
```

- A name matches `^(<types>)/[a-z0-9][a-z0-9._-]*$` with the fixed types `feat|fix|chore|docs|refactor|test|perf|ci|build`.
- The start is `--from`, else `origin/<default_branch>`, else the local default branch.
- `workon` refuses a name that a local or remote branch has. To continue that branch, give it as the start: `harness workon feat/a --from feat/a`, or `--from origin/feat/a`.
- `--remove` keeps the branch. It refuses local edits, and commits that no remote and no default branch hold, unless a merge into the default branch would change nothing, as after a squash merge.
- `--remove` moves single ignored files, such as `.env`, and the `harness blocked` reports to `.worktrees/.kept/`. A folder that Git ignores as a whole, such as `target/`, goes.
- `[workspace] workon_setup` of the default branch runs in the new worktree for at most 600 s. A failure only warns. Read `.artifacts/workon/setup.log`.
- The new worktree gets the build output of the main checkout where the file system copies without cost, so Cargo builds no dependency again.

### 3.3 verify

```text
harness verify [<step>...] [--staged] [--pre-commit] [--step <id>... | --skip <id>...] [--all-units] [--rerun]
```

Without a step it runs the `[[fast]]` steps that the change selects and the built-in checks of `[[full]]` that are not deferred to CI, and names what only CI runs. A step ID has one meaning in all tiers. The target is 60 s. `--ci` runs every check but the `[[scheduled]]` ones. `verify fast`, `full` and `scheduled` run one table of `harness/gates.toml`; `--shard` needs one.

- `--staged` checks the staged files. It proves nothing for a clean commit.
- `--pre-commit` runs the built-in checks except `commits`, and the steps with `pre_commit = true`.
- `--ci` also runs `defer_to_ci` steps, with `ci_env`.
- `--step <id>` selects steps and `--skip <id>` leaves them out. Never combine them. Use `--step` for a step whose ID is `fast`, `full` or `scheduled`.
- `--all-units` includes unchanged units. Use it after a change to a shared Cargo input when the workspace has a root package (R-138). `--all-crates` does so too, but keeps their path filters.
- `--shard <k>/<n>` runs one part of each step that has `shard_args`.
- `--rerun` ignores earlier passes.

Without `--rerun`, a local run reuses a program step's pass from the last 24 hours while nothing in the checkout changed: every changed file, and the size and time of each file that Git ignores, such as installed packages. An ignored file that a step wrote, such as a coverage report, ends no pass of another step until somebody else changes it. Such a file of a step that keeps no pass, because it failed or has `reuse = false`, ends the passes of the later steps. Linked worktrees, common cache folders and folders with a `CACHEDIR.TAG`, except a Python environment, do not count.

It does not compare files outside the checkout, the target of a link, an ignored file of a submodule, an edit that Git is told to hide, the Git history and index, a tool that the program starts and the step does not name in `tool`, or a chain of three or more units of one step that build on each other against the order of their names. Set `reuse = false` on a step that needs them.

A run has one time limit, `[repo] run_limit_s` (default 3600 s). After it, the run fails and names what was stopped and what did not run. On Linux and macOS, `HARNESS_SUPERVISE_LOCAL=1` makes a local timeout stop the whole process group, as `--ci` does.

A second run in one checkout waits for `.artifacts/verify.lock`. Do not delete it. Step results are in `<scratch>/quality/<step>.json`, and the last ten log folders in `.artifacts/verify/<time>/`.

The result is on stdout, also when a setting is wrong or a tool is missing. Only a wrong command line and progress go to stderr. A run prints at most 40 lines and 6,000 bytes. When that is too little, notes, reasons and further places go first; the folder in the text has all of it. Each failed check keeps its name, its first finding and its place in the last line, also when the text gets longer.

| On the screen | When | State in `gate.json` |
| --- | --- | --- |
| `error[<check>]` | It blocks: a finding, a non-zero exit, a time limit, or no start | `FAIL` |
| `error[<check>]: no result` | The check has inputs but read none, or its output cannot be read | `UNKNOWN` |
| `warning[<check>]` | It does not block: a finding of a row that only reports, or of `report_only = true`. | `REPORT` or `PASS` |
| `warning: <check>: broke` | A check that only reports did not finish, for example without network | `REPORT` |
| `error[<check>]: did not run` | Its tool is missing. Exit code 4 | `MISSING` |
| `note: only CI runs` | `defer_to_ci = true` without `--ci` | `DEFER` |
| `note: did not run` | No matching change, not set up, or no version control | `SKIP` |
| `error[tests]` | The branch took out the only check that ran the tests of a part of the project. Put it back or add another one. | `FAIL` |
| `warning[<check>]: did not run` | The branch removed this check of the default branch. A check that it only changed runs and prints nothing. `protected-diff` lists the file. | `GATE-DIFF` |

The last line is one of these. Search for `^(error: )?verify (passed|failed|incomplete|did not run|did not finish)`; for a program, read the exit code or `gate.json`.

```text
verify passed: 8 checks in 0.9 s
verify passed with warnings: duplicates (25 findings); 8 checks in 0.9 s
verify incomplete: 1 check did not run (test); 1 check passed in 0.3 s
error: verify failed: lint (2 findings), test (3 of 40 tests); 6 checks passed in 2.0 s
error: verify did not run: harness/gates.toml is not valid
```

## 4. Hooks

The harness installs no hooks, because a tracked hook folder lets a checked-out branch run programs. In your own untracked `.git/hooks`, `pre-commit` can run `harness verify --staged --pre-commit`.

## 5. harness/gates.toml

The file has one `[[fast]]`, `[[full]]` or `[[scheduled]]` table per step.

| Field | Meaning |
| --- | --- |
| `id` | Kebab case, unique in its tier |
| `program`, `args`, or `check` | A bare program name and its arguments, without a shell, or a built-in check |
| `parser` | A pack parser, `exit-code`, `junit`, `sarif`, `lines` or `test-output` |
| `tool` | A key in `harness/tools.toml` |
| `env`, `ci_env` | Fixed values without secrets. `ci_env` applies last, with `--ci`. |
| `shard_args` | Arguments for `--shard`, such as `["--partition", "count:{shard}/{shards}"]` |
| `scope` | `"workspace"` (default) or `"changed-units"` |
| `packages` | `"all"` (default), or `"lib"` for changed units with a library target |
| `when_changed` | Globs that must match a changed path. A `!` glob excludes paths; a run with `--ci` ignores it. |
| `timeout_s` | Optional, at most 3600. It counts only for a step that reports |
| `defer_to_ci` | Required for a tool with `ci_only = true` |
| `pre_commit` | True for a program step of about a second |
| `report_only` | True only when no QM row of the step has stage `gate`. Nothing that happens to the step fails the run |

A placeholder is an argument of its own: `{packages}` (changed units), `{core_packages}` (those with `core = true`), `{diff_file}` (the diff from the merge base), `{junit}` (an XML path, instead of `report`) or `{nextest-junit}` (after `--tool-config-file`).

A `report` counts only when the program of the step wrote it. Before the start, the runner sets the time of the old file to a day in 2001 and keeps its text. A tool that leaves the file untouched gives no result. Prefer `{junit}`: each run has its own path.

## 6. Command rules and protected paths: harness/policy.toml

`harness sync` turns the policy into Claude permissions and Codex prefix rules. A prefix misses a flag after the operands, so the forge's branch rules stay the real limit. The runner reads the policy at the merge base, so a branch cannot reduce its own protection.

- `[defaults] unmatched`: `"allow"` permits a command that no rule names, and `"ask"` makes Claude Code ask.
- `[[protected]] paths`: globs from the checkout root, matched without case. `*` stays inside one path part.
- `[[deny_content]]`: `id`, `reason`, `paths` and `adds_line`, a regex that no new line may match.

## 7. Quality gate

A scheduled failure does not block a merge. CI opens an issue for it unless Issues is disabled.

### 7.1 Version policy

Each pack pins its toolchain to the latest stable release. Every outside tool has an exact version in `harness/tools.toml`, with a SHA-256 for a binary. An upgrade is its own commit, after the cooldown (SEC-06).

## 8. Protected files

The `[[protected]]` groups of `harness/policy.toml` list the protected files: agent instructions, harness data, workflows, standards, build and lint config, licences, contracts and security exceptions. Agents can edit them. A T3 change needs the owner's approval.

Review each `protected-diff` finding. Add each new [exception file](security.md#5-escape-hatches-in-supply-chain-config) to the policy.

## 9. Harness rules

### HAR-01 Run the gate before reporting done

- Rule: Report done only when the CI `required` job is green on the pull request and, for a [risky change](agent-conduct.md#autonomy-tiers), an independent review left no open blocker. When the gate cannot pass for a reason outside the change, run `harness blocked "<reason>"`.

### HAR-02 Work in a worktree

- Rule: In a Git repository, start with `harness workon` and edit only inside the printed worktree. Without Git, edit in place.

### HAR-03 Never weaken a gate

- Rule: Never remove a step, raise a threshold, add a ratchet entry or add a suppression without a reason. Raising a threshold needs an ADR the owner accepts.
- Checked by: `protected-diff` (report), `review`.

### HAR-05 Only the owner accepts

- Rule: An agent writes ADRs with status Proposed. Only the owner sets Accepted.
- Checked by: `protected-diff`.

### HAR-06 One copy of shared agent files

- Rule: Skills and agent prompts live in `.agents/`. `.claude/skills` and `.claude/agents` are symlinks to them.
- Checked by: `test`.

### HAR-07 A new measure starts at report

- Rule: A QM row starts with a working check. It moves through `report`, `baseline`, `ratchet`, then `gate`. The move to `gate` and each move of a tuned threshold need an ADR the owner accepts.

An exact rule, such as a cycle or a format diff, can go straight to `gate` when HAR-08 allows. A measure with no defect-linked threshold stays at `report` or `ratchet`.

### HAR-08 Only a verified tool or a tested own check can gate

- Rule: A QM row has stage `gate` only when every line that applies holds. A pack can add lines (E4 and E5 in Rust).

- E1: A third-party tool is "Verified yes" (RES-06), and the promotion pull request shows it catching a planted fault in this workspace.
- E2: An own check has an exact rule and passes its planted-fault tests.
- E3: A gate that the owner approved keeps its stage until the owner changes it.
- E6: The tool version is in `harness/tools.toml`, never in a QM row.

### HAR-09 A step that examined nothing fails

- Rule: A step with inputs that reports zero or no `examined` count gives `no result` and fails the run, unless it only reports. A test step whose changed crates or units hold no test is a note while others of the same step have some (`no-test-in-a-part`, **Proposed**).
- Checked by: `test`.

### HAR-10 Every step has one QM row

- Rule: Every step in `harness/gates.toml` has a QM row, and every QM row names its step. `harness/quality.toml`, the tool configs and [quality-measures.md](quality-measures.md) agree on tier, stage and threshold.

### HAR-11 Read results from parsed output

- Rule: A program step reads its tool's JSON or SARIF where offered, else its text. Pass or fail never comes from the exit code alone.
- Checked by: `test`.

### HAR-12 Each check proves it can fail

- Rule: Each check catches planted faults in two forms: one that matches its pattern exactly and one written another way.
- Checked by: `test`, `review`.

### HAR-13 Gate output fits the agent's context

- Rule: `verify` prints the diagnostics, the fix line and the log path, and cuts the rest to 40 lines.
- Checked by: `test`.

### HAR-14 Every escape hatch has a reason and is counted

- Rule: Each lint suppression, test skip, mutants skip, tool ignore entry and config exception has a reason, and an expiry where the tool allows one. A higher count than at the merge base needs the owner's approval.

### HAR-15 Keep a harness change only on evidence

- Rule: Compare each instruction, skill or hook change with the previous version and record a verdict. No verdict removes a defect check (HAR-03) or a safety instruction.

- `helped`: the target improved. Keep it.
- `hurt`: a lower pass rate, or more time or tokens for the same pass rate. Revert it.
- `no effect`: no difference. Keep it only if it reduces size.
- `confounded`: one agent run per version, or several changes at once. Compare again later.
- `not measured`: no comparison yet.

Keep a `confounded` or `not measured` change until a later comparison decides. You can also keep the original version.

A plan records at most one lesson per batch: the situation, the change and the verdict rows. A lesson from `confounded` rows is a hypothesis.

### HAR-16 Loaded instruction text has a budget

- Rule: A line added to `AGENTS.md` or `CLAUDE.md` replaces a line or carries a HAR-15 verdict. Knowledge for one situation goes in a skill, a script or a check.
- Checked by: `agents-md` (line counts, when `[agents]` sets them), `review`.

## 10. Debt ratchet

A [ratchet file](quality-measures.md#5-ratchet-files) holds known violations. The project's own step compares the values, because the runner ships none.

- A worse number fails, and so does a new file over a limit.
- A better number goes into the file in the fix's commit. A worse one needs the owner's approval.

## 11. The reviewer and the fresh reader

Give each agent a new context. Neither one edits files. Without subagents, start a separate read-only run with the same prompt file from `.agents/agents/`.

- The reviewer reads the diff, runs the code paths that can fail, and gives location, problem, severity and fix for each finding.
- The fresh reader answers one question from one document and quotes each unclear sentence.

## 12. CI layout

- `required` runs `harness verify --ci`: each check once, the cheap ones first. The ruleset requires only this job.
- With `[[ci.jobs]]`, each row runs its own steps beside a job `check`, and `required` fails unless all of them succeeded (**Proposed**, R-331).
- With `[ci] schedule`, such as `["17 3 * * *"]`, a second workflow runs `harness verify scheduled --ci`. Its `upgrade-check` job fails when an upgrade to the pinned template revision is due.

```toml
[[ci.jobs]]
id = "tests"
steps = ["test"]
shards = 2   # optional; the step needs `shard_args`
```

**Which tests run.** A pull request runs the tests of the changed crates or units and of the crates that use them. A push to the default branch runs the tests of all of them, once, so a fault that a pull request could not see is red there (`selective-pull-requests`, **Proposed**).

Put a step that reads another step's output in the same row. Job labels are in `[forge] ci_runner` and `required_runner`.

### 12.1 Merge-base checks

For a pull request, CI runs `commits`, `test-integrity`, `test-lists`, `protected-diff` and `secrets` with the default branch's settings, also when the branch removes or weakens them (R-28, **Proposed**). A failure in either run fails CI, and the stricter stage applies.

- Check out the event commit with full history. A target branch that moved after the event was written is no fault. If the checkout is not the merge of the pull request onto that branch, start a new run (`preview-names-its-base`).
- With a local runner crate, CI builds the runner at the merge base within 1800 s, unless its release build has the same sources (R-376). A failed build gives `merge-base-build` and exit 4.
- A **core path** is a `[critical]` path of `harness/policy.toml`, a pack build input such as a lockfile, or a path of the compiled minimum: the policy, gate, quality, tool and project files, workflows, `CODEOWNERS` and `.githooks/`.

Ordinary checks and tool settings have no such protection. A change to them needs no review by default: name it in the pull request and in your report. The owner decides whether it gets one.

### 12.2 Owner approval at the head commit

An approval is a code owner's review of the head commit. Comments and commit statuses do not count, and an open request for changes from an owner blocks it.

Without it, an ADR moved to Accepted fails, and the `QM-108` and `QM-40` report rows list the other changes. A project can gate those `QM-108` rows.

A review or its dismissal starts CI again only where an approval can pass a check: with a `[[deny_content]]` rule, or with a `QM-108` row that gates (**Proposed**). `[ci] rerun_on_review` sets it to always or never. With never, rerun the job by hand after an approval.

### 12.3 CI caches

Generated workflows cache only the folders of `[ci] cache_paths` (**Proposed**, R-328), under keys from `[ci] cache_key_files` (required). Only a passing push to the default branch saves a cache.

With `[ci] cache_when_changed` globs (**Proposed**, R-332), a pull request restores only when a matching path changes. Your own caches must leave out the merge-base build.
