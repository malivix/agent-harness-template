---
name: ship-a-change
description: Commit, review or deliver a change. Resolve disputed checks and interrupted runs.
---

# Ship a change

## Start

1. Check `[workspace]` and `[forge]` in `harness/project.toml` and the tier in `harness/policy.toml`.
   Queue T3 in `docs/owner-queue.md`. Continue independent work until the owner decides. Only the owner acts at T4.
2. Stay in the project folder for `vcs = "none"`. Keep original inputs private. Use neither Git nor the forge.
3. Reuse the existing worktree for this Git change. Otherwise, run `harness workon <type>/<name>`.
   At workspace roots, insert the repository name before the branch. Stay in the printed worktree.

## Check and deliver

**Apply every matching row.**

| Condition | Action |
| --- | --- |
| Cargo restore or link change | [Check the build](#check-restored-cargo-inputs). |
| Cargo | [Select units](#cargo-checks) before testing. If checkouts share a target or build folder, [check the build](#check-restored-cargo-inputs). |
| Python | [Verify loaded code](#check-restored-python-inputs) if workers can reuse code. Also verify after a restore, rapid edits or a native rebuild. |
| Timeout or cancellation | [Isolate outputs](#after-an-interruption) before retry. |
| Another writer might change inputs | [Repeat the check](#repeat-a-disputed-check). |

1. Use [separate test reports](#check-test-reports) for every language and attempt.
   Without Git, isolate and [record inputs](#reporting) before each run.
2. Run the smallest test that exposes the defect. After repair, repeat all affected checks.
   Confirm passes in each package, including indirect users of shared code.

**Commit and review**

1. Git only. Run `harness verify fast` before committing. Then stage only intended paths. Use a Conventional Commits header within the project limit.
   Explain why in the body. Include the rejected option. Add GIT-02 trailers. Then commit.
   - `Harness-change:` for paths in `[commits] harness_change_globs` of `harness/project.toml`, if it lists any.
   - `Test-change:` for test removals, skips, assertion or snapshot changes.
   - `Fails-first:` for bug fixes, including reused tests. Give the command and failing line.
   - `No-test:` for `code_globs` changes without test edits in that unit. Explain why and cite coverage.
2. Check the clean final commit when using Git. If unrelated edits remain, [use a fresh clone](#repeat-a-disputed-check).
   Reuse a passing whole tier only for that commit with unchanged inputs and undisputed evidence.
   The pre-commit hook's run (`--pre-commit`) is partial, never a whole tier.
   Before handover, run missing tiers. All layouts require `harness verify fast`.
   Add `harness verify full` for risk, CI failure or project requirements.
   Run missing checks directly. Report gaps.
3. Match each tier to `.artifacts/verify/<time>/gate.json` under `Logs:`.
   Separate branch and merge-base results. With `--report-only`, cite the branch report. It has no gate record.
   A failed CI merge-base gate still fails the command. Treat FAIL and UNKNOWN as failures. Use `debug-a-failure`.
4. Report locally without a remote. Use `review-change` for local Git too.
   Substitute local base and head refs for each pull request comparison. Stop if either ID changes.
   On GitHub, push your branch and open a pull request (PR) with GIT-07 evidence. Use `review-change` for the PR.
5. Record base and head commit IDs for Git.
   Without Git, record relative paths and SHA-256 for both input sets, including additions and removals.
   Provide a private diff without secrets or user data for independent review. Resolve blockers. Repeat review after changes.

## Check test reports

1. Archive results before each attempt. Use an empty report folder per group.
   Check absolute paths across checkouts. If other workers can still write there, isolate or wait for exclusive access.
2. Collect files from only this attempt. Exclude prior files from searches. Timestamps cannot identify writers.
3. Match each expected test ID (full ID and package) to one result per assigned group.
   Mark missing, duplicate or skipped results unconfirmed. Keep all failures. A nonzero exit fails the check.
   Report conflicts. Repeat in isolation.

## Merge on GitHub

1. Compare base and head with the review. For a new base, check the new diff and integration result.
   Repeat review and checks for a changed head or diff.
2. Require independent review with no blocker and green `required` on the latest PR CI attempt for this head.
   Never override. Review protected changes. Require owner review of this head for ADR acceptance or when project rules require it.
3. Merge when eligible at T2. For a required merge queue, run `gh pr merge <number> --match-head-commit <reviewed-sha>`.
   Wait for merge. Skip step 4.
   While CI or a long check runs, continue independent work. Use the forge or client watch command once.
4. Prepare the direct squash. You can compare both CI checkouts with the current preview.
   Save the PR title as `title`. Put the reason and final trailers in a body file.
   Combine title, blank line and body in a separate file. Run `harness commit-msg <file>` on it.
   Require exit 0 and `commit-msg: ok`. Resolve all warnings.
   Run `gh pr merge <number> --squash --match-head-commit <reviewed-sha> --subject "$title" --body-file <body-file>`.
5. Confirm the merge commit. From the original checkout, remove only a clean worktree you created for this change.
   Run `harness workon --remove <type>/<name>` or, at workspace root, `harness workon --remove <repo> <type>/<name>`.

## Reporting

1. Lead with result, tier and applicable queue ID. Cite the run folder.
   For Git, give branch, commits and any PR. Require matching `head` and `clean: true` for commit results.
   Separate earlier heads, local edits, staged runs and selected `steps`.
   Whole tiers require empty `steps`, no `skip` or `shard`, and `staged: false`.
2. Isolate inputs. Without Git, save paths and hashes before and after each run with its log.
   Compare both sets with reviewed and delivered files. Repeat review and checks for changes.
   Save and compare each successful whole tier's snapshot. Use `.harness/state/snapshot.json` for fast and `.harness/state/snapshot-full.json` for full.
   Check excluded inputs separately. Hashes can miss temporary edits. Mark uncertain runs unconfirmed.
3. Quote command and summary. Count PASS separately. Printed totals include REPORT.
   Give findings by step for PASS and REPORT. Include available original REPORT statuses.
   Flag advisory results and failures on other sessions' paths.
   Give each FAIL, UNKNOWN, SKIP and DEFER step ID and reason. State missing evidence. Totals cannot identify steps.
4. Link the GitHub PR run and name the attempt if applicable. Correct stale claims. Mark pending checks.
   Give each post-merge result and completion time. Separate default branch CI.

## Cargo checks

1. Run `harness verify fast --all-units` for any of these changes.
   - Shared input, including the root manifest, in a workspace with a root package.
   - A member uses a link or multiple path spellings.
   - A direct or indirect path dependency changes outside the workspace. Check `exclude` in the workspace manifest.
2. Check every affected nonmember, including intermediate packages.
   After restores, link changes or shared builds, use fresh target and build folders for each affected nonmember.
   Set `CARGO_TARGET_DIR` and `CARGO_BUILD_BUILD_DIR` per command. Use new folders after repair.
3. Set `manifest` to the manifest path for standalone nonmembers with cached dependencies and a lockfile.
   Run `cargo test --offline --locked --manifest-path "$manifest"`. Otherwise use the documented package test.

## Check restored Python inputs

1. Mark affected results unconfirmed. Verify each environment's source or build. Versions and files cannot identify loaded code.
   Restores and same-size edits within one second can leave stale bytecode.
2. Rebuild affected native extensions from verified inputs in an empty folder. Install privately.
   Then start new worker processes with fresh interpreters. A fork can inherit old code.
   Leave shared workers running. Use private workers even for module edits.
3. Keep project options. Use a fresh private bytecode cache per run.
   For local pytest on macOS or Linux, enter the test folder with the correct `.venv`.
   Set `test_id` to the full folder-relative ID.

```sh
(
  cache=$(mktemp -d "${TMPDIR:-/tmp}/pycache.XXXXXXXX") &&
    PYTHONPYCACHEPREFIX="$cache" .venv/bin/python -B -m pytest -v "$test_id"
)
```

4. Check each worker's cache. `-E` ignores the variable. If uncertain, retry in a fresh copy without bytecode.
   Match each test ID and result to its assigned group, worker process and loaded build. Include indirect users.
   Retry uncertain assignments in fresh interpreters. Require `<test_id> PASSED` per ID.
   Mark missing, skipped or disputed results unconfirmed.
5. Separate direct results. After repair, repeat from step 1. The default gate filters the cache variable.

## After an interruption

1. Keep logs. Surviving writers can replace output. Mark exposed results unconfirmed, including later passes.
2. Use a fresh environment to isolate the inputs, build files and reports before retry.
   Without Git, restore verified inputs in a fresh folder and environment without the old snapshot.
   For all layouts, [repeat in isolation](#repeat-a-disputed-check).
3. Repeat the affected checks. Confirm test IDs and results. Run the required tier before handover.
   With `--step` or `--all-units`, `when_changed` can still cause `SKIP`. Run missing checks directly. Report gaps.

## Repeat a disputed check

1. Keep the report. Mark results unconfirmed. Identify the writer.
   Clean Git states can hide temporary edits. Builds can change inputs. Stop for unstable inputs.
2. Save the original command with all options, including `--step` and `--all-units`.
   Compare gate.json unit rows such as `PASS      quick@api:`.
   Verify grouped coverage in program logs. Report missing evidence.
3. Repeat by input.

| Input | Procedure |
| --- | --- |
| Local edits | Get exclusive access. Compare intended files with an independent copy. Repeat locally. |
| `--staged` | At root, run `git diff --quiet --`. Exit 1 indicates differences. Private copies exclude local builds. Check ignored inputs. Repeat on the commit. |
| CI | Repeat affected CI jobs. Confirm commits and attempt. |
| Local Git commit | Record both IDs before review. Compare with the review before delivery. Continue below. |

**Local Git commit**

1. Start a fresh shell without Git overrides. Set `source` to a trusted full clone's absolute path. Require both local branches.
2. Set `branch` to the default branch name. Use full commit IDs for `base` (default) and `head` (change).
3. Run this command. It changes only the copy. The runner needs the default branch reference.
   Require exit 0 and a final absolute path ending in `/repo`. Ignore the temporary folder message.
   On failure, stop. Check both commits and require one merge base.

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

4. Enter the new `repo`. Restore dependencies. Isolate builds. Install pinned tools.
5. Repeat the original command. Investigate differences. Run required whole tiers separately.
6. Archive both results before removing the copy.

## Check restored Cargo inputs

1. Wait for the gate. Archive reports at unique paths. Reserve the checkout until you save the new report.
2. Use the command below for the standard Rust pack on macOS or Linux.
   For each affected Rust unit, find its fast nextest step in `harness/gates.toml`.
   From the project root, enter the step's `dir` if specified.
   If it uses `--config-file`, set `nextest_config` to that path. Otherwise, run `unset nextest_config`.
   Set `tools` to the absolute path of `.harness/tools/bin` in the main checkout or the project without Git.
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
   Require Clippy completion without warnings.
4. Report gate and direct results separately. Old builds and shared test files can hide failures.
   Tests can share temporary files within a step. Investigate sharing even after a pass.
   Report defects and omitted commands. Stop delivery for failures, conflicts or missing evidence.
5. Archive output and reports. Remove only this command's temporary folder.
   After repair, repeat the gate and direct checks in new folders. Examine both results.
