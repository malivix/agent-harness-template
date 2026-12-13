---
name: review-change
description: Get an independent review before merge. Repeat after a fix.
---

# Review a change

1. Read the default branch in `harness/project.toml`. Verify the pull request base and head.
2. Set `base` and `head` to their full commit IDs. Start at the worktree root.
3. Keep one shell open per review. Stop if preparation or startup fails. Restart if any input or commit changes.

## Prepare the review

1. Save the diff. Expect a private folder path. This shell ignores Git replacement objects and local grafts.
   If a shallow clone cannot confirm base ancestry, fetch more history and retry.
   For diverged branches, use a full clone.
   Stop for multiple merge bases.

```sh
harness_review_diff() {
  export GIT_NO_REPLACE_OBJECTS=1 GIT_GRAFT_FILE="$review/no-grafts" &&
    test ! -e "$GIT_GRAFT_FILE" &&
    test -n "$base" && test -n "$head" &&
    test "$(git rev-parse --verify "$base^{commit}")" = "$base" &&
    test "$(git rev-parse HEAD)" = "$head" &&
    shallow=$(git rev-parse --is-shallow-repository) || return 1
  if test "$shallow" = true; then
    git merge-base --is-ancestor "$base" "$head" || {
      result=$?
      printf '`git merge-base --is-ancestor` returned %s\n' "$result" >&2
      printf '%s\n' 'help: fetch more history and verify both commits' >&2
      return "$result"
    }
  fi
  git diff --no-ext-diff --no-textconv --no-color --ignore-submodules=none --merge-base "$base" "$head" --
}
review=$(mktemp -d "${TMPDIR:-/tmp}/review.XXXXXXXX") &&
  harness_review_diff > "$review/pr.diff" &&
  test -s "$review/pr.diff" && printf '%s\n' "$review"
```

2. Save both IDs, the task, plan and specification in `$review/task.md`. Exclude your reasoning and chat history.
3. Verify access to the files at `head`. Examine all inputs for private data. Stop for private, missing or empty inputs.
   Examine binaries and submodules separately. The diff can omit their contents.

## Start the review

1. Compare both IDs with the pull request again. Set `client` to `claude` or `codex`.
2. Compare the task with its sources and `.agents/agents/reviewer.md` with its version at `head`.
   Use one independent reviewer in a fresh context.

```sh
test -n "$review" && test -s .agents/agents/reviewer.md &&
  test -s "$review/task.md" && test -s "$review/pr.diff" &&
  harness_review_diff > "$review/current.diff" &&
  cmp "$review/pr.diff" "$review/current.diff" &&
  case "$client" in
    claude) printf '%s\n' 'Ready for Claude Code.' ;;
    codex) cat .agents/agents/reviewer.md "$review/task.md" "$review/pr.diff" > "$review/review.txt" &&
             codex exec --sandbox read-only --ephemeral - < "$review/review.txt" ;;
    *) printf '%s\n' 'Set client to claude or codex.' >&2; false ;;
  esac
```

3. In Claude Code, wait for `Ready for Claude Code.` Give `reviewer` the worktree path, task file and diff.
   Codex starts automatically. Expect findings or `No findings.`
4. Stop delivery for an incomplete review. After review, compare `HEAD` with `head` and both IDs with the pull request.
   Compare the inputs with their sources again. Use `ship-a-change` before merge for the final comparison.

## Locate a quote

1. For a disputed line, use the same shell before cleanup. Set `side=head` for additions or `side=deleted` for deletions.
2. Set `file` to the path from the root. Omit the leading dot and slash. Set `quote` to literal text from one line. Treat both as data.
3. Run this lookup from the root for a regular text file of at most 1 MiB. For a unique match on line 4, expect `line 4`.

```sh
(
  export GIT_NO_REPLACE_OBJECTS=1 GIT_GRAFT_FILE="$review/no-grafts"
  test -n "$review" && test ! -e "$GIT_GRAFT_FILE" &&
    test -n "$base" && test -n "$head" &&
    test "$(git rev-parse --verify "$base^{commit}")" = "$base" &&
    test "$(git rev-parse HEAD)" = "$head" || exit 1
  case "$side" in
    head) revision=$head ;;
    deleted) revision=$(git merge-base --all "$base" "$head") || exit 1 ;;
    *) exit 1 ;;
  esac
  case "$revision" in ''|*[!0-9a-f]*) exit 1 ;; esac
  case "/$file/" in *//*|*/./*|*/../*) exit 1 ;; esac
  case "$(git --literal-pathspecs ls-tree "$revision" -- "$file")" in
    100644\ *|100755\ *) ;;
    *) exit 1 ;;
  esac
  size=$(git cat-file -s "$revision:$file") && test "$size" -le 1048576 &&
    source=$(mktemp "$review/quote.XXXXXXXX") || exit 1
  trap 'rm -f -- "$source"' EXIT
  git cat-file blob "$revision:$file" > "$source" &&
    LC_ALL=C NEEDLE="$quote" awk '
      BEGIN { if (ENVIRON["NEEDLE"] !~ /[^[:space:]]/) exit 1 }
      index($0, ENVIRON["NEEDLE"]) { line = NR; count++ }
      END { if (count != 1) exit 1; print "line", line }
    ' "$source"
)
```

4. On failure, mark the location unverified and continue the assessment. Check the surrounding code before you correct a location.
5. Remove only this review's temporary folder after you check the findings.

## Act on the review

1. Verify each finding. Match each quote to its file and line at `head`. Use the merge base for deletions.
   Correct wrong locations or mark them unverified. Keep each finding for assessment.
2. Apply GIT-10. Support disagreements with evidence. Resolve blockers before merge. The owner settles disputes about blockers.
3. Fix each major finding or link its issue. Repeat `harness verify fast` after code changes.
4. Repeat the review for each new head.

## Reporting

Give the head ID, counts by severity and actions for blockers and major findings.
Report missing inputs or incomplete reviews.
