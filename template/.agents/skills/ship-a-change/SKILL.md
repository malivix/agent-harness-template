---
name: ship-a-change
description: Start a change in its own worktree, commit it, open a pull request, get it reviewed and merge it. Use at the start of any task that edits files and when you are ready to hand a change over.
---

# Ship a change

1. `harness workon <type>/<name>`; the types are `branch_types` in `harness/project.toml`. Work only in the worktree path it prints, never in the main checkout. `workon` never commits, pushes or merges.
2. Commit small steps. The pre-commit hook runs `harness verify fast --staged`; fix every FAIL row. Before you hand over, committed or not, run `harness verify fast` and fix every FAIL row.
3. Push, then `gh pr create` with a body that says why, what changed, and the verify summary line.
4. Run the `review-change` skill. Fix each blocker and major finding, or answer it with evidence.
5. Find the tier of the diff (autonomy tiers in `docs/standards/agent-conduct.md`). A diff is T2 unless it touches a T3 path in `harness/policy.toml`.
6. T2: merge with `gh pr merge --squash --auto`; it lands when CI `required` is green. T3: add an entry to `docs/owner-queue.md`, leave the pull request open and work on another task. An approved plan or accepted ADR that names this step makes it T2.
7. After the merge: `harness workon --remove <type>/<name>`.

Run `harness verify full` locally only for a risky change or to debug CI. Quote result lines; never paraphrase them.

## Reporting

The branch, the pull request, its tier, the CI result, any owner-queue entry, and each step you skipped with its reason.
