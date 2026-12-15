---
name: ship-a-change
description: Use before the first edit and again for delivery. Select the steps for the project layout.
---

# Ship a change

## Start

1. Read `[workspace]` and `[forge]` in `harness/project.toml`. Find the tier in `harness/policy.toml`.
   Use `docs/owner-queue.md` before any T3 action. Continue independent work. Leave T4 to the owner.
2. Use the project folder for `vcs = "none"`. Do not use Git or the forge. Preserve the original inputs privately. Each tier has its own snapshot.
3. Reuse the existing worktree for this Git change. Otherwise, run `harness workon <type>/<name>`.
   At a workspace root, insert the repository name before the branch. Stay in the printed worktree.

## Check and deliver

1. Apply all matching checks below. Without Git, isolate and [record inputs](#reporting) before each run. Include indirect users of shared code.
2. Use [separate test reports](#check-test-reports) before and after each run in every language.
   After each edit, run the smallest test that can expose the defect.
   Confirm that the affected tests ran and passed in each package. Repeat all affected checks after repair.
3. Run `harness verify fast` before handover. For risky changes, CI failure or a project requirement, also run `harness verify full`.
   Examine each tier separately. Run missing checks directly. Report gaps.
4. Find `.artifacts/verify/<time>/gate.json` under `Logs:`. Match each tier and result to its run.
   Separate branch and merge-base results. With `--report-only`, cite the branch report. It has no gate record.
   Keep the separate CI merge-base gate. Its failure still fails the command.
   Treat FAIL and UNKNOWN as failures. Use `debug-a-failure`.
5. Go to step 7 without Git. For Git, stage only intended paths. Use a Conventional Commits header within the project limit.
   Explain why in the body. Add GIT-02 trailers, including `Harness-change:` for harness paths.
   Use `Test-change:` for test removal, assertion changes, skips or snapshot changes.
6. Report local results without a remote. For GitHub, push your branch. Open a pull request with GIT-07 evidence.
7. Use `review-change` for Git. Record the Git base and head commit IDs.
   Without Git, record relative paths and SHA-256 values for both input sets. Include additions and removals.
   Use a private diff without secrets or user data for independent review. Resolve each blocker. Repeat review after changes.

| Condition | Action |
| --- | --- |
| Cargo restore or link change | [Check the build](#check-restored-cargo-inputs). |
| Shared Cargo builds | If checkouts share a target or build folder, [check the build](#check-restored-cargo-inputs). |
| Python | [Verify loaded code](#check-restored-python-inputs) if workers can reuse code. Also verify after a restore, rapid edits or a native rebuild. |
| Timeout or cancellation | [Isolate outputs](#after-an-interruption) before retry. |
| Possible input change by another writer | [Repeat the check](#repeat-a-disputed-check). |

**Cargo**

1. Run `harness verify fast --all-units` when any condition applies.
   - A shared input changes in a workspace with a root package. Include the root manifest.
   - A member uses a link or has different path spellings.
   - A direct or indirect path dependency changes outside the workspace. See `exclude` in the workspace manifest.
2. Run project checks for each affected nonmember, including intermediate packages.
   After restores, link changes or shared builds, use fresh target and build folders for each affected nonmember.
   Sharing either folder counts as a shared build. Set `CARGO_TARGET_DIR` and `CARGO_BUILD_BUILD_DIR` per command. Use new folders after repair.
3. Set `manifest` to the nonmember manifest for standalone packages with cached dependencies and a lock file.
   Run `cargo test --offline --locked --manifest-path "$manifest"` in that case. Otherwise, use the documented package test command.

## Check test reports

1. Archive results before each attempt. Use an empty report folder per group.
   Verify the actual path. Private checkouts can share absolute paths.
   If other workers can still write there, isolate the environment or wait for exclusive access.
2. Collect files from only this attempt. Exclude prior files from search patterns. Timestamps cannot identify writers.
3. Match each expected test ID (full ID and package) to one result per assigned group.
   Mark missing, duplicate or skipped results unconfirmed. Keep all failures. A nonzero exit fails the check.
   Report conflicts. Repeat in isolation.

## Merge on GitHub

1. Compare the current base and head with the review. For T2, complete the merge once checks and review permit it.
   For a new base, examine the new diff and integration result.
   For a new head or diff, repeat review and checks.
2. Require success for `required` on the latest pull request CI attempt for this head. Never use an override.
   For a squash without a queue, match the fast and full checkouts to the current preview. Recheck after a base change.
   Review protected changes. Require owner review of this head for ADR acceptance or when project rules require it.
3. Use `gh pr merge <number> --match-head-commit <reviewed-sha>` for a required merge queue. Wait for the merge.
4. Skip this step with a queue. Otherwise, save the pull request title as `title`. Write the reason and final trailers in a body file.
   Combine title, blank line and body in a separate file.
   Run `harness commit-msg <file>` on that message. Require exit 0 and `commit-msg: ok`. Resolve all warnings.
   Run `gh pr merge <number> --squash --match-head-commit <reviewed-sha> --subject "$title" --body-file <body-file>`.
5. Confirm the merge commit. Remove only your clean worktree from the original checkout.
   Run `harness workon --remove <type>/<name>` or, at a workspace root, `harness workon --remove <repo> <type>/<name>`.

## Reporting

1. Give the result, tier and applicable queue ID. For Git, include branch, commits and any pull request.
   Cite the run folder. For Git commits, require matching `head` and `clean: true`.
   Separate earlier heads, local edits, staged runs and selected `steps`.
   A whole tier requires empty `steps` and `staged: false`.
2. Without Git, isolate inputs. Save paths and hashes before and after each run with its log.
   Compare both sets with the reviewed files and delivery files. Repeat review and checks for changes.
   For successful whole tiers, save and compare the snapshot too.
   Use `.harness/state/snapshot.json` for fast and `.harness/state/snapshot-full.json` for full.
   Verify excluded inputs separately. Matching hashes can miss temporary edits. Mark uncertain runs unconfirmed.
3. Quote the command and summary. Count PASS separately. The printed count includes REPORT.
   Summarize PASS and REPORT findings by step. Include available original REPORT statuses.
   Flag advisory results and failures on other sessions' paths.
   Give each FAIL, UNKNOWN, SKIP and DEFER step ID and reason.
   For missing records, state the evidence gap. Totals cannot identify steps.
4. Link the PR run and name the attempt. Update stale CI claims. Report pending checks as pending.
   Report each post-merge result and completion time. Separate default branch CI.

## Check restored Python inputs

1. Mark affected results unconfirmed. Verify each environment's source or build. Versions alone cannot identify it.
   Restores and same-size edits within one second can leave stale bytecode. Workers can retain old code.
2. Rebuild affected native extensions from verified inputs in an empty build folder. Install in private test environments.
   After installation, start new worker processes with fresh interpreters. A fork can inherit old code.
   Leave shared workers running. Use private workers for module edits too.
3. Use a fresh private bytecode cache per run. Keep project options.
   For local pytest on macOS or Linux, enter the project test folder with the correct `.venv`.
   Set `test_id` to the full ID relative to that folder.

```sh
(
  cache=$(mktemp -d "${TMPDIR:-/tmp}/pycache.XXXXXXXX") &&
    PYTHONPYCACHEPREFIX="$cache" .venv/bin/python -B -m pytest -v "$test_id"
)
```

4. Verify each worker's cache. `-E` ignores the variable. If uncertain, repeat in a fresh copy without bytecode.
   Include indirect users. Match each test ID and result to its assigned group, worker process and loaded build.
   File digests cannot identify loaded code. Repeat uncertain assignments in fresh interpreters.
   Require `<test_id> PASSED` per ID. Report missing or skipped results as unconfirmed.
5. After repair, repeat from step 1. Separate direct results. The default gate filters this variable.
   Keep disputed results unconfirmed.

## After an interruption

1. Keep logs. A surviving process can replace later output. Mark exposed results unconfirmed, including later passes.
2. Before retry, isolate the inputs, build files and reports.
   Without Git, restore verified inputs in a new folder. Use a fresh environment without the old snapshot.
   For all layouts, [repeat in isolation](#repeat-a-disputed-check).
3. Repeat the affected checks. Confirm test IDs and results. Run the required tier before handover.
   With `--step` or `--all-units`, `when_changed` can still give `SKIP`. Run missing checks directly. Report gaps.

## Repeat a disputed check

1. Keep the first report. Mark the result unconfirmed. Identify the writer.
   Clean Git states can hide temporary edits. Even a fresh build can change inputs. Stop if inputs cannot stay stable.
2. Save the original command with all options, including `--step` and `--all-units`.
   Compare available gate.json unit rows such as `PASS      quick@api:`.
   Verify grouped coverage in program logs. Report missing evidence.
3. Select the repeat procedure.

| Input | Procedure |
| --- | --- |
| Local edits | Get exclusive access. Compare intended files with an independent copy. Repeat locally. |
| `--staged` | Run `git diff --quiet --` at root. Exit 1 means the files differ. A private copy excludes local build folders. Check ignored inputs and repeat on the commit. |
| CI | Repeat affected jobs in CI. Confirm commits and attempt. |
| Local Git commit | Record both IDs before review. Compare with the review before delivery. Use the procedure below. |

**Local Git commit**

1. Start a fresh shell without Git overrides. Set `source` to a trusted full clone's absolute path. Require both local branches.
2. Set `branch` to the default branch name. Set `base` and `head` to the full default and change commit IDs.
3. Run this command. Expect exit 0 and a final absolute path ending in `/repo`.
   The local runner reads the default branch reference. Only the new copy changes.
   On failure, stop. Verify both commits and require one merge base. The temporary folder message alone proves nothing.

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
  git symbolic-ref refs/remotes/origin/HEAD "refs/remotes/origin/$branch" &&
  git switch -q --detach "$head" &&
  test "$(git rev-parse --verify HEAD)" = "$head" &&
  pwd -P
)
```

4. Enter the new `repo` folder. Restore dependencies. Isolate build outputs. Install pinned tools.
5. Repeat the original command. Investigate differences. Run required whole tiers separately.
6. Archive both results before removing the copy.

## Check restored Cargo inputs

1. Wait for the gate. Archive existing reports at unique paths.
   Keep other runs out of this checkout until you save the new report.
2. Use this command for the standard Rust pack on macOS or Linux.
   For each affected Rust unit, find its fast nextest step in `harness/gates.toml`.
   From the project root, enter the step's `dir` if specified.
   If it uses `--config-file`, set `nextest_config` to that path. Otherwise, run `unset nextest_config`.
   Set `tools` to the absolute path of the main checkout's `.harness/tools/bin`.
   Without Git, use the project's copy.
   Set `targets=with-lib` for any workspace library. Use `targets=no-lib` only without libraries.

```sh
test -n "$tools" &&
  { test "$targets" = with-lib || test "$targets" = no-lib; } &&
  fresh=$(mktemp -d "${TMPDIR:-/tmp}/harness.XXXXXXXX") &&
  fresh=$(CDPATH= cd -P -- "$fresh" && pwd -P) && (
    run_cargo_check() (
      scratch="$fresh/$1" && shift &&
      mkdir "$scratch" &&
      export TMPDIR="$scratch" TMP="$scratch" TEMP="$scratch" &&
      "$@"
    )
    set --
    if test -n "${nextest_config-}"; then set -- --config-file "$nextest_config"; fi
    export CARGO_TARGET_DIR="$fresh/target" CARGO_BUILD_BUILD_DIR="$fresh/build" &&
    run_cargo_check unit "$tools/cargo-nextest" nextest run "$@" --locked --profile default --retries 0 --no-tests=fail --workspace &&
    { test "$targets" = no-lib || run_cargo_check doc cargo test --locked --workspace --doc; } &&
    CARGO_BUILD_WARNINGS=deny run_cargo_check lint cargo clippy --locked --workspace --all-targets
  )
```

3. Require exit 0. Read the new `target/nextest/default/junit.xml` relative to the unit root.
   Match its test count to tests run in the nextest `Summary`.
   Confirm each affected pass. Report skips separately.
   For libraries, require `test result: ok` per `Doc-tests` result and a pass per expected example.
   Confirm Clippy finished without warnings.
4. Report gate and direct results separately. Old builds and shared test files can hide failures.
   Each step isolates temporary files. Tests within a step can share them. Investigate shared files even after a pass.
   Report defects and omitted commands. Stop delivery for failures, conflicts or missing evidence.
5. Archive output and new reports. Remove only this command's temporary folder.
   After repair, repeat both checks with new folders. Examine both results.
