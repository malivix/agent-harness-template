---
name: verify
description: Choose a check, read its result and find the cause of a failure. Use when a test or `harness verify` fails, or when a check gave no result or did not run.
---

# Verify a change

While you work, run the smallest check that can fail: one test, or steps from `harness/gates.toml`, such as `harness verify test clippy`. Before handover, run `harness verify` once.

## Read the result

The last line gives the result and names each failed check.

- **`error[<check>]`**: it blocks. The lines below say where, why and what to do.
- **`warning`**: it does not block.
- **`no result`**: it checked nothing. Treat it as failed.
- **`did not run`**: the reason follows. Fix it and repeat, or report it. Without CI, run the printed command.
- **Import error in a new worktree**: run the project's install command.
- **Passes alone, fails together**: give each test its own folder, port and data.
- **Permission denied by the sandbox**: run it outside. If that is refused, report it as not run.

`--rerun` ignores reused passes. `harness verify mutants` changes your changed lines one by one and names those that no test notices.

## Find the cause

1. Read the first error, then its log. Repeat only that check or test (for `lint@api`, use `lint`).
2. State one cause and the result you expect. Change one thing. Undo it if the result differs.
3. Fix the cause, not the check.
4. Did your change cause it? Repeat in a clean copy of the merge base. If it fails there too, report it and continue.

After three wrong causes, read the code path from its start and list what you ruled out.

## Clean copy

Use one after a timeout, a killed run or a result that changes. Install the dependencies in the printed folder, repeat the check, then run `git worktree remove` on it.

```sh
copy=$(mktemp -d "${TMPDIR:-/tmp}/copy.XXXXXX") && git worktree add --detach "$copy/repo" HEAD && echo "$copy/repo"
```

For the merge base, write `"$(git merge-base <default-branch> HEAD)"` in place of `HEAD`.
