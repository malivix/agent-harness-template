---
name: ship-a-change
description: Commit, push, review and merge a change. Use when the code is ready to commit, or when the user asks to ship, deliver, open a pull request or merge.
---

# Ship a change

1. **Isolate.** Stay in the worktree you already have. Otherwise run `harness workon <type>/<name>` and work in the folder it prints. Without Git, work in place and do only steps 2 and 5 and the report.
2. **Check.** Run `harness verify fast`. Resolve every FAIL and UNKNOWN row (`debug-a-failure`). Add `harness verify full` when the change touches security, data formats or a public API.
3. **Commit** only your files. Write a Conventional Commits header (`fix: reject empty names`). Say why in the body. Add `Test-change: <why>` when you remove or skip a test or change an assertion. Beside a `.jj` folder: `jj commit <files> -m "<message>"`, then `jj bookmark set <branch> -r @- && jj git push -b <branch>`.
4. **Push and open a pull request** with a Conventional Commits title. With no remote, skip this step and step 6. Use this body:

   ```text
   What: one sentence
   Why: one sentence and the issue link
   Checked: the command and its result line
   Not checked: what and why
   Look here: the riskiest file and line
   ```

5. **Review** while CI runs: use `review-change`, then push its fix commits. Only a small change ([agent-conduct.md](../../../docs/standards/agent-conduct.md#autonomy-tiers)) skips this step.
6. **Merge** when the review has no open blocker. `<sha>` is the full ID of the last reviewed commit, and the head of the pull request.
   - The default branch requires the CI check and the repository allows auto-merge: `gh pr merge <number> --auto --squash --match-head-commit <sha>`. Without a required check, `--auto` merges before CI ends.
   - Otherwise: `gh pr checks <number> --watch`. If it prints "no checks reported", repeat it. When `required` has passed, run the merge command without `--auto`.
   - Before a later push: `gh pr merge <number> --disable-auto`. Then push, review the new commits and repeat this step.
   - Confirm the merge: `gh pr view <number> --json state`. When a check is red, fix it.
7. **Clean up:** `harness workon --remove <type>/<name>`.

For an owner decision, add your recommendation to `docs/owner-queue.md` and continue.

## When a result looks wrong

After a timeout, a killed run or a result that changes between runs, do not trust the folder. Commit, then make a clean copy:

```sh
copy=$(mktemp -d "${TMPDIR:-/tmp}/copy.XXXXXX") && git worktree add --detach "$copy/repo" HEAD && echo "$copy/repo"
```

In the printed folder, install the dependencies and repeat the check. Then run `git worktree remove` on it.

## Report

Use the report lines of `AGENTS.md`. Name each FAIL, UNKNOWN, SKIP and DEFER step with its reason.
