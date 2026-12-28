---
name: ship-a-change
description: Commit, push and merge a change. Use when the code is ready to commit, or when the user asks to ship, deliver, open a pull request or merge.
---

# Ship a change

1. **Check** once with `harness verify`. For a risky change (`AGENTS.md`, "Done means"), `review-change` does this beside the review.
2. **Commit** only your files: a header such as `fix: reject empty names`, and a body that says why. If the project keeps a changelog, add an entry. Beside a `.jj` folder: `jj commit <files> -m "<message>"`, then `jj bookmark set <branch> -r @- && jj git push -b <branch>`.
3. **Open the pull request.** Say what changed and why, what you checked and what you did not.
4. **Go on.** Start the next task in its own worktree: `harness workon <type>/<name>`. Do not wait for CI and do not poll it.
5. **Come back** when that task is done, or when CI reports: `gh pr checks <number>`.
   - Red: read the log and fix the cause. Repeat a job only when its log shows a fault of the machine.
   - Green, and no open blocker: merge as the project allows, with `gh pr merge <number> --squash --match-head-commit <full commit ID>`.
   - Still running, and nothing else to do: report the pull request as open.
   - Turn on auto-merge only when the owner asked for it.
6. **Clean up** after the merge: `harness workon --remove <type>/<name>`.

Without a remote, stop after step 2.
