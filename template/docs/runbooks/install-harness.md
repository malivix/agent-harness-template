# Install the harness in a project

Status: **Proposed**
Owner: agent
Date: 2026-12-13

Install the runner, preserve project files and test the installation.

## When to use

Use this procedure once per project. If `harness/harness.lock` exists, use the `upgrade-harness` skill.

## Before you start

The examples use a template clone at `~/src/agent-harness-template`.
Replace `my-login` with the GitHub login of the owner. Without GitHub, omit `--owner my-login`.

Follow the [autonomy tiers](../standards/agent-conduct.md#autonomy-tiers).
The owner controls protected files, Git hook settings and forge settings.
Continue independent work while you wait for a decision.

| Project | Options for `harness init` |
| --- | --- |
| Folder without Git | `--layout folder --vcs none` |
| One Git repository | `--layout repo` |
| One repository with several units | `--layout monorepo` |
| Folder with several repositories | `--layout multi-repo` |

## Steps

1. Record the current checks, build commands and agent instructions. Identify each source.
2. Start Cargo in `runner/` so rustup can find the toolchain file.

   ```sh
   (cd ~/src/agent-harness-template/runner && cargo install --locked --path .)
   ```

   Stop if the build fails. Check that `command -v harness` gives the installation path that Cargo reported.
   Resolve any difference before you continue. Run `harness doctor` outside a project. Check the runner version and `doctor: ok`.
3. At the project root, run the command below with the applicable layout options. Check the reported layout and packs.

   ```sh
   harness init --from ~/src/agent-harness-template --owner my-login
   ```

   The runner detects language packs. To select packs, add an option such as `--packs rust,typescript`.
   For a workspace, check `harness workspace list`. Repeat the procedure in each repository without a harness.
   See [Layouts](../layouts.md) for the root checks.

4. Compare the changes with your record. Check headings and agent permissions.
5. Follow the report for each `.harness-new` copy. Preserve the project changes before you remove the copy.
6. Compare the name, description, owner and units in `harness/project.toml` with the project files.
7. For Git, check `default_branch` in `harness/project.toml` and `harness/gates.toml`. Both values must name the actual default branch.

   The runner uses the current branch name. After installation on a work branch, the owner can correct both files before the first merge.

8. Complete `AGENTS.md` and `ARCHITECTURE.md`. Check the layers against `harness/architecture.toml` if it exists.
9. Run `harness sync`. Check that `harness sync --check` reports `generated files up to date`.
10. Run `harness tools install`. Check that `harness doctor` ends with `doctor: ok`.

    For an early result, run `harness tools install --tier fast`. Then run `harness verify fast`.
    Complete step 10 before you run the other tiers. The doctor command can report missing tools until then.

11. Run `harness check-harness`. Look for `harness: ok`.
12. Run `harness verify fast`. Look for `0 failed, 0 unknown` in the project summary.
13. Run `harness verify full` for the installation. Apply the same summary check. Record failures and deferred checks.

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
An owner comment with `/approve` can satisfy the runner. A separate review requirement on the forge still applies.

## Check

Run `harness upgrade --check --from ~/src/agent-harness-template` against the same template.
Expect `upgrade: up to date` in each repository.
At a workspace root, run `harness verify fast --all-repos`.
Compare the count after `workspace: PASS` with the expected checkouts.

## If a step fails

| Result | Action |
| --- | --- |
| Unknown layout or pack | Correct the option and repeat the command. |
| Generated files differ | Follow the reported fix. Correct the source settings and repeat `harness sync`. |
| Tool installation fails | Record the error with `harness blocked "<reason>"`. Keep the tool requirement. |
| A check fails | Use `debug-a-failure`. Record the step and log path. Fix the cause. |
| Existing debt | Report findings for owner review. `harness ratchet update` can tighten existing entries only. |
| Other unresolved failure | Run `harness blocked "<reason>"`. Include the command and its result. |

## Last run

No complete installation recorded for this project.
