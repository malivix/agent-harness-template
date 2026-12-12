---
name: review-change
description: Get an independent review before merge. Repeat after a fix.
---

# Review a change

1. Read the default branch in `harness/project.toml`. Check the base and head against the pull request.
2. Save the diff in a private folder. Check for missing files and private data.
3. Save the task and specification separately. Exclude your conclusions and chat history.
4. Give one fresh reviewer the worktree path, diff, task and specification.

In Claude Code, use the `reviewer` agent. In Codex, run these commands from the worktree.
Substitute the actual base and paths. Use a private output folder.

```sh
mkdir -p .harness/out
git diff origin/main...HEAD > .harness/out/pr.diff
```

Save the task and specification in `.harness/out/task.md`. Examine all inputs. Stop if any input is missing or empty.

```sh
cat .agents/agents/reviewer.md .harness/out/task.md .harness/out/pr.diff > .harness/out/review.txt &&
  codex exec --sandbox read-only --ephemeral - < .harness/out/review.txt
```

## Act on the review

1. Check each finding against the source. Match the quote to the file and line at the reviewed head.
   For deleted text, use the merge base. Correct a wrong location or mark it unverified. Keep the finding for assessment.
2. Apply GIT-10. Give evidence for disagreements. Resolve blockers before merge. The owner settles disputes about blockers.
3. Fix each major finding or link its issue. After code changes, repeat `harness verify fast`.
4. Start a new review for each new head. Use one reviewer per round.

## Reporting

Give the head commit, counts by severity and action for each blocker and major finding.
Report missing input or an incomplete review.
