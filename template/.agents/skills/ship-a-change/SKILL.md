---
name: ship-a-change
description: Commit, push, open or merge a pull request when ready or asked.
---

# Ship a change

1. If needed, commit only your files. Use a header like `fix: reject empty names` and explain why. With `.jj`, use `jj commit <files> -m "<message>"`. Without a remote, stop here.
2. Push your branch. With `.jj`, run `jj bookmark set <branch> -r @- && jj git push -b <branch>`.
3. Open the pull request before review. State what changed and why. Update check results and omissions as they arrive.
4. Reuse the pass on unchanged files. If still due, verify alongside any required review. After edits run `harness verify` again.
5. Do not wait for CI and do not poll it. Work on the next task separately. When CI reports or the task ends, run `gh pr checks <number>`.
   - Fix failures. Retry only proven machine faults.
   - Merge only when the configured CI job (`required` by default) passes on the current head, any required review is complete and no blocker remains. Follow project rules. Use `gh pr merge <number> --squash --match-head-commit <full commit ID>`.
   - If idle with CI running, report the request as open. Only the owner enables auto-merge where branch rules require CI.
6. After merge, clean up with `harness workon --remove <type>/<name>`.
