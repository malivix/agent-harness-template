# Adoption guide

Status: Proposed
Owner: agent
Date: 2026-12-23

This guide takes a project from nothing to a passing check, then to daily use and upgrades. To use only the instruction text, see the [text-only start](text-only-start.md). For trouble, see [section 10](#10-rare-cases-and-trouble).

## 1. What you get

| Part | Location | Who changes it |
| --- | --- | --- |
| Agent instructions | `AGENTS.md`, `CLAUDE.md` | The project. The runner generates the managed block. |
| Standards with rule IDs | `docs/standards/` | The template and packs. The project keeps local edits. |
| Skills and subagents | `.agents/`, linked from `.claude/` | The template |
| Checks, limits, tool versions | `gates.toml`, `quality.toml`, `tools.toml` in `harness/` | The project, starting from the packs |
| Project settings | `harness/project.toml` | The project. [Every key](project-settings.md) has a default. |
| Autonomy policy | `harness/policy.toml` | The owner |
| Agent settings, CODEOWNERS, CI | Files that `harness sync` writes | Nobody. Change the source settings and run `harness sync`. |

A new project gets one standard, `agent-conduct.md`. `harness upgrade --packs standards` adds the others. `harness upgrade --packs docs` adds ADR and plan templates, runbooks, `ARCHITECTURE.md`, `SECURITY.md` and `THREATS.md`.

## 2. Install the runner

Follow [Install in the README](../../README.md#install), or [install a release](../../RELEASE.md) without a compiler.
Then run `harness doctor`. If `command -v harness` differs from the path that Cargo printed, fix the order of the folders on PATH.

## 3. Start a project

1. Go to the project root, on its **default branch**. If it has a `harness/` folder, first do the check in [section 10](#10-rare-cases-and-trouble).
2. Run `init`. Without GitHub, omit `--owner`. The command finds the languages; `--packs rust,typescript` chooses them. One Git repository needs no other option.

   ```sh
   harness init --from ~/src/agent-harness-template --name my-project --owner @my-github-login
   ```

   | Project | Options to add |
   | --- | --- |
   | A folder without Git | `--layout folder --vcs none` |
   | One repository with several units | `--layout monorepo`. Check the `[[unit]]` rows in `harness/project.toml`. |
   | A folder of repositories | `--layout multi-repo`. Then run `init` in each repository. |

3. Read the report and resolve each conflict in the table below.
4. Check three values. `init` takes the current branch as the default branch, so a work branch gives CI the wrong target.
   - `[workspace] default_branch` in `harness/project.toml`
   - `[repo] default_branch` in `harness/gates.toml`
   - `[workspace] workon_setup`, the install command for each new worktree
5. Get a first result:

   ```sh
   harness tools install --tier fast
   harness verify
   ```

6. Complete the installation:

   ```sh
   harness sync
   harness sync --check
   harness tools install
   harness doctor
   harness verify
   ```

Expect `doctor: ok` and `0 failed, 0 unknown`. A skipped or deferred step is not a pass. The line `Only CI runs:` names the steps that your pull request checks.

### A project with its own files

| Existing file | What `init` does | What to check |
| --- | --- | --- |
| `CLAUDE.md` | Adds `@AGENTS.md` at the top. | Remove lines that repeat `AGENTS.md`. |
| `AGENTS.md` | Adds the managed block and missing sections. | Remove duplicate lines. |
| `.codex/config.toml` | Keeps top-level values and adds missing policy settings. | Check each reported difference. |
| `.claude/settings.json` | Keeps deny rules in `[agents] own_deny`. Replaces other permission rules from the policy. | Compare the permissions ([section 10](#10-rare-cases-and-trouble)). |
| CI workflow with the same name | Keeps it and writes a `.harness-new` copy. | Rename the original. Run `harness sync`. Compare. |
| Git hooks | Keeps them. | Do step 3 of [the owner's job](#5-the-owners-job). |

An unresolved `.harness-new` copy of a workflow fails the `generated-drift` check.

## 4. How agents work in the project

```mermaid
flowchart LR
    task[Task] --> tree[harness workon]
    tree --> edit[Test and edit]
    edit --> verify[harness verify]
    verify -->|fails| edit
    verify --> pr[Pull request]
    pr --> ci[CI: required]
    pr --> review[Independent review]
    ci -->|fails| edit
    review -->|blocker| edit
    ci --> merge[Merge]
    review --> merge
```

| Need | Command or rule |
| --- | --- |
| Start a change | `harness workon feat/<name>`. At a multi-repo root, put `<repo>` first. Without Git, work in place. |
| Check the change | `harness verify`. Its last lines give the result, the time against the 60 s target, the slowest step and what only CI runs. |
| Run some steps, also those of CI | `harness verify <step>...` |
| Doubt a reused pass | `harness verify --rerun` |
| Commit, review and merge | The skill [ship-a-change](../../template/.agents/skills/ship-a-change/SKILL.md) |
| Who decides, and which small changes need no review | [Autonomy tiers](../../template/docs/standards/agent-conduct.md#autonomy-tiers) |
| A decision for the owner | Add it to the [owner queue](../../template/docs/owner-queue.md#how-to-add-an-item) and continue other work. |
| Nothing can continue, or the spec is wrong | `harness blocked "<reason>"` |

**What protects the project.** CI and the forge settings of section 5 are the real controls. `harness sync` turns `harness/policy.toml` into local permissions, which catch mistakes only: a later flag can escape a deny rule, and a command that no deny rule names runs without a question.
The harness installs no agent hooks and no Git hooks. In a new project, Claude Code runs shell commands in its sandbox (R-384): they write only in the project and a temporary folder and cannot stop a program outside. Claude can run a command again outside it, and `gh` always runs outside. To change this, edit the `sandbox` block in `.claude/settings.json`; `harness sync` keeps your block. For a dev server on macOS, add `"network": {"allowLocalBinding": true}` to it.

**Protected settings.** CI and `harness sync` read these keys of `harness/project.toml` from the merge base (R-80):

- `[ci]`, `[harness]`, `[forge]`: all keys. CODEOWNERS uses the branch value of `[harness] crate_dir`.
- `[project] runner` and `runner_version`, `[git] hooks_path` and `hooks`, `[owner] login` and `bot_login`, `[workspace] default_branch`.
- `[agents] own_deny`. A branch can add rules.

To change one, use the [two pull requests of section 5](#5-the-owners-job). A `held:` line means that sync used the trusted value and not yours. `harness sync --check --fail-held` returns 1 for held keys and for file differences.

### jj

`harness` also works in a [jj](https://docs.jj-vcs.dev/latest/) repository that keeps `.jj` beside `.git` (R-387). It needs jj 0.48.0 or later. Run `jj git init --colocate` once in the main checkout. A task then takes these commands:

```sh
harness workon feat/<name>
harness verify
jj commit <files> -m "<message>"
jj bookmark set feat/<name> -r @- && jj git push -b feat/<name>
gh pr create --head feat/<name>
```

Put your name, your email address and these lines in your own settings (`jj config edit --user`). A commit then works without the key, and the push signs it or sends nothing. Without them, jj pushes unsigned commits and prints no warning.

```toml
[signing]
behavior = "drop"
backend = "ssh"
key = "<path of the public key>"
[revsets]
git-sign-on-push = "~signed() & mine()"
```

- **New file over 1 MiB:** jj leaves it out and only warns. `jj file track --include-ignored <file>` adds it.
- **Hooks:** jj runs none at a commit or a push. `workon` runs your own `reference-transaction` and `post-index-change` hooks.
- **Plain Git worktree** of a jj repository, as some clients make: use Git there, because jj would change the main checkout. `verify` and `doctor` warn about it.
- **Make a folder** only with `harness workon`. In a jj workspace without `.git`, `verify` reads the checkout around it.
- **Remove a folder** only with `harness workon --remove`. `jj workspace remove` also runs `git worktree prune`.
- **Stale folder:** `jj workspace update-stale` can take unsaved files out of it. `jj log -r 'divergent()' --summary` shows the change that holds them.

## 5. The owner's job

For a GitHub project, do these steps after `init`.

1. Merge the installation, or at least CODEOWNERS, into the default branch.
2. Protect the default branch: require the `required` status check, block force pushes and deletion, and allow auto-merge.
   Require a code owner review only when agents push with a separate account in `[owner] bot_login`. GitHub accepts no review by the author, so with one account nobody could merge.
3. Run `harness doctor` in each clone. If it reports `core.hooksPath`, a branch that you check out can run programs. Move your own hooks to `.git/hooks`, then run `git config --unset core.hooksPath`.
4. By default, Claude Code in auto mode [does not merge a pull request that no person approved](https://code.claude.com/docs/en/permission-modes). To allow it, add a rule to `autoMode.allow` in `~/.claude/settings.json` and keep `"$defaults"` in that list. [Project settings do not count](https://code.claude.com/docs/en/auto-mode-config).
5. Open a pull request. Check that the job name in the rule matches the workflow and that the bypass list is empty.

A rule does not prove enforcement: in one project, 3 of 5 merges bypassed it. A pull request can also change its own workflow and pass `required`; only a code owner review protects against that.

**Change a protected setting in two pull requests.**

1. Merge the change to the setting.
2. Update a branch and run `harness sync`. In a project that pins a runner commit, use [the pinned runner](#regenerate-with-the-pinned-runner).
3. Merge the generated CI, CODEOWNERS or settings files.

Between the merges, `generated-drift` can fail on new branches. To avoid this gap for CI, [stage the change](#stage-a-ci-change). After the owner merges `[ci] one_pr_changes = true` once, the setup, tool, schedule, cache, job and review-trigger keys of `[ci]` need only one pull request (R-333).

### Inspect GitHub merge settings

1. Set `repository` to `OWNER/REPO`, `branch` to the default branch and `tip` to its full commit ID.
2. Run this read-only report in the template clone. It needs Python 3.11 or later and GitHub CLI.

   ```sh
   python3 -B tools/probe_protection.py "$repository" "$branch" "$tip"
   ```

Exit 0 means that the required check, the code owner review and the dismissal of stale reviews are set. Exit 1 means that one is missing.

### Inspect a merged push

1. Also set `pr` to the pull request number, `merge` to the full merge commit ID and `suite` to the ID in the [list of rule suites](https://docs.github.com/en/rest/repos/rule-suites#list-repository-rule-suites).
2. Run the report.

   ```sh
   python3 -B tools/probe_protection.py "$repository" "$branch" "$merge" --merged "$pr" "$suite"
   ```

A pass looks like `PR 7, suite 83, push pass, ruleset 16, status rule pass`. Exit 1 means that GitHub recorded a bypass.

## 6. Learn from the records

`harness ledger list` shows failed checks and blocked work, and `harness stats` shows a scorecard. Git ignores these records, so run both where the work was done.
Never make one of these numbers a target. Before you propose a new check, confirm two independent failures with the same cause.

## 7. Upgrade a project

To let an agent do this, start the `upgrade-harness` skill.

1. Update the template clone and [install its runner](#2-install-the-runner): an older runner cannot read a newer template. In the project, run `harness workon chore/upgrade-harness`.
2. Preview with `harness upgrade --from ~/src/agent-harness-template --check`. Exit 1 can mean that an upgrade is due. Read the notices on exit 0 too.
3. If a notice names old Git hooks, the owner runs its command before the first commit. Delete the folder `.githooks` with the upgrade. A Git hook of your own that calls `harness` stops commits too, and a notice may not name it: turn that call off until step 6 is done.
4. If a notice asks for a new runner pin, merge a pull request that changes only the keys it names, without `harness sync`. Then update the branch and preview again. Merge the upgrade soon after: in between, CI can fail on the default branch and on every other pull request.
5. If an `add` row names a file that you deleted by accident, restore your copy first. An upgrade cannot recover lost edits.
6. Apply with the same command without `--check`.
7. Merge each `.harness-new` file into your edited file and delete the copy. New checks run only after you merge the copies of `gates.toml`, `quality.toml` and `tools.toml`. No check finds a forgotten copy of these three, but `harness upgrade --check` names it.
8. The upgrade replaces each section of `AGENTS.md` that you never edited, and names those that you did. Compare them with the [current ones](../../template/AGENTS.md#how-to-work). In a section that you keep, delete the template lines that link to a removed heading.
9. Run `harness sync --check` and both tiers.

The plan shows `leave-edited` or `leave-linked` for a file that the template dropped but the project keeps: you edited it, a kept document links to it, or it belongs to a dropped skill that stays for one of these reasons.

## 8. Customize

| Need | Action |
| --- | --- |
| New program step | Add a `[[fast]]` or `[[full]]` row with `parser` and `measure` in `harness/gates.toml`, and a row in `harness/quality.toml`. |
| Linux-only code | Add a `[[full]]` step with `dir` set to the unit folder and `defer_to_ci = true`. It runs only in the CI `full` job. |
| New language | [Add a pack](../packs.md#add-a-pack-later), or write `packs/<name>/pack.toml` and propose it upstream. |
| New rule | Use the next free ID in its `docs/standards/` file. Add a `Checked by` line. |
| Change a limit | Get an owner decision. Then change the check, its QM row and `harness/quality.toml` together. |
| Command rule | Add a `[[command]]` row in `harness/policy.toml`. Run `harness sync`. |
| Replace another harness | Run `init` on a branch. Move its rules to `docs/standards/` and its steps to `harness/gates.toml`. Remove it when both gates agree on one commit. |

## 9. Change the CI runner or its setup

[Reuse Rust and Go tools in CI](ci-tools.md) explains the keys.

### Stage a CI change

`[next_ci]` (R-262) keeps the default branch in sync while the runner or its setup changes. It needs the default installer, and both runners must support it.

1. In PR 1, add `[next_ci]` to `harness/project.toml` and change nothing else. Run `harness sync --check --fail-held`.
2. In PR 2, on a fresh branch, move the merged values to their sections and remove `[next_ci]`. Run `harness sync --pinned` with the target runner. Commit settings, workflows and lock.

`runner_rev`, a full lowercase commit ID, moves to `[harness]`. The optional keys move to `[ci]`: `runner_fingerprint`, `runner_archive`, `require_runner_binary`, `rust_on_runner_miss`, `setup`, `setup_fast`, `setup_full` and `tool_install`. An omitted key keeps its value.
To cancel, remove the proposal. To roll back later, stage the old values.

### Upgrade an older binary

Use this once if the installed runner rejects `[next_ci]` (R-284). Keep the runner version and the default installer. Prepare verified binaries for both revisions.

1. In PR 1, add only `[core.runner_upgrade]` to `harness/policy.toml`: `from` (the exact active commit), `runner_rev`, `runner_fingerprint`, `runner_archive` (with a different digest) and optionally `rust_on_runner_miss`. Run `harness sync --check --fail-held`.
2. In PR 2, on a fresh branch, remove that table. Put `runner_rev` in `[harness]` and the others, without `from`, in `[ci]`. Run `harness sync --pinned` with the target binary, then both tiers.

If the old runner rejects this table too, use the two pull requests of section 5.

### Regenerate with the pinned runner

`harness sync --pinned` (R-260) is for the second pull request. Use a clean, updated checkout.
It writes nothing if a setting is held, if the running build is not the trusted `runner_rev`, or if sync would keep a different file as the project's own. The build revision does not show local edits, so verify the binary separately.

### Run the required job on a separate worker

Do this only if the required job waits long after both checks.

1. Confirm that a worker has **all** the labels and a shell that supports `test "$RESULTS" = "success success"`.
2. With the two pull requests of section 5, add for example `required_runner = ["ubuntu-latest"]` under `[forge]`.

Add custom labels to the actionlint configuration.

## 10. Rare cases and trouble

| Case | Action |
| --- | --- |
| An older project keeps the template's earlier deny rules | An upgrade never changes `harness/policy.toml`. With the owner's approval, remove the template's Git denials, `skip-hooks`, `gh-owner-approval` and `harness-judges`. Keep the Git allow rule, the secret rules and your own rules, and copy the deny rules that the upgrade names. Then run `harness sync` and read the diff of `.claude/settings.json`. |
| `init` failed | Without `harness/harness.lock`, fix the cause and repeat `init`. With it, fix the reported error and run `harness sync --check` and `harness doctor`. |
| A step timed out, or its result changes | Repeat it in a [clean copy](../../template/.agents/skills/ship-a-change/SKILL.md#when-a-result-looks-wrong). |
| `py-test` passes, but `py-types` cannot import `pytest` | Install both tools in the project's `.venv`. |
| `py-test` omits a package that uses the changed code | Check `testpaths`. Run each affected test by its full ID: `.venv/bin/python -m pytest -v "$test_id"`. |
| Python passes after a restore or a rapid edit | Old bytecode can give a false pass. Set `PYTHONPYCACHEPREFIX` to a new empty folder. |
| History checks show `SKIP` | There is no merge base, or no Git. Without Git, each tier compares with its own last complete pass. |
| You want a Git hook | In `.git/hooks`, run `harness verify --staged --pre-commit`: the built-in checks and the steps with `pre_commit = true`. |
| A tracked file is missing | `git --literal-pathspecs checkout-index -- "$file"` restores the staged version. Edits that you never staged are lost. |

`harness --help` lists the commands. `harness <command> --help` gives the options.
