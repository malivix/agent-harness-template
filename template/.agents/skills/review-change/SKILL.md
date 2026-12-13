---
name: review-change
description: Get an independent review before merge. Repeat after a fix.
---

# Review a change

1. Read the default branch in `harness/project.toml`. Compare the base and head with the pull request.
2. Set `base` and `head` to the full commit IDs. Start at the worktree root.
3. Use a separate shell for each review. Keep it open until the review ends.
   Stop on any failure. Start again if either commit changes.

## Prepare the review

1. Save the diff. Expect the path of a new private folder.

```sh
test -n "$base" && test -n "$head" &&
  test "$(git rev-parse --verify "$base^{commit}")" = "$base" &&
  test "$(git rev-parse HEAD)" = "$head" &&
  review=$(mktemp -d "${TMPDIR:-/tmp}/review.XXXXXXXX") &&
  git diff --no-ext-diff --no-textconv --no-color --ignore-submodules=none "$base...$head" -- > "$review/pr.diff" &&
  test -s "$review/pr.diff" && printf '%s\n' "$review"
```

2. Save both IDs, the task, plan and specification in `$review/task.md`. Exclude your reasoning and chat history.
3. Examine all inputs for private data and missing files. Stop for missing or empty input.
   Examine binary files and submodule changes separately. The diff can omit their contents.

## Start the review

1. Compare both IDs with the pull request again. Start one reviewer in a fresh context.
2. In Claude Code, give the `reviewer` agent the worktree path, task file and diff.
3. In Codex, run the command below. Expect findings or `No findings.`

```sh
test -n "$review" && test -n "$base" && test -n "$head" &&
  test -s .agents/agents/reviewer.md && test -s "$review/task.md" && test -s "$review/pr.diff" &&
  test "$(git rev-parse HEAD)" = "$head" &&
  git diff --no-ext-diff --no-textconv --no-color --ignore-submodules=none "$base...$head" -- > "$review/current.diff" &&
  cmp "$review/pr.diff" "$review/current.diff" &&
  cat .agents/agents/reviewer.md "$review/task.md" "$review/pr.diff" > "$review/review.txt" &&
  codex exec --sandbox read-only --ephemeral - < "$review/review.txt"
```

4. If the review is incomplete, stop delivery. Compare `HEAD` with `head` after the review. Compare both IDs with the pull request again.
   Repeat the review for any change. Use `ship-a-change` for the final comparison before merge.
5. Remove only the temporary folder for this review.

## Act on the review

1. Check each finding against the source. Match the quote to the file and line at the reviewed head.
   For deleted text, use the merge base. Correct a wrong location or mark it unverified. Keep the finding for assessment.
2. Apply GIT-10. Give evidence for disagreements. Resolve blockers before merge. The owner settles disputes about blockers.
3. Fix each major finding or link its issue. After code changes, repeat `harness verify fast`.
4. Start a new review for each new head. Use one reviewer per round.

## Reporting

Give the head commit, counts by severity and action for each blocker and major finding.
Report missing input or an incomplete review.
