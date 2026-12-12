---
name: ship-a-change
description: Use before the first edit and again for delivery. Select the steps for the project layout.
---

# Ship a change

Read `[workspace]` and `[forge]` in `harness/project.toml`. Find the tier in `harness/policy.toml`.

## Start

1. If `vcs = "none"`, work in the project folder. Do not use Git or the forge.
2. For a Git project, use `harness workon <type>/<name>`. At a workspace root, add the repository name before the branch.
3. Use the worktree that the command prints. If you already have that worktree, continue there.

Without Git, each tier has its own snapshot. A successful fast check gives no result for a full check.
Examine the rows for both tiers. If a necessary check did not run, run it directly and report the gap.

## Check and deliver

1. After each edit, do the smallest test that can show the defect. Before handover, use `harness verify fast`.
2. Read the rows in the run record `.artifacts/verify/<time>/gate.json`. Use `debug-a-failure` for FAIL or UNKNOWN.
3. For Git, stage only the intended paths. Use a Conventional Commits header within the project limit. Explain why in the body.
4. Add the trailers in GIT-02. Include `Test-change:` for removed tests, changed assertions or skips. Include `Harness-change:` for harness paths.
5. Without a remote, report the local result. With GitHub, push your branch. Open a pull request with the evidence in GIT-07.
6. Use `review-change`. Resolve each blocker. Make sure that CI `required` passed on the same head commit.
7. For T3, use `docs/owner-queue.md` before the restricted action. Continue independent work. Leave T4 to the owner.
8. For T2, merge after review and CI pass. For a protected change, also wait for owner approval of the head commit.
   Complete the merge when all required decisions and checks permit it.
   Use `gh pr merge --squash --match-head-commit <reviewed-sha>`. For a required merge queue, do not use `--squash`.
   If the head changes, repeat the review and checks on the new commit.
9. After the merge, remove only your clean worktree. Use `harness workon --remove <type>/<name>` from the original checkout.
   At a workspace root, use `harness workon --remove <repo> <type>/<name>`.

An approved plan or accepted ADR covers the decision. It does not supply approval of the head commit.
A push changes the head. Finish the fixes before the owner reviews it.

## Reporting

Give the result, branch, commits, pull request, tier and queue ID if applicable.
Quote the check summary. List failures and checks that did not run. Give each reason.
