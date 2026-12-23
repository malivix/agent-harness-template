# Adoption guide

Status: Proposed
Owner: agent
Date: 2026-12-23

Use this guide to install the harness and give an agent its first task.
The [quick start](../../README.md#quick-start) is the shortest procedure. The [design](../design.md) and the [rulings](../rulings.md) give the reasons.
To use only the instruction text, without the runner, see the [text-only start](text-only-start.md).

## Local work with existing checks

For a local folder with a good check command, first try that command alone. In a [small comparison](../research/measurement/results/2026-12-13-short-map.md) it used the fewest tokens.
If agents need a checklist, use the [ten-line example](short-agent-map.txt) in a disposable copy.

1. Find the project command. The example uses `make check`. Run it on a healthy copy.
   Match the test IDs to the affected packages. If a package is missing, run its test command too.
2. Change one expected value. The command must fail and name the test. Restore the value and see it pass.
   For shared code, repeat this for each affected package.
3. If the folder has no instructions, copy the example to `AGENTS.md`. Put your commands in it. Keep local rules and approvals.
4. **Name each rules file in line 1**, with its path from the project root, for example `Work here. Read the task, CONTRIBUTING.md and docs/notes.md.`
   Claude Code follows a rules file only when the text names it. With one of two files named, agents miss the other.
   One pointer line in a named file also works. See the [findings](../research/findings.md), rows 1 to 3.
5. Check that each client reads the file. Add a unique label to `AGENTS.md`, start the client in that folder and ask for the label without tools.
   If Claude Code misses it, add `@AGENTS.md` on its own line in `CLAUDE.md`. Start a new session and check again. Remove the label.

If `make check` says that `check` is up to date, a file with that name blocks the tests. Add [`.PHONY: check`](https://www.gnu.org/software/make/manual/html_node/Phony-Targets.html).

The example installs no checks, permissions or merge controls. For team use, follow the procedure below.

## 1. What you get

| Part | Location | Who changes it |
| --- | --- | --- |
| Agent instructions | `AGENTS.md`, `CLAUDE.md` | The project. The runner generates the managed block. |
| Standards with rule IDs | `docs/standards/` | The template and packs. The project keeps local edits. |
| Skills and subagents | `.agents/skills/`, `.agents/agents/`, linked from `.claude/` | The template |
| Instructions for specific paths | `.claude/rules/`, nested `AGENTS.md` files | The template and packs |
| Checks, measures, tool versions | `harness/gates.toml`, `harness/quality.toml`, `harness/tools.toml` | The project, starting from the packs |
| Project settings | `harness/project.toml` | The project. [Every key](project-settings.md) has a default. |
| Autonomy policy | `harness/policy.toml` | The owner (T3) |
| Agent settings, CODEOWNERS, CI | Files that `harness sync` writes | Change the source settings, then run `harness sync`. |
| Installation record | `harness/harness.lock` | `init` and `upgrade` |

The lock gives each file a class. **Template** and **pack** files start as copies. A **merged** file joins project text and supplied lines.
**Generated** files must match `harness sync`. **Local** files belong to the project, and an upgrade keeps them.

### Find a rule or measure offline

A new project gets one standard, `agent-conduct.md`, and one docs page, `docs/owner-queue.md`. Two packs add the rest:

- `harness upgrade --packs standards` adds the other standards (R-342).
- `harness upgrade --packs docs` adds the ADR and plan templates, runbooks, product pages, `ARCHITECTURE.md`, `SECURITY.md` and `THREATS.md` (R-343).
  Use a runner with R-343 or later for a project made before that change. An older runner can replace a local `SECURITY.md`.

To look up rules by ID, run the reader from a template clone (`template` is its path) in the project root.

```sh
python3 -B "$template/tools/read_standard.py" docs/standards TEST-04 QM-41
```

Give exact IDs, with suffixes such as `QM-40.approved`. Read the text around each listed line for exceptions.
Exit 1 means that an ID has no definition. Exit 0 does not prove that a check runs.

## 2. Install the runner

Follow the [quick start](../../README.md#quick-start), or [install a release](../../RELEASE.md) without a compiler.

- Start Cargo in `runner/`, so that rustup finds the [toolchain file](../../runner/rust-toolchain.toml). The `--path` option alone does not select it.
  For an old compiler, run `rustup show active-toolchain` there and check for [overrides](https://rust-lang.github.io/rustup/overrides.html).
- Compare `command -v harness` with the path that Cargo printed. If they differ, fix the order of the folders on PATH.
- Outside a project, `harness doctor` reports the version and Git. In a project, it also checks tools and hooks.
  A missing tool can block setup. If `core.hooksPath` names a tracked folder, the report gives the command that turns it off.

By default, CI clones `[harness] template_repo` and installs the runner at `[harness] runner_rev` (R-94). `init` sets both from the template clone and warns if the remote lacks the commit.
An empty revision means the tag `v<runner_version>`. With no source, the CI install step fails and gives the fix.
`verify --ci` checks the version against the trusted pin (R-81). For a [required binary](ci-tools.md#require-a-verified-runner), clear `[ci] install_harness`, which otherwise wins.

## 3. Start a project

### Check existing settings before installation

If the project already has a `harness/` folder, check its settings first. The runner keeps `gates.toml`, `quality.toml` and `tools.toml`.
It can write the lock and permissions before it reports a bad tool row (OQ-006).
Use a trusted template clone at the revision you will install, Python 3.11 or later, and macOS or Linux.

```sh
template=~/src/agent-harness-template
runner=~/.cargo/bin/harness
python3 -I -B "$template/tools/check_existing.py" --runner "$runner" --step-settings "$PWD"
```

The [check](../../tools/check_existing.py) works on private temporary copies. It runs no project command and changes nothing in the project.

| Option | What it adds |
| --- | --- |
| `--step-settings` | Compares each step with the tool pins: a missing pin, a CI-only tool without `defer_to_ci`, a `timeout_s` above 3,600 |
| `--preview-packs go,python` | Previews `init --layout folder` with these packs. Lists the files it supplies and local pins that differ. |
| `--unit-paths` | For a new monorepo: finds unit paths with spaces or tabs, which break the CI folder change (OQ-007). Check the unit count. |

Exit 0 means that no listed problem was found. Exit 1 names a file, step or unit to fix; counts start at 1. Exit 2 means that the check is incomplete: follow the help line.
The check cannot prove that the settings work together. Test the full installation in a disposable copy.

### Compare project permissions before adoption

Install in a private copy. Then compare the Claude Code settings of the original and the copy.

```sh
python3 -B "$template/tools/compare_permissions.py" "$original" "$candidate"
```

Exit 0 means that the settings match. Exit 1 lists the positions that differ: resolve team rules with the owner. Exit 2 means that no comparison was possible.
Check hooks, broad grants and local overrides separately. Repeat after sync and upgrade.

### Install the files

Run `init` at the project root. Without GitHub, omit `--owner`.

```bash
harness init --from ~/src/agent-harness-template --name myproj --owner my-login
```

`init` finds packs from files such as `Cargo.toml`, `pyproject.toml`, `package.json` and `go.mod`. To choose them, add `--packs rust,typescript`.

| Layout | Use it for | Options |
| --- | --- | --- |
| folder | A folder without Git | `--layout folder --vcs none` |
| repo | One Git repository | Default |
| monorepo | One repository with several units | `--layout monorepo`. Check the `[[unit]]` rows in `harness/project.toml`. |
| multi-repo | A folder of repositories | `--layout multi-repo` at the root. Then run `init` in each repository. |

**Check the default branch before the first merge.** `init` uses the current branch name, so a work branch gives CI the wrong target.
Look at `[workspace] default_branch` in `harness/project.toml` and `[repo] default_branch` in `harness/gates.toml`.

`init` finds `uv.lock`, `package-lock.json`, `pnpm-lock.yaml` or `yarn.lock` and writes the install command to `[workspace] workon_setup`. `harness workon` runs it in each new worktree. Check it.

Read the report and resolve conflicts (section 3.1). Then run these commands.

```bash
harness sync
harness sync --check
harness tools install
harness doctor
harness verify fast
harness verify full
```

Look for `doctor: ok` and `0 failed, 0 unknown`. Read the rows for steps that did not run. The two tiers are separate lists, so a full run does not cover each fast step.
Check that the [core instructions](../../packs/docs/project/docs/runbooks/install-harness.md#core-instructions) are in place.
If the fast timeouts add up to more than the 480 s budget, `init` warns. A step that still runs at the deadline fails.

For an early result, run `harness tools install --tier fast` and `harness verify fast`. The complete install stays necessary for `doctor` and the other tiers.
Tools go to `.harness/tools/bin/`. The first Rust build can take minutes. See [tool selection](../packs.md#tool-selection) for custom steps and linked worktrees,
and [Rust and Go tool setup](ci-tools.md) for reuse on CI workers.

### 3.1 A project with its own files

| Existing file | What `init` does | What to check |
| --- | --- | --- |
| `CLAUDE.md` | Adds `@AGENTS.md` at the top. | Remove lines that repeat `AGENTS.md`. |
| `AGENTS.md` | Adds the managed block and missing sections. Renames duplicate headings. Lists project sections under `[agents] sections`. | Remove duplicate lines. Stay within `[agents] max_lines`. |
| One file with a link under the other name | Keeps the text in `AGENTS.md`. Makes `CLAUDE.md` import it. | Check the import. |
| `.codex/config.toml` | Keeps top-level values and adds missing policy settings. | Check each reported difference. |
| `.claude/settings.json` | Keeps deny rules in `[agents] own_deny`. Replaces other permission rules from the policy. | [Compare the permissions](#compare-project-permissions-before-adoption). Check the hooks. |
| CI workflow with the same name | Keeps it and writes a `.harness-new` copy. | Rename the original. Run `harness sync`. Compare, then remove the copy. |
| Git hooks | Keeps the hooks and the Git setting. Installs none (R-370). | If `harness doctor` reports a tracked hook folder, move your hooks to `.git/hooks`. The owner runs the printed command. |

An unresolved `.harness-new` copy fails `generated-drift`.
Invalid JSON in agent settings stops `init` before it writes. After a later failure, look for `harness/harness.lock`:
without it, fix the cause and repeat `init`. With it, fix the reported hook or tool error and run `harness sync --check` and `harness doctor`.

### 3.2 Python tools

**If `py-test` passes but `py-types` cannot import `pytest`**, the two tools run in different environments. The fallback tools each have their own.

1. Install the project's test and type tools together in its own environment, with the project's setup command.
   Use `uv sync --locked` only if the lock has both tools in the default groups. First check the [target environment](https://docs.astral.sh/uv/concepts/projects/config/#project-environment-path): sync can remove packages.
2. Confirm that `.venv` has both mypy and pytest. Keep it out of Git.
3. Run `harness verify fast`. Both steps must run and pass.

#### Tests for a shared Python change

`py-test` can pass while pytest omits a package that uses the changed code. Two packages can also have tests with the same name.

1. List the affected packages, indirect users included. Compare the expected test IDs, with file paths, with the results of this run.
2. For a missing result, use the package's test command. For pytest in a local `.venv`, set `test_id` to the full ID, for example `consumer/test_consumer.py::test_quantity`. Start in the folder where the project runs pytest.

```sh
.venv/bin/python -m pytest -v "$test_id"
```

3. Only `PASSED` confirms a pass. Report each missing or skipped test.
4. Check `testpaths`. After the repair, repeat the affected tests and `harness verify fast`.

After a restore, a rapid edit or a native rebuild, old bytecode or an old worker can give a false pass.
Set `PYTHONPYCACHEPREFIX` to a new empty folder, and match each result to the build in memory.

### 3.3 Verification history

**With Git**, local verification compares with the merge base of `origin/HEAD`, or of the default branch in the settings.
If there is no merge base, the run is a first run: it compares with an empty tree, and history checks show `SKIP` with a reason.
A local run reuses the pass of a step whose inputs are the same, and says so. Use `--rerun` when you doubt a result.

**Without Git**, edit in place. Each tier compares files with its own last successful complete run. A failed run or a run with `--step` leaves that snapshot in place.
Checks that need history are skipped or deferred, which is not a pass. See [layouts](../../packs/docs/project/docs/layouts.md) for workspaces.

## 4. How agents work in the project

1. Read the root and nearest `AGENTS.md` and the active plan or issue.
2. Reuse the worktree for this change, or run `harness workon feat/<name>` (at a multi-repo root, `harness workon <repo> feat/<name>`). Without Git, work in place.
3. For a bug or behavior change, reproduce the failure. If a test already fails for the right reason, fix the code. For a missing input, prefer a row in an existing case table.
4. Repeat the focused check and a nearby valid case. For a refactor, compare existing results. For prose, check the text and links.
5. For a failed step, run `harness verify <tier> --step <id>`. Run `harness verify fast` before handover. If no unit changed, `--all-units` repeats the step for each.
   After a timeout, repeat it in a [clean copy](../../template/.agents/skills/ship-a-change/SKILL.md#when-a-result-looks-wrong).
6. Commit with a Conventional Commits header. If `[commits] harness_change_globs` lists paths, a commit that changes one needs a `Harness-change:` trailer. A new project lists none (R-344).
7. Push the branch and open a pull request. Use `review-change` for an independent review.
8. Merge when CI `required` passes and the review has no open blocker.

The harness installs no Git hooks. A hook of your own in `.git/hooks` can run `harness verify fast --staged --pre-commit`: only the built-in checks and the format step (R-336, R-345).
Tests and lint run in `harness verify fast` and CI.
An upgraded project adds `pre_commit = true` to its format step in `harness/gates.toml`.

| Tier | Examples | Who acts |
| --- | --- | --- |
| T0 | Read files, run tests, use scratch files | Agent |
| T1 | Edit, branch, commit | Agent |
| T2 | Push own branch, open a pull request, merge after checks and review | Agent |
| T3 | Change a threshold, approve a new dependency, accept an architecture decision record (ADR) | Owner, in one group of decisions |
| T4 | Publish, tag, release, change forge settings, handle secrets or money | Owner only |

An agent never approves a pull request. For a new T3 decision, it adds an item to the [owner queue](../../template/docs/owner-queue.md#how-to-add-an-item) with the choice, the cost and what it blocks, and continues other work.
Check the queue on other active branches too. When pending decisions block all work, `harness owner-queue ask` prepares one question.
If no person can answer, record the stop with `harness blocked "<reason>"`.

**Local permissions.** The harness installs no agent hooks and keeps the project's own (R-92, R-93). `harness sync` turns `harness/policy.toml` into settings for each agent.
The template sets `unmatched = "allow"`: a command that no deny rule names runs without a question. Deny rules match the first words of a command, so a later flag or a wrapper can escape them.

A new project runs the shell commands of Claude Code in its sandbox (R-384): they write only in the project and a temporary folder, and cannot stop a program outside. Claude can run a command again outside it, and `gh` always runs outside. To change this, edit the `sandbox` block in `.claude/settings.json`; `harness sync` keeps your block. For a dev server on macOS, add `"network": {"allowLocalBinding": true}` to it.

An upgrade keeps the project's policy. Before the owner switches from `"ask"` to `"allow"`, copy the missing deny rules that the upgrade report lists.

**CI and review.** Local permissions and the ledger catch mistakes, but a local writer can bypass them. The real controls are CI and the forge settings in section 5.

- With an installed runner, CI uses the pinned binary and the default branch's definitions of the core checks (R-28).
- With a local runner crate, CI also builds the runner at the merge base for `commits`, `test-integrity` and `protected-diff`, unless its release build has the same sources (R-376). Review changes to the runner itself.
- The protected path check reads the policy at the merge base and reports changes for review.

**Settings that control CI.** `harness sync` reads these settings from the merge base (R-80).

| Section of `harness/project.toml` | Settings |
| --- | --- |
| `[ci]`, `[harness]`, `[forge]` | All keys. CODEOWNERS uses the branch value of `[harness] crate_dir`. |
| `[project]` | `runner`, `runner_version` |
| `[git]` | `hooks_path`, `hooks` |
| `[owner]` | `login`, `bot_login` |
| `[workspace]` | `default_branch` |
| `[agents]` | `own_deny`. A branch can add rules. |

A `held:` line means that sync used the trusted value and not yours. After the merge, update the branch and run `harness sync` again.
`harness sync --check --fail-held` returns 1 for held keys or file differences. Plain `--check` returns 1 for file differences only. Neither fetches remote changes.

**One pull request for CI setup (R-333).** The owner merges `[ci] one_pr_changes = true` once. After that, a branch's setup, tool, schedule, cache, job and review-trigger keys change the workflow in the same pull request.
The runner install and pin keys, `rust_toolchain` and the switch itself stay held.

### Stage a CI change

Use `[next_ci]` (R-262) to change the runner or its setup while the default branch stays in sync. It needs the default installer, and both runners must support it.
For an older runner, see [below](#upgrade-an-older-binary). For a version change, use the [two pull requests of section 5](#5-the-owners-job).

| PR | Change in `harness/project.toml` | Check |
| --- | --- | --- |
| 1 | Add `[next_ci]`. Leave active settings and workflows unchanged. | Review each value. Run `harness sync --check --fail-held`. |
| 2 | On a fresh branch, move the merged values to their sections. Remove `[next_ci]`. | Run [`harness sync --pinned`](#regenerate-with-the-pinned-runner) with the target runner. Commit settings, workflows and lock together. |

`runner_rev`, a full lowercase commit ID, moves to `[harness]`. The optional keys move to `[ci]`; omit a key to keep its value.

| Key | Value |
| --- | --- |
| `runner_fingerprint` | A new [fingerprint](ci-tools.md) when a pinned binary changes revision |
| `runner_archive` | The archive pin for that binary |
| `require_runner_binary` | Keep both binaries available until queued jobs finish. |
| `rust_on_runner_miss` | [Delay Rust setup](ci-tools.md#delay-rust-setup) if both runners support it. |
| `setup` | The complete ordered list of shared commands |
| `setup_fast`, `setup_full` | Extra commands for [one job](ci-tools.md#select-setup-and-tools-by-job) |
| `tool_install` | `"shared"`, or `"tier"` for [tier selection](../packs.md#tool-selection) |

Each PR needs green CI and an independent review. To cancel before activation, remove the proposal. To roll back after it, stage the old values.

### Upgrade an older binary

Use this once if the installed runner rejects `[next_ci]` (R-284). Keep the same runner version and the default installer. Prepare [verified binaries](ci-tools.md#reuse-the-installed-runner) for both revisions.

1. In PR 1, add only `[core.runner_upgrade]` to `harness/policy.toml`. The old runner ignores it. Check `harness sync --check --fail-held` and `harness verify fast`.
2. After the merge, start a fresh branch. Remove that table and apply its values to `harness/project.toml`.
3. With the target binary, run `harness sync --pinned`. Check the workflows, the lock and both tiers. Commit all changes together in PR 2.

| Policy field | Value | PR 2 destination |
| --- | --- | --- |
| `from` | Exact active runner commit | Remove |
| `runner_rev` | Full lowercase target commit | `[harness]` |
| `runner_fingerprint` | New binary fingerprint | `[ci]` |
| `runner_archive` | New archive pin with a different digest | `[ci]` |
| `rust_on_runner_miss` | Optional boolean | `[ci]` |

Do not mix the two proposal formats. If the old runner rejects the policy table, use the [two pull requests of section 5](#5-the-owners-job).

### Regenerate with the pinned runner

`harness sync --pinned` (R-260) is for the second PR of a project that pins a runner commit. Use a clean, updated checkout with one writer. It fetches and installs nothing.

It stops before writing if a setting is held, if the running build is not the trusted `runner_rev`, or if sync would keep a different file as the project's own.
Otherwise it writes the files and runs the equivalent of `sync --check --fail-held`. After a write error, inspect the diff before a retry.
The build revision does not show local edits, so verify the binary separately.

### Run the required job on a separate worker

First measure the wait between the end of both checks and the start of the required job. Only a long wait justifies this.

1. Use a runner of version 0.2.0 or later. Confirm that a worker has **all** the labels and a shell that supports `test "$RESULTS" = "success success"`.
2. With the two pull requests of section 5, add for example `required_runner = ["ubuntu-latest"]` under `[forge]`. Add custom labels to the actionlint configuration.
3. After sync, only the required job's `runs-on` line may change in CI.

To go back, remove the key in the same way. Keep that worker until the rollback is merged.

### Report one Git check

To summarize one saved run, give the [reader](../../tools/report_gate.py) the tier, the full commit ID and the run folder that `verify` printed.

```sh
python3 -B "$template/tools/report_gate.py" fast "$(git rev-parse HEAD)" "$run_folder"
```

It prints the gate exit and counts PASS and REPORT separately. Exit 1 calls for inspection. Exit 2 means that it could not use the record.
It cannot authenticate a record or prove CI coverage.

## 5. The owner's job

For a GitHub project, do these steps after `init`.

1. Put the installation, or at least CODEOWNERS, on the default branch. The runner needs a code owner for each path before it counts an approval (R-29).
2. Protect the default branch. Require the `required` status check. Block force pushes and deletion. Allow auto-merge.
   Do not require a code owner review while agents push with your account: GitHub accepts no review by the author, so nobody could merge. With a separate account in `[owner] bot_login`, you can require it.
3. Run `harness doctor` in each clone that an earlier version set up. If it reports `core.hooksPath`, turn the tracked Git hooks off (R-370):

```bash
git config --unset core.hooksPath
```

4. To let Claude Code merge on its own in auto mode, add a rule to `autoMode.allow` in your user settings (`~/.claude/settings.json`) and keep `"$defaults"` in that list. By default, auto mode [blocks the merge of a pull request that no person approved](https://code.claude.com/docs/en/permission-modes). It [reads no `autoMode` from project settings](https://code.claude.com/docs/en/auto-mode-config).

Then open a pull request and check on GitHub that:

- the job name in the rule matches the workflow. GitHub can [accept a skipped job](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/control-jobs-with-conditions);
- a missing review stops the merge, if you require one;
- the bypass list is empty. A rule does not prove enforcement: in one project, 3 of 5 merges bypassed it. The [rule suites](https://docs.github.com/en/rest/repos/rule-suites#list-repository-rule-suites) show each bypass.

A pull request can change its own workflow and pass `required` without `protected-diff`. A code owner review protects against this, but only with a separate account for the agents.
 This template repository requires only the `required` check (R-88).
For an accepted ADR, or with strict path checks, a code owner must review the current head. The runner ignores comments and statuses.

**Changes to settings in section 4.** Use two pull requests.

1. Review and merge the change to the trusted setting.
2. Update the branch. [Use the pinned runner](#regenerate-with-the-pinned-runner), or run `harness sync` in an unpinned project.
3. Review and merge the generated CI, CODEOWNERS or hook changes.

Between the merges, `generated-drift` can fail on new branches. To avoid this gap, [stage the change](#stage-a-ci-change).

**Adopt the current policy defaults in an older project.** Keep project rules unless you want the new defaults.

1. Compare the policy with the new template. Keep custom restrictions and secret rules. Remove the template's Git denials, `skip-hooks`, `gh-owner-approval` and `harness-judges`. Keep the Git allow rule.
2. Copy the report rows `QM-108.unapproved` and `QM-108.core` from the core pack. Keep `QM-108` as a gate.
3. When the new settings are active, remove the old generated owner-approval workflow.
4. Run `harness sync`. Check the permissions, workflow and CODEOWNERS diff before the merge.

**Other decisions.** Answer pending T3 items together. Accept or reject plans and ADRs. Only you do T4 actions.

**Without Git**, review the policy, gates and quality files. The result is advisory: the checks that need history report `SKIP`.

## 6. The harness improves itself

```bash
harness ledger list
harness stats
```

The runner appends verification results and blocked work to `.harness/ledger/`, one JSON object per line. `harness ledger add` accepts notes only.
Git ignores the ledger, so run the analysis where the records are. An empty result in CI says nothing about local failures.

- Confirm that two failures of one class and step are independent before you propose a rule, gate or fix.
- Give each new check a planted fault and the closest valid input. Start it as a report. Keep one harness change open at a time.
- A runner change belongs in the template repository.
- `harness stats` shows the scorecard. Read the numbers in pairs, compare them with last month, and never make one a gate or a target:

  | Number | It gets better when | What it can hide |
  | --- | --- | --- |
  | Merged changes per day | work lands in small steps | more fixes after the merge |
  | Wait for `verify fast` | checks get faster | a removed test |
  | Fixed within 7 days of the merge | a change is right the first time | a fix named `feat` |
  | Owner items and blocked reports | agents decide alone | a question that nobody asked |
  | Failures by step | the top cause goes away | nothing: fix the first entry |

## 7. Upgrade a project

1. Read the plan: `harness upgrade --from ~/src/agent-harness-template --check`. Exit 1 can mean that an upgrade is due. Read the notices on exit 0 too.
   For `pending-copy`, review the existing `.harness-new` file and move it aside.
2. If the runner asks for a new pin, merge that change first. Update the branch and repeat the preview.
3. Find each missing target, `add` and `update` paths included. A file that you deleted by accident can show as an `add` row.
   Restore it from the last verified project copy; an upgrade cannot recover lost edits. Without a verified copy, stop and report the gap.
4. Apply the plan with the same command without `--check`. Confirm that local edits are still there.
5. Read the `held:` lines. Check the runner revision in CI after the merge.
6. Compare the project's `How to work` section with the [current map](../../template/AGENTS.md#how-to-work). Upgrade keeps the project text outside the managed block. Keep stricter local rules.
7. Use the `upgrade-harness` skill for differences. Run `harness sync --check` and both tiers.

### Recover a missing working copy from the Git index

Use this for one missing regular file, with no other writer in the checkout. Set `file` to its path and stop on any error.
For a staged deletion or an empty file, use an earlier revision or a backup.

```bash
git --literal-pathspecs ls-files --deleted -- "$file"
git --literal-pathspecs ls-files --stage -- "$file"
git --literal-pathspecs checkout-index -- "$file"
git --literal-pathspecs ls-files --stage -- "$file"
ls -ld -- "$file"
```

The first command must print only that path. The two `--stage` lines must be equal, with stage `0` and mode `100644` or `100755`.
The last line must start with `-`, with `x` as its fourth character only for `100755`. Never force the copy.
Then compare the file with the version you expect. An edit that you never staged is lost.

### Review the upgrade results

- The runner updates unchanged template files and keeps local files. For a file you edited, it writes `<file>.harness-new`. Merge it, then remove the copy.
- If the template drops a file, the project keeps it when you edited it (`leave-edited`) or when a kept document links to it (`leave-linked`). Other unchanged copies are removed.
- Migrations in `migrations/<version>.toml` can rename files or move keys. They cannot leave the project folder.
- For a generated workflow that you edited, the runner writes its copy beside it (R-82).
- An upgrade checks every path before its first change. It stops at a linked lock, or at a folder link that leaves the project or enters a Git folder. It keeps a linked generated file and writes a `.harness-new` copy beside it. `harness upgrade --check` reports the same.
- Check links in local notes, which the normal links check can leave out.

## 8. Customize

| Need | Action |
| --- | --- |
| New program step | Add a `[[fast]]` or `[[full]]` row in `harness/gates.toml` with `parser` and `measure`. Add a row in `harness/quality.toml`. Parsers include `exit-code`, `junit`, `sarif`, `lines` and `test-output`. |
| Linux-only code | Add a `[[full]]` step with `dir` set to the unit folder and `defer_to_ci = true`. It runs only in the CI `full` job, also for people on Linux. A `{packages}` step still runs that unit locally. |
| Add a pack | `harness upgrade --from <template> --packs python`. See [packs.md](../packs.md#add-a-pack-later). |
| New language | Write `packs/<name>/pack.toml` as in [packs.md](../packs.md). Propose it upstream. |
| New rule | Use the next free ID in its `docs/standards/` file. Add a `Checked by` line. |
| Change a limit | Get an owner decision (T3). Then change the check or tool setting, its QM row and `harness/quality.toml` together. |
| Add a command rule | Add a `[[command]]` row with `match` and `not_match` examples in `harness/policy.toml`. Run `harness sync`. |

## 9. Move an existing harness to this template

1. Run `harness init` on a branch with the packs you need. Check both default branch settings.
2. Move local rules into `docs/standards/` with their IDs, and local steps into `harness/gates.toml`.
3. Compare `harness verify fast` with the old gate on the same commit until the rows agree.
4. Remove the old harness in one pull request.

## 10. Commands

The README lists the [everyday commands](../../README.md#everyday-commands). `harness --help` lists all of them, and `harness <command> --help` gives the options.
`harness check <id>` runs one built-in check.
