---
name: upgrade-harness
description: Upgrade the harness files to a newer template version and settle local edits. Use when the owner names a new template version or `harness upgrade --check` reports drift.
disable-model-invocation: true
---

# Upgrade the harness

1. `harness workon chore/upgrade-harness`. Work only in the worktree it prints.
2. Run `harness upgrade --check <template-dir|git-ref>` and read the plan: `add`, `update`, `keep`, `skip-edited`, `skip-local`, `remove`, `leave-edited`.
3. Run `harness upgrade <template-dir|git-ref>`. It updates `harness/harness.lock` and writes a `.harness-new` copy next to each file you edited locally.
4. Settle each `.harness-new` file: merge the template change into the local file, keep the local intent, then delete the `.harness-new` file. Never leave one behind. When a line says `harness/policy.toml` refuses less than the template's, add the rules it names to `docs/owner-queue.md` as **Proposed**: that file is the owner's, and a rule may be missing on purpose.
5. Run `harness sync`, then `harness verify fast`. Fix every FAIL row; never weaken a check to pass (HAR-03).
6. Commit with a body that names the old and new template versions and each settled file.
7. Ship with the `ship-a-change` skill. The upgrade touches critical files such as `harness/policy.toml` and the runner pin, so it is T3 when those change: add it to `docs/owner-queue.md` and wait. An upgrade that changes no T3 path merges as T2.

## Reporting

The old and new versions, the count per plan action, each settled file and how, the verify result, and the tier.
