---
name: upgrade-harness
description: Apply a template revision and keep local edits. Use for an upgrade request or a drift report.
disable-model-invocation: true
---

# Upgrade the harness

1. Use the start procedure in `ship-a-change`. Select the local template folder at the requested revision.
2. Run `harness upgrade --from <folder> --check`. Read the plan. Exit 1 with an upgrade notice means changes are available.
3. Check removals and local edits. Use the owner queue for T3 decisions. A missing deny rule can be intentional.
4. Run `harness upgrade --from <folder>`. Check the lock file and the report.
5. Compare each `.harness-new` copy with the local file. Keep the local intent. Remove the copy only after you resolve the difference.
6. Run `harness sync --check`. If files differ, check the source settings before you run `harness sync`.
7. Use the check and delivery procedure in `ship-a-change`. Include the old and new versions in the commit body.

## Reporting

Give both versions, counts by action, decisions on local files, remaining differences, check results and tier.
