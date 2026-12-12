---
name: review-change
description: Get one independent review of the current commit before a merge. Repeat the review after a fix.
---

# Review a change

1. Read the default branch in `harness/project.toml`. Compare the base and head commits with the pull request.
2. Make a private scratch folder. Save the diff there. Examine the files for private data. Identify missing files.
3. Put the task and specification in a separate file. Do not include your conclusions or chat history.
4. Start one reviewer in a fresh context. Give the reviewer the worktree path, diff, task and specification.

For Claude Code, use the `reviewer` agent. For Codex, use these commands from the worktree.
Use the actual base reference and file names in place of the examples.

```sh
mkdir -p .harness/out
git diff origin/main...HEAD > .harness/out/pr.diff
```

Use an existing private scratch folder for the redirection. Save the task and specification in task.md there.
Examine the files before this step. If an input is missing or empty, stop the review.

```sh
cat .agents/agents/reviewer.md .harness/out/task.md .harness/out/pr.diff > .harness/out/review.txt &&
  codex exec --sandbox read-only --ephemeral - < .harness/out/review.txt
```

## Act on the review

1. Compare each finding with the source. Apply GIT-10. Give evidence for any disagreement.
2. Resolve each blocker before merge. The owner resolves a dispute about a blocker.
3. Fix a major finding or link its issue. If the code changes, use `harness verify fast` again.
4. For a new head commit, start a new round. Use one reviewer per round.

## Reporting

Give the head commit and count by severity. State the action for each blocker and major finding.
Report missing input or an incomplete review.
