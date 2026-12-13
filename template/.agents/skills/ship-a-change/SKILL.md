---
name: ship-a-change
description: Use before the first edit and again for delivery. Select the steps for the project layout.
---

# Ship a change

Read `[workspace]` and `[forge]` in `harness/project.toml`. Find the tier in `harness/policy.toml`.

## Start

1. If `vcs = "none"`, work in the project folder. Do not use Git or the forge.
2. For a Git project, use `harness workon <type>/<name>`. At a workspace root, add the repository name before the branch.
3. Use the worktree that the command prints. If you already have that worktree, continue there.

Without Git, each tier has its own snapshot. A fast check gives no full result.

## Check and deliver

1. After each edit, run the smallest test that can expose the defect. Before handover, run `harness verify fast`.
   For Cargo, use `harness verify fast --all-units` if any condition applies.
   - A shared input changes in a workspace with a root package. This includes the root manifest.
   - A member uses a link or its path has different spellings.
   - A direct or indirect path dependency changes in a package outside the workspace. Check `exclude` in the workspace manifest.

   In the last case, also run the project checks for each affected nonmember, including intermediate packages.
   After a restore or link change, use fresh target and build folders for each affected nonmember.
   Set `CARGO_TARGET_DIR` and `CARGO_BUILD_BUILD_DIR` for that command only. Repeat with new folders after repair.
   For a standalone package with cached dependencies and a lock file, set `manifest` to the package manifest path.
   Run `cargo test --offline --locked --manifest-path "$manifest"`.
   Otherwise, use the package's documented test command.
   Confirm that the affected tests ran and passed in each package. Repeat all affected checks after repair.
   After a restore or link change, also [check the build](#check-restored-cargo-inputs).
   Run `harness verify full` for risky changes, CI failures or when the project requires it.
   Examine each tier separately. Run missing necessary checks directly. Report gaps.
2. For each gate, use the folder after `Logs:` to find `.artifacts/verify/<time>/gate.json`.
   If another writer may have changed an input, [repeat the check](#repeat-a-disputed-check).
   Match the tier and result for that pass. Separate the merge base from the branch.
   With `--report-only`, cite the branch output as a report. That pass writes no gate record.
   In CI, retain any separate merge-base gate. Its failure still fails the command.
   Treat FAIL and UNKNOWN as failures. Use `debug-a-failure`.
3. For Git, stage only the intended paths. Use a Conventional Commits header within the project limit. Explain why in the body.
4. Add the trailers in GIT-02. Include `Test-change:` for removed tests, changed assertions or skips. Include `Harness-change:` for harness paths.
5. Without a remote, report the local result. With GitHub, push your branch. Open a pull request with the evidence in GIT-07.
6. Use `review-change`. Resolve each blocker. Record the base and head commit IDs for the independent review.
7. For T3, use `docs/owner-queue.md` before the restricted action. Continue independent work. Leave T4 to the owner.

## Repeat a disputed check

Keep other writers out of the checkout during verification. Git can report a clean tree at both ends of a temporary edit.
If inputs might have changed, keep the first report. Mark the result unconfirmed.

Identify the writer first. A build step can change an input even in a fresh clone.
If you cannot keep inputs stable, report the gap. Do not claim a pass.

For a trusted Git project, use a fresh shell without Git overrides.
Set `source` to the absolute path of a full clone with both local branches.
Set `branch` to the default branch name. Set `base` and `head` to the full reviewed commit IDs.

```sh
(
  test -n "$source" && test -n "$base" && test -n "$head" &&
  git check-ref-format "refs/heads/$branch" &&
  fresh=$(mktemp -d "${TMPDIR:-/tmp}/repeat.XXXXXXXX") &&
  printf 'Temporary folder %s\n' "$fresh" >&2 &&
  git clone -q --no-local --no-checkout -- "$source" "$fresh/repo" &&
  cd "$fresh/repo" &&
  test "$(git rev-parse --is-shallow-repository)" = false &&
  test "$(git show-ref --verify --hash "refs/remotes/origin/$branch")" = "$base" &&
  test "$(git rev-parse --verify --end-of-options "$head^{commit}")" = "$head" &&
  common=$(git merge-base --all "$base" "$head") &&
  git cat-file -e "$common^{commit}" &&
  git switch -q --detach "$head" &&
  test "$(git rev-parse --verify HEAD)" = "$head" &&
  pwd -P
)
```

Stop on error. Check both branch tips and require one merge base.
On success, work in the new `repo` folder. Restore required dependencies. Keep build outputs separate. Install the pinned tools.
Repeat the entire affected tier. Confirm that the affected checks ran. Investigate any disagreement.
Archive both results before removing the temporary copy.
Without Git, secure exclusive access and verify the intended files against an independent copy before repeating the check.

## Check restored Cargo inputs

An old build can hide a failure even if all units pass. Report the gate and this check separately.

1. Wait for the gate to finish. Move any existing test report to a unique archive path.
   Keep other test runs out of this checkout until you save the new report.
2. Start at the Cargo workspace root. Use the project settings and pinned tools.
   These commands apply to the standard Rust pack on macOS and Linux.
   Set `tools` to the absolute path of the main checkout's `.harness/tools/bin`.
   Without Git, use the project's copy.
   Set `targets=with-lib` if any workspace member has a library. Set `targets=no-lib` only if none has a library.
   Run this command.

```sh
test -n "$tools" &&
  { test "$targets" = with-lib || test "$targets" = no-lib; } &&
  fresh=$(mktemp -d "${TMPDIR:-/tmp}/harness.XXXXXXXX") && (
    export CARGO_TARGET_DIR="$fresh/target" CARGO_BUILD_BUILD_DIR="$fresh/build" &&
    "$tools/cargo-nextest" nextest run --locked --profile default --retries 0 --no-tests=fail --workspace &&
    { test "$targets" = no-lib || cargo test --locked --workspace --doc; } &&
    CARGO_BUILD_WARNINGS=deny cargo clippy --locked --workspace --all-targets
  )
```

3. Require exit 0. Match the nextest `Summary` count of tests run to the new `target/nextest/default/junit.xml`.
   Confirm that each affected test passed. Report skips separately.
   For libraries, examine each `Doc-tests` result. Require `test result: ok` and a pass for each expected example.
   Confirm that Clippy finished without warnings.
4. Stop delivery on failure, conflicting results or missing evidence. Report which commands did not run.
   Archive the output and any new report. Remove only the temporary folder this command created.
5. After repair, repeat the gate and this check with new folders. Examine both results again.

## Merge on GitHub

For T2, complete the merge when the review and checks permit it.

1. Compare the current base and head with the review. If the base changed, examine the new diff and integration result.
   If the head or diff changed, repeat the review and checks.
2. Wait for the latest pull request CI attempt on this head. Make sure that `required` finished with success.
   For a protected change, also confirm owner approval of this head. Never use an override.
3. If the project requires a merge queue, use `gh pr merge <number> --match-head-commit <reviewed-sha>`. Wait for the merge.
4. Without a queue, save the pull request title in the shell variable `title`. Use the title as the squash header.
   Write the reason and final trailers in a body file.
   Combine the header, a blank line and the body in a separate file.
   Run `harness commit-msg <file>` on the complete message. Require exit code 0 and `commit-msg: ok`. Resolve all warnings.
   Use `gh pr merge <number> --squash --match-head-commit <reviewed-sha> --subject "$title" --body-file <body-file>`.
5. Confirm the merge commit. Remove only your clean worktree. Use `harness workon --remove <type>/<name>` from the original checkout.
   At a workspace root, use `harness workon --remove <repo> <type>/<name>`.

An approved plan or accepted ADR covers the decision. It does not supply approval of the head commit.
A push changes the head. Finish the fixes before the owner reviews it.

## Reporting

Give the result, branch, commits, pull request, tier and queue ID if applicable.

1. Cite the run folder name. For a Git commit, require a matching `head` and `clean: true`.
   Identify older heads, local edits, staged runs and selected `steps` separately.
   Only an empty `steps` list and `staged: false` can support a whole tier.
2. Quote the command and summary. Count PASS rows separately. The printed pass count includes REPORT.
   Summarize findings on PASS and REPORT rows by step. Include the original status in each REPORT that gives one.
   Flag advisory results and failures on other sessions’ paths.
   Name each FAIL, UNKNOWN, SKIP and DEFER by step ID and reason.
   If a record is missing, state what you cannot verify. Totals alone cannot identify steps.
3. Give the result and completion time of each check that finished after merge. Report default branch CI separately.
