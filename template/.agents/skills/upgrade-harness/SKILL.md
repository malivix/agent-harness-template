---
name: upgrade-harness
description: Apply a template revision and keep local edits. Use for an upgrade request or a drift report.
disable-model-invocation: true
---

# Upgrade the harness

1. Use the start procedure in `ship-a-change`. Select the local template folder at the requested revision.
2. Use `harness upgrade --from <folder> --check`. Read the plan. Exit 1 with an upgrade notice means changes are available.
3. Read the notices even on exit 0. Before another upgrade, resolve existing `.harness-new` copies as in step 6.
   If the runner requests a new `runner_rev`, prepare a separate pull request first.
   Include the indicated `runner_version` change. Follow the delivery procedure for that request.
   After the merge, update the work branch from the default branch. Repeat the preview.
   For a `held:` line, check the local Git ref origin/HEAD and the merge base against the default branch on the forge.
4. Record missing deny rules as **Proposed** in the owner queue. Keep local policy. Review any retired comment workflow before removal.
5. Examine each `remove` row. Run `harness upgrade --from <folder>`. Check the lock and report.
   The project keeps `leave-edited` and `leave-linked` files. Their lock entries must be gone.
6. Compare each `.harness-new` copy with the local file. Keep the local intent. Remove the copy only after you resolve the difference.
7. Check links after the upgrade, including research that the links check excludes.
   For an earlier deletion, restore the file or link to a fixed archive revision.
8. Use `harness sync --check`. If files differ, examine the source settings before you use `harness sync`.
   After the settings merge and you sync, run `harness sync --check --fail-held`. Verify the runner revision in CI.
9. Use the delivery procedure in `ship-a-change`. Include the old and new versions in the commit body.

## Reporting

Give both versions, action counts, local decisions, remaining differences, tier and check results.
