---
name: upgrade-harness
description: Apply a template revision and keep local edits. Use for an upgrade request or a drift report.
disable-model-invocation: true
---

# Upgrade the harness

1. Use the start procedure in `ship-a-change`. Select the local template folder at the requested revision.
2. Use `harness upgrade --from <folder> --check`. Read the plan. Exit 1 with an upgrade notice means changes are available.
3. Read the notices even on exit 0. If the runner requests a new `runner_rev`, prepare a separate pull request first.
   Include the indicated `runner_version` change. Get owner approval for the protected change. Follow the delivery procedure for that request.
   After the merge, update the work branch from the default branch. Repeat the preview.
4. Record missing deny rules as **Proposed** in the owner queue. Keep local policy until the owner decides.
5. Examine removals and links to the affected files. Use `harness upgrade --from <folder>`. Examine the lock file and the report.
6. Compare each `.harness-new` copy with the local file. Keep the local intent. Remove the copy only after you resolve the difference.
7. Examine links in retained notes and other project files. The links check can exclude research.
   Restore missing targets from the previous revision as local files. Alternatively, update links to the template archive at a fixed revision.
8. Use `harness sync --check`. If files differ, examine the source settings before you use `harness sync`.
9. Use the delivery procedure in `ship-a-change`. Include the old and new versions in the commit body.

## Reporting

Give both versions, counts by action, decisions on local files, remaining differences, check results and tier.
