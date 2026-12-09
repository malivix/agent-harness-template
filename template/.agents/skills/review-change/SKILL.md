---
name: review-change
description: Get an independent review of a diff from the reviewer agent in a fresh context. Use before merging any pull request.
---

# Review a change

1. Read the default branch from `harness/project.toml` (`[workspace] default_branch`). Confirm the diff: `git diff origin/<default-branch>...HEAD`.
2. Save the diff to a scratch file (`git diff origin/<default-branch>...HEAD > .harness/out/pr.diff`). Claude Code: start the `reviewer` agent with that path, the worktree path and the issue or plan text, and no summary of your own, so its context stays fresh.
   Codex: `git diff origin/<default-branch>...HEAD | codex exec --sandbox read-only --ephemeral "$(cat .agents/agents/reviewer.md) Plan: <issue or plan>"`.
3. Fix each blocker and major finding, or answer it with evidence. Rerun `harness verify fast`.
4. Use one reviewer per round. After fixes, a new round reviews the new head; do not add parallel or extra reviewer agents unless a finding needs a specialist.

## Reporting

Findings per severity and what you did about each blocker and major one.
