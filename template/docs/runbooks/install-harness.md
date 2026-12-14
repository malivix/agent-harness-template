# Install the harness in a project

Status: **Proposed**
Owner: agent
Date: 2026-12-13

Install the runner, keep project files and verify the installation.

## When to use

Install once per project. If `harness/harness.lock` exists, use `upgrade-harness`.
Before you apply its preview, [check missing files](#check-missing-files).

## Before you start

Use the template clone at `~/src/agent-harness-template`.
Replace `my-login` with the owner's GitHub login. Without GitHub, omit `--owner my-login`.

Follow the [autonomy tiers](../standards/agent-conduct.md#autonomy-tiers).
Review protected files in the PR. The owner controls Git hook installation and forge settings.
Continue independent work while you wait.

| Project | Options for `harness init` |
| --- | --- |
| Folder without Git | `--layout folder --vcs none` |
| One Git repository | `--layout repo` |
| One repository with several units | `--layout monorepo` |
| Folder with several repositories | `--layout multi-repo` |

## Steps

1. Record the checks, build commands, agent instructions and their sources.
2. Start Cargo in `runner/` to use the pinned toolchain.

   ```sh
   (cd ~/src/agent-harness-template/runner && cargo install --locked --path .)
   ```

   Stop if the build fails or `command -v harness` differs from Cargo's installation path.
   Outside a project, run `harness doctor`. Confirm the version and `doctor: ok`.
3. At the project root, add the layout options to this command. Confirm the reported layout and packs.

   ```sh
   harness init --from ~/src/agent-harness-template --owner my-login
   ```

   The runner detects packs unless you specify them with an option such as `--packs rust,typescript`.
   For a workspace, run `harness workspace list`. Install in each repository without a harness.
   See [Layouts](../layouts.md) for root checks.

4. Compare the changes with your record. Check headings and agent permissions.
5. Resolve each `.harness-new` copy. Preserve local changes before you remove the copy.
6. Compare the name, description, owner and units in `harness/project.toml` with the project files.
7. For Git, confirm that `default_branch` in `harness/project.toml` and `harness/gates.toml` names the actual default branch.

   The runner uses the current branch. On a work branch, the owner can correct both files before the first merge.

8. Complete `AGENTS.md` and `ARCHITECTURE.md`. Check the layers against `harness/architecture.toml` if it exists.
9. Run `harness sync`. Check that `harness sync --check` reports `generated files up to date`.
10. Run `harness tools install`. Check that `harness doctor` ends with `doctor: ok`.

    For early feedback, run `harness tools install --tier fast`, then `harness verify fast`.
    Complete step 10 before other tiers. Until then, `doctor` can report missing tools.

11. Examine the [core instructions](#core-instructions). Run `harness check-harness`. Expect `harness: ok`.
12. Run `harness verify fast`. Expect `0 failed, 0 unknown`.
13. Run `harness verify full`. Expect `0 failed, 0 unknown`. Record failures, skips and deferred checks.

### Folder without Git

Edit in place. History checks can show `SKIP` with `no VCS`.
The owner can review the policy, gates and quality settings and run `harness trust` at a terminal.
If the settings still match, `harness verify fast` reports `policy pinned`. Without the pin, the result is advisory.

### Git repository

1. Check the hook report from `init`. If it names existing hooks, keep them and follow the integration instructions.
2. If necessary, the owner runs the printed `git config core.hooksPath` command. Check for `git hooks: on` with `harness doctor`.

   Git uses one hook folder. If another folder calls the harness, check those calls directly.
   The runner can report `git hooks: off` in this case.

3. After the default branch contains the installation, run `harness workon chore/harness-smoke`. Check the printed branch and worktree path.
4. In the new worktree, run `harness verify fast`. Check for `0 failed, 0 unknown`.
5. From the original checkout, run `harness workon --remove chore/harness-smoke`. Confirm removal with `harness workon --list`.

For GitHub, the owner applies the rulesets in `harness/project.toml` to the default branch.
Require the `required` check and code owner review.
Check that the default branch has `CODEOWNERS`.
Verify the forge rules before you rely on them. The default path checks report changes for review.

## Check

### Core instructions

| Use | Core files |
| --- | --- |
| Skills | [Ship a change](../../.agents/skills/ship-a-change/SKILL.md), [write a test](../../.agents/skills/write-test/SKILL.md), [write docs](../../.agents/skills/write-docs/SKILL.md), [debug a failure](../../.agents/skills/debug-a-failure/SKILL.md) |
| Pull requests | [Review](../../.agents/skills/review-change/SKILL.md), [address comments](../../.agents/skills/address-pr-comments/SKILL.md) |
| Harness | [Improve](../../.agents/skills/improve-harness/SKILL.md), [upgrade](../../.agents/skills/upgrade-harness/SKILL.md) |
| Project notes | [Dream](../../.agents/skills/dream/SKILL.md), [optional reader](../../.agents/skills/dream/scripts/review) |
| Agents | [Reviewer](../../.agents/agents/reviewer.md), [fresh reader](../../.agents/agents/fresh-reader.md) |
| Claude rules | [Dependencies](../../.claude/rules/dependencies.md), [docs](../../.claude/rules/docs.md), [harness](../../.claude/rules/harness.md), [tests](../../.claude/rules/tests.md) |

1. Compare each file with its source under `~/src/agent-harness-template/template`. Keep intentional local edits.
   Expect regular files with content. The links check can accept a folder at a file path.
   Check the relative links with `readlink .claude/skills` and `readlink .claude/agents`.
   Expect `../.agents/skills` and `../.agents/agents`, respectively.
2. For Git, after staging the installation, run `git ls-files --modified --others -- .agents .claude/agents .claude/skills .claude/rules`.
   Expect no core instruction or link in the output. Keep unrelated files out of the commit.
3. Run `harness upgrade --check --from ~/src/agent-harness-template` against the same template.
   Expect `upgrade: up to date` when the settings match.
   For `upgrade: no template changes due`, read the `held:` lines. Check the local Git ref origin/HEAD and the merge base.
   After the settings merge, run `harness sync`, review the diff and run `harness sync --check --fail-held`.
   For unexpected additions, [check missing files](#check-missing-files).
4. At a workspace root, run `harness verify fast --all-repos`.
   Compare the count after `workspace: PASS` with the expected checkouts.

### Check missing files

1. Examine each missing target in the preview, including `add` and `update` paths.
   Check the Git index even for a new path. Compare the old lock, planned moves, history and backups.
2. Check the template copy for a new file. Recover accidental deletions from verified project copies before the upgrade.
   Resolve intentional removals separately. Stop if you cannot verify lost edits.
3. Compare each restored file with its last verified project copy. Stop on any difference.
4. Repeat the preview. Expect no `add` row for the restored path. Review any remaining updates.
   After the upgrade, confirm that all local edits remain.

## If a step fails

| Result | Action |
| --- | --- |
| Unknown layout or pack | Correct the option and repeat the command. |
| Generated files differ | Follow the reported fix. Correct the source settings and repeat `harness sync`. |
| Missing or empty instructions | Check missing files as above. Restore lost text in empty files from a verified copy. Repeat the checks. |
| Tool installation fails | Record the error with `harness blocked "<reason>"`. Keep the tool requirement. |
| A check fails | Use `debug-a-failure`. Record the step and log path. Fix the cause. |
| Existing debt | Report findings for owner review. `harness ratchet update` can tighten existing entries only. |
| Other unresolved failure | Run `harness blocked "<reason>"`. Include the command and its result. |

## Last run

No complete installation recorded for this project.
