---
name: verify
description: Diagnose a failed, missing or inconclusive check or test.
---

# Verify a change

Run the smallest relevant test or check. Use `harness verify` with `--list` to find checks. For Rust try `harness verify test clippy`. Read the last line first.

- `error[<check>]` blocks. Read the location, reason and fix below it.
- A `warning` leaves the run unblocked.
- Treat `no result` as failure.
- For `did not run`, fix the cause and retry or report why. Without CI run the printed command.
- Install project dependencies for missing imports in a new worktree. Isolate folders, ports and data if tests fail only together.
- If the sandbox refuses a command, retry outside if allowed. If denied, report the omission and continue.

## Diagnose

1. Read the first error and its log. Repeat just that test or step. For `lint@api` use `lint`. Use `--rerun` to ignore reused passes.
2. Predict one outcome. Change one thing. Undo it if wrong. After three misses, trace the path from its start and list causes ruled out.
3. Fix the cause. To check for an older fault, repeat on a clean merge base. Report an existing failure and continue.

## Clean copy

Use after a timeout, interruption or inconsistent result. For the merge base replace `HEAD` with `"$(git merge-base <default-branch> HEAD)"`.

```sh
copy=$(mktemp -d "${TMPDIR:-/tmp}/copy.XXXXXX") && git worktree add --detach "$copy/repo" HEAD && echo "$copy/repo"
```

Install dependencies there, repeat the check, then run `git worktree remove "$copy/repo"`.
