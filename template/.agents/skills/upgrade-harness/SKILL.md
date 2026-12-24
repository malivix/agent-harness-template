---
name: upgrade-harness
description: Apply a newer template version and keep local edits. Use when the user asks for an upgrade of the harness.
disable-model-invocation: true
---

# Upgrade the harness

1. Compare `harness version` with the file `VERSION` in the template folder. If the program is older, ask the user to install the new one first. Then start a branch: `harness workon chore/upgrade-harness`.
2. Preview: `harness upgrade --from <template-folder> --check`. Exit code 1 means that changes are available. Read every notice and each `remove` row. When a notice names `harness/policy.toml` (a missing deny rule, the sandbox key), add it to `docs/owner-queue.md` and leave the policy as it is.
3. When a notice names old Git hooks, ask the user to run its command before your first commit. When a notice asks for a new runner pin, change only the keys that it names in a first pull request. Run no `harness sync` there: the old runner still checks that pull request. Merge it, update this branch and preview again.
4. Apply: `harness upgrade --from <template-folder>`.
5. For each `.harness-new` file, merge the new text into the local file, keep the local intent and delete the copy. The new checks run only after you merge the copies in `harness/`, and no check finds a forgotten one. Do the same for each section of `AGENTS.md` that the upgrade names.
6. Run `harness sync`, then `harness verify fast`. Fix links to removed files.
7. Deliver with `ship-a-change`. Name the old and the new version in the commit body.

## Report

Use the report lines of `AGENTS.md`. **Result** gives both versions, what is new for the project and each local edit that you kept or changed.
