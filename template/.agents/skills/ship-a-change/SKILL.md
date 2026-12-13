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
   After restores, link changes or shared builds, use fresh target and build folders for each affected nonmember.
   Treat a shared target or build folder as a shared build.
   Set `CARGO_TARGET_DIR` and `CARGO_BUILD_BUILD_DIR` for that command only. Repeat with new folders after repair.
   For a standalone package with cached dependencies and a lock file, set `manifest` to the package manifest path.
   Run `cargo test --offline --locked --manifest-path "$manifest"`.
   Otherwise, use the package's documented test command.
   If checkouts share a target or build folder, [check the build](#check-restored-cargo-inputs).
   Always check the build after a restore or link change.

   For Python, [check the code that ran](#check-restored-python-inputs) if workers can reuse code.
   Also check after a restore, rapid edits or a native rebuild.
   For all languages, [check test reports](#check-test-reports) before and after each run.
   Include indirect users of shared code. Confirm that the affected tests ran and passed in each package.
   Repeat all affected checks after repair.
   Run `harness verify full` for risky changes, CI failures or when the project requires it.
   Examine each tier separately. Run missing necessary checks directly. Report gaps.
2. For each gate, use the folder after `Logs:` to find `.artifacts/verify/<time>/gate.json`.
   After a timeout or cancellation, use [the interruption procedure](#after-an-interruption).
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

## Check test reports

1. Save earlier results before each attempt. Use an empty report folder for each test group.
   Check the actual path. A private checkout can still share an absolute path.
   If other workers can still write there, use a separate environment or wait for exclusive access.
2. Collect results from only this attempt. Exclude earlier files from search patterns.
   A recent file time cannot identify the writer.
3. Match each expected test ID to one result per assigned group. Include the full ID and package.
   Treat missing, duplicate or skipped results as unconfirmed. Keep all failures.
   A nonzero exit still fails the check. Report conflicting results and repeat in isolation.

## Check restored Python inputs

Python can reuse old bytecode after a same-size edit within one second or a restore.
Running workers can retain old code after a file changes.

1. Mark affected results as unconfirmed. Verify the source or build in each environment. A version number is insufficient.
2. Rebuild affected native extensions from verified inputs in an empty build folder. Install them in private test environments.
   After installation, start new worker processes with fresh interpreters. A fork can inherit old code.
   Leave shared workers running. Use private workers for changes to Python modules too.
3. Use a new private bytecode cache for each test run. Keep the project options.
   For local pytest on macOS or Linux, use the project test folder with the correct `.venv`.
   Set `test_id` to the full test ID with a path relative to that folder.

```sh
(
  cache=$(mktemp -d "${TMPDIR:-/tmp}/pycache.XXXXXXXX") &&
    PYTHONPYCACHEPREFIX="$cache" .venv/bin/python -B -m pytest -v "$test_id"
)
```

4. Confirm that each worker uses the new cache. A Python worker with `-E` ignores this variable.
   If unsure, repeat in a fresh copy without bytecode. Include indirect users.
   Match each test ID and result to its assigned group, worker process and loaded build.
   A file digest alone cannot identify code in memory. Repeat uncertain assignments in fresh interpreters.
   Expect `<test_id> PASSED` for each ID. Report missing or skipped results as unconfirmed.
5. After repair, repeat from step 1. Report direct results separately.
   The default gate filters this variable. Keep disputed results unconfirmed.

## After an interruption

A program can continue after a timeout or a stopped verifier. Its output can replace a later build.

1. Keep the logs. Mark any result that could use that output as unconfirmed, including a later pass.
2. Before another check, isolate the inputs, build files and reports. Use the [repeat procedure](#repeat-a-disputed-check).
   Without Git, restore verified inputs in a new folder. Use a fresh environment without the old snapshot.
3. Repeat the affected checks. Confirm test IDs and results. Run the required tier before handover.
   A `when_changed` filter can still give `SKIP` with `--step` or `--all-units`. Run missing checks directly. Report gaps.

## Repeat a disputed check

Git can report a clean tree before and after a temporary edit.
Keep the first report. Mark the result unconfirmed. Identify the writer.
A build step can change an input even in a fresh clone. Stop if you cannot keep inputs stable.
Save the original command. Keep all options, including `--step` and `--all-units`.
Compare unit rows such as `PASS      quick@api:` in the available gate.json files.
For grouped checks, verify unit coverage in the program logs. Report missing evidence.

- For local edits, secure exclusive access. Verify the intended files against an independent copy. Repeat the check locally.
- For `--staged`, also compare the index with the working files. Programs can read unstaged edits.
  Run `git diff --quiet --` at the root. Expect silence and exit 0. Investigate differences and untracked inputs before retrying.
- For CI, repeat the affected jobs in CI. Confirm the commits and attempt.
- For a local result on a Git commit, use the procedure below.
  Before review, record both commit IDs. Check them against the review before delivery.

1. Start a fresh shell without Git overrides. Set `source` to the absolute path of a trusted full clone with both local branches.
2. Set `branch` to the default branch name. Set `base` and `head` to the full default branch and change commit IDs.
3. Run this command. Expect exit 0 and a final absolute path ending in `/repo`.
   The command sets the default branch reference only in the new copy. The local runner reads that reference.
   On failure, stop. Check the commits and require one merge base. The temporary folder message alone cannot confirm success.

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

4. Work in the new `repo` folder. Restore required dependencies. Keep build outputs separate. Install the pinned tools.
5. Repeat the original command. Investigate any disagreement. Run any required whole tier separately.
6. Archive both results before removing the temporary copy.

## Check restored Cargo inputs

An old build or a file from another test can hide a failure. Report the gate and this check separately.
The command gives each step a private temporary folder. Tests in one step still share it.
Investigate any shared test files. Report defects even if the isolated run passes.

1. Wait for the gate to finish. Move any existing test report to a unique archive path.
   Keep other test runs out of this checkout until you save the new report.
2. Use this procedure with the standard Rust pack on macOS or Linux.
   For each affected Rust unit, find its fast nextest step in `harness/gates.toml`.
   From the project root, enter the step's `dir` if specified.
   If it uses `--config-file`, set `nextest_config` to that path. Otherwise, run `unset nextest_config`.
   Set `tools` to the absolute path of the main checkout's `.harness/tools/bin`.
   Without Git, use the project's copy.
   Set `targets=with-lib` if any workspace member has a library. Set `targets=no-lib` only if none has a library.
   Run this command.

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
   Match its test count to the nextest `Summary` count of tests run.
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
