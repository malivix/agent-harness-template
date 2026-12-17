# Reuse Rust and Go tools in CI

Status: Proposed
Owner: agent
Date: 2026-12-15

Choose one setup method. Keep the standard installer and every check.

| Workers | Method |
| --- | --- |
| Linux x64 and ARM64, Rust pack | [Publisher releases or local archives](#use-publisher-releases-on-linux) |
| Linux x64 or ARM64 with Go and Lychee | [One combined restore](#restore-go-tools-and-lychee-together) |
| Linux or macOS with a trusted image | [Rust image](#prepare-a-worker-image) or [Go image](#reuse-go-tools) |

## Diagnose a stopped CI run

**Proposed (R-258).** Use `harness help` to list commands. Run `harness --version` to see the package version and build revision.
The revision is the checkout HEAD. It excludes local edits. A source archive can show `unknown`.
Only the binary fingerprint verifies the executable.

| Symptom | Action |
| --- | --- |
| The template clone asks for a username | Check worker access before you rerun CI. A public URL needs anonymous read access. For private source, use an isolated pool and a read-only mirror. |
| A PR preview reports missing or invalid `GITHUB_REPOSITORY` | Restore the target repository name from the job environment. For a local replay, use `owner/name`. |
| A local build reports `unknown` in a Git checkout | Check `git rev-parse HEAD`. Repeat the build after Git recovers. Compare `harness --version` with that commit. |
| A clean checkout reports generated drift | Compare the build revision with the trusted `[harness] runner_rev`. Install that revision and check again before you run `harness sync`. |
| CI stopped before the checks ran | Run `HARNESS_CI_UNAVAILABLE=1 harness verify full` locally. Deferred steps report `UNKNOWN`. Restore CI and check the same commit. |

`harness doctor` reports local conditions. It cannot confirm remote worker access.
Set the outage flag only for a confirmed outage. It makes no network request and has no effect on `--ci`.

With the [required binary](#require-a-verified-runner) option, set `HARNESS_TEMPLATE_MIRROR`.
Older workflows still clone the configured URL. Map it to the mirror in the worker's Git configuration.
Use the exact URL from `[harness] template_repo`. A worker configuration can use this mapping.

```ini
[url "file:///worker/template.git"]
    insteadOf = https://example.org/team/private-template.git
```

As the worker account, clone that URL into an empty folder and check out the pinned commit.
Confirm that the fast, full and upgrade jobs restore the pinned executable. Keep credentials out of PR jobs.

## Check a squash with an installed runner

**Proposed (R-266).** Use this optional check for a Linux PR with one installed runner pass per job.
Use the [source build check](../plans/active/production-readiness.md#did-both-jobs-check-out-the-preview)
for jobs that build a base runner. These checks cover one PR and one squash without a merge queue.

1. In the project checkout, set `template` to a trusted template checkout. Use Python 3.11 or later and GitHub CLI with read access.
   Set `PR` to the PR number. Use the independent review's full commit IDs for `BASE` and `HEAD`.
   Set `FILE` to a new private file path in an existing folder.
2. Before merge, run the [probe](../../tools/probe_merge.py) after `required` passes.

   ```sh
   python3 -I -B "$template/tools/probe_merge.py" "$PR" --installed --reviewed "$BASE" "$HEAD" --save "$FILE"
   ```

3. Expect the current preview ID, two installed summaries and `Record SHA-256 <digest>`.
   Resolve missing evidence. Recheck the review and CI before merge if the base or head changes.
4. After the squash, use the same file. Expect the same run and attempt, exit 0 and this message.
   `Saved PR link matches the job. The squash tree matches the preview.`

   ```sh
   python3 -I -B "$template/tools/probe_merge.py" "$PR" --installed --check "$FILE"
   ```

Use `--check-digest "$DIGEST"` with the original trusted digest for a second checkout.
Without a saved record, use `--audit-merged`. A missing PR link leaves the audit unconfirmed.
The probe reads fast and full. Check other jobs separately. A printed count includes reports.
It cannot prove which steps passed, that a binary came from a cache or that a review was independent.

### Select a CI run

**Proposed (R-287).** With both checkout logs, omit the run ID for automatic selection.
The [probe](../../tools/probe_merge.py) checks the highest workflow run number for a PR or PR review on this head.
A push cannot supply the result. A failed or pending run stops selection. Check for competing retries.
If the history exceeds one page, inspect all runs separately. Keep the comparison unconfirmed.

To name a run, put its ID after `"$PR"`. Use an ID for checks without both logs.
An explicit ID cannot override a newer run in a record comparison.
If you see `record-notices`, the file lacks the digest for the current review notices.
Check the original full job and review. Keep the file unchanged.

### Compare step results

With `--checkouts` or `--installed`, use the same option before and after the squash.
For each job, look for a line such as `fast rows PASS=4 REPORT-PASS=1 SKIP=1`.
Only PASS counts as a gate pass. REPORT-PASS shows a pass that became advisory.
Check other REPORT statuses in the original job. The counts cover the branch or installed run only.

| CI line | Merge probe | Meaning |
| --- | --- | --- |
| `Step results v2 REPORT:4=lint REPORT:0=scan` | `REPORT=2 report-findings=4` | Two report-only checks found four issues in total. |
| `Step results v1 REPORT=lint` | `REPORT=1 report-findings=unavailable` | The old runner omitted the count. Read the gate record. |
| No line | `rows unavailable` | Read the gate record for individual steps. |

Use the updated probe for v2 logs. Earlier probes reject them.
The count covers plain REPORT rows only. A converted core result such as REPORT-FAIL keeps its status.
The probe checks the step totals and saves the SHA-256 digest of the entire line.
If one count changes or the line disappears after the save, the comparison fails.

**Protected files (R-286, Proposed).** A passing check can list files for review.
Read `full protected-diff findings=12 shown=10` separately from `report-findings=0`.
Review the ten notices in the full job. Use the original gate log to check all twelve.
If the log expired or CI did not retain it, review the entire diff. Record the missing evidence.
An absent line gives no count. The probe cannot establish approval.

Use the same probe version before and after the squash. The [comparison](../plans/active/production-readiness.md#can-a-pass-hide-review-notices)
checks the printed totals and visible notices. An older record without the notice digest cannot confirm them.
If the comparison fails, inspect the original review and job. Do not edit the record.

The runner prints the `Step results` line for successful whole Git gates in CI when space permits.
For example, `PASS=lint@#3` means the third row passed for one unit of `lint`.
This line omits the unit name. An ID longer than 32 bytes appears as a row number such as `#4`.
Use the saved gate to identify those rows. Timing positions use a separate list.

## Check a Rust merge before a long build

For a workspace with a committed `Cargo.lock`, check the merged files.
[Both branches can pass](../plans/active/production-readiness.md#can-a-clean-merge-break-a-rust-lockfile) while the merge fails.

1. Use a **disposable clone** with the pinned toolchain and a populated Cargo cache.
2. Set `BASE` and `HEAD_SHA` to the full reviewed target and pull request commit IDs.
3. Start at the repository root with `BASE` checked out. For a nested workspace,
   add `--manifest-path runner/Cargo.toml` to the Cargo command, using the project's path.
4. Run this in a script. It leaves a local merge in progress.

```sh
set -eu
test "$(git rev-parse HEAD)" = "$BASE"
changes=$(git status --porcelain)
test -z "$changes"
git merge --no-commit --no-ff "$HEAD_SHA"
test "$(git rev-parse MERGE_HEAD)" = "$HEAD_SHA"
git write-tree
cargo metadata --locked --offline --format-version 1 >/dev/null
```

5. Expect exit 0. In a clone with the CI preview commit, set `PREVIEW_SHA` to its ID.
   Compare `git rev-parse "$PREVIEW_SHA^{tree}"` with the printed tree ID. Both must match.
6. Discard the trial clone. Keep all CI checks. Repeat if either commit changes.

| Cargo error | Action |
| --- | --- |
| `no matching package named` | Check the package name and cache. Populate missing entries and retry. |
| `cannot update the lock file` | Incorporate the reviewed target into the PR branch. Repair the combined lockfile, review the diff and repeat. |

## Build the pinned runner

Use the [two-PR procedure](README.md#5-the-owners-job) with a full `runner_rev`.
For the installed `harness`, leave `ci.install_harness` and `harness.crate_dir` empty.
Use literal clone settings. The workflow rejects options, expressions, line breaks and YAML comment or mapping separators.
The generated step has eight minutes for the clone, restore and build together.
Job limits, tag installs and custom commands stay unchanged.

| Pinned source | Build |
| --- | --- |
| Includes `runner/ci-install.sh` | Select `harness-ci`. Keep Cargo output and the executable private to the job. |
| Older commit | Keep its previous build command. Isolate Cargo folders on the worker. |

Use `harness` from [the next step's PATH](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-commands#adding-a-system-path).
The [CI profile](https://doc.rust-lang.org/cargo/commands/cargo-install.html#compilation-options) skips optimization.
Measure verification as well as setup. For repeated runs, try a verified release build below.

## Select setup and tools by job

**Proposed (R-296).** Upgrade the runner before adding these keys. Version 0.2.1 rejects them.
Use the [staged CI change](README.md#stage-a-ci-change). Keep shared prerequisites in `setup`.
Move an existing command into one extra list only if the other jobs can run without it.

```toml
[ci]
setup_fast = ["rustfmt --version"]
setup_full = ["cargo --version"]
tool_install = "tier"
```

| Job | After shared setup | Tool installation |
| --- | --- | --- |
| fast | `setup_fast` | `--tier fast` |
| full | `setup_full` | `--tier full` |
| improve | No extra commands | `--skip-scheduled` |
| scheduled | No extra commands | All pins |

Each entry runs in its own shell before installation. Upgrade checks install only the runner.
The default `tool_install = "shared"` keeps `--skip-scheduled` in both verification jobs.
Use it if a custom script needs multiple undeclared pins.
Read [tool selection](../packs.md#tool-selection) before enabling tier selection.
An earlier restore helper can still download all tools. Measure restore and installation separately.

1. Run `harness sync` and inspect both workflows. Check every shared command and both verification commands.
2. Run `actionlint .github/workflows/ci.yml`. Test both jobs with empty tool folders.
3. Compare the tool versions, steps, test counts and elapsed time. Restore shared installation on a missing tool.

### Retry a changed pull request

If `pr-inputs` stops verification, retry the job in a fresh checkout. Give each job
its own checkout. Keep other processes from fetching or switching branches there.

A base report covers only the selected core checks. Read the final branch
`gate.json` and the job result together. A failed base makes the combined
result fail even if all branch checks pass. Earlier runners could save zero
in the branch record after a base failure.

Use `--report-only` to inspect findings in both passes. This mode saves no gate
or run history. Run verification without the flag to get a gate result.

A [temporary target change](../plans/active/2026-12-15-feedback.md#can-two-passes-disagree)
can escape detection while the base still uses an older runner. Keep the
checkout private throughout the upgrade.

### Cancelled runs and reviews

On a busy queue, [move the required job to an available pool](README.md#run-the-required-job-on-a-separate-worker).
It still checks both results. A [skipped job can satisfy a required check](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/control-jobs-with-conditions).
Keep the result check on cancellations.

Submitted comments skip both tiers. An approval or dismissal can change the protected-path and test-integrity results.
A previous pass for the same head alone cannot establish the current merge preview or review state.

## Check a Rust compiler cache

Generated jobs leave compiler caches off unless the worker configures one.
The pinned install creates `$RUNNER_TEMP/harness-install`. If that fails, it requests a fresh random folder.
The template branch install uses `$RUNNER_TEMP/branch.build` with the same fresh directory rule.
Only the runner is installed. The test job still builds the test helper.
Use isolated workers. Give each job a private temporary folder at the same absolute path.
Keep the checkout, registry and compiler paths consistent across workers.

For a trial, compare a clean build with a repeat on a fresh worker. Record the install time, Rust hits,
bytes transferred and binary SHA-256. Plant a compile error. Repeat without the cache after a miss or outage.
Keep the merge-base build separate. Check the [branch trial](../plans/active/production-readiness.md#does-the-branch-build-path-matter) and the [measurements](../plans/active/production-readiness.md#can-separate-jobs-use-the-same-build-path).

- Check [Rust cache limits](https://github.com/mozilla/sccache/blob/v0.21.0/docs/Rust.md) before changing path handling.
- For [R2](https://github.com/mozilla/sccache/blob/main/docs/S3.md#R2), use the HTTPS endpoint and region `auto`.
  Keep credentials outside PR jobs. Isolate trusted writers. Never use PR outputs to build the verifier.

### Measure one branch install

Use a disposable Linux worker with Python 3.11+, Git, Rust and sccache.
The [workflow](../../.github/workflows/compiler-cache.yml) verifies the
[0.21.0 tool](https://github.com/mozilla/sccache/releases/tag/v0.21.0)
before use. Keep the tool outside the checkout. Use no remote cache.

```sh
export RUSTUP_TOOLCHAIN=1.100.0
(cd runner && cargo fetch --locked)
python3 -B -m unittest tools.test_probe_compiler_cache tools.test_probe_build_reuse
for change in source lock profile; do
  python3 -I -B tools/probe_compiler_cache.py "$change" || exit 1
done
```

Check the [expected results](../plans/active/2026-12-15-feedback.md#when-does-a-compiler-cache-save-time)
and the final revision for each case. Compare times within one worker.
A local saving must cover transfer and tool setup before it can shorten CI.

### Reuse compiler work for the base verifier

A job that builds the base runner tries `$RUNNER_TEMP/ci-base` first.
If the folder exists or Git lists that path, the job uses a unique name.
Each build starts with empty Cargo output. The [local trial](../plans/active/2026-12-15-feedback.md#can-the-base-verifier-reuse-compiler-work)
used a separate disk cache for verifier builds.

The base build ignores `RUSTC_WRAPPER` from the branch. It reads the worker's
`$CARGO_HOME/config.toml`. Keep the verifier cache private to trusted builds.
Do not share it with PR writers. No cache is required.

### Keep the Rust test inventory warm

**Proposed (R-295).** Each base listing needs fresh sources and Cargo output.
The first job reserves `xtask-merge-base/base` under the project scratch folder.
If the directory exists or Git still registers it, the job takes a unique path.
Cleanup removes only the owned worktree. Never share a target folder with the head build.

The in-process lister inherits worker settings. A gate program gets a smaller environment.
If the worker already uses a trusted compiler cache, add only the needed names to the existing
`[repo]` table, or set `env_passthrough` on individual Rust program steps.

```toml
[repo]
env_passthrough = ["RUSTC_WRAPPER", "SCCACHE_SERVER_UDS", "CARGO_INCREMENTAL", "CARGO_BUILD_JOBS"]
```

Set `CARGO_INCREMENTAL=0` on the worker for both listings and steps.
For a local disk cache, include `SCCACHE_DIR` if needed. Avoid wildcard prefixes and credentials.
Check the paths, toolchain, profiles and flags before comparing compiler requests.

1. On a disposable worker, run the same full check twice. Keep the same checkout path.
2. Record `base_checkout`, `base_list`, `head_list`, `base_cleanup` and the change in sccache hits and misses per phase.
3. Compare test names. Plant a compile error in a disposable base and confirm the listing fails.

A local synthetic trial used `cargo nextest list --locked --workspace --message-format json`.
Each run started a new server on the same local cache and used empty Cargo output.

| Path | Rust hits / requests | Seconds |
| --- | ---: | ---: |
| Two distinct paths | 0/16 each | 4.19, 4.01 |
| First stable path | 0/16 | 3.98 |
| Same path, fresh output | 16/16 each | 1.52, 1.46 |
| Planted compile error | 15/15 | 1.19, failed |
| Repaired | 16/16 each | 1.60, 1.64 |

The listing kept the same test on every successful run. Measure the actual worker separately.

### Read one early result locally

**Experimental (R-298).** An agent can start a read-only diagnosis during
`harness verify fast` on Unix. Wait for the final gate before editing or reporting a result.
A cancelled run can send a notice and leave no gate.

1. Bind a fresh Unix datagram socket in a private folder for this run.
2. Set `HARNESS_NOTICE_SOCKET` to its absolute path for this child only.
3. Read at most one datagram while the child runs. Expect a line such as
   `provisional FAIL lint` or `provisional UNKNOWN test`. A long ID becomes
   `#N` and a unit becomes `@#N`. Count started steps from one.
4. Close the socket and discard unread messages when the child exits. Use the
   exit code and final report. A missing notice says nothing about the result.

The runner sends no findings or paths. It omits report-only steps, CI, other
tiers and workspace commands. Child checks cannot inherit the address through
`env_passthrough`. With a session ID, the runner withholds failures that
another session could own. An unavailable reader can leave `notice.loss` in
the run folder. The runner does not wait for a reply or retry delivery.

Run the [listener test](../../runner/tests/fast_budget/notice.rs) from the template root on Unix.
Use `(cd runner && cargo test --locked --offline --test fast_budget notice)`.
Expect `4 passed` in the summary.

### Diagnose timeouts

`report_only` applies to findings from a completed check. A timeout or signal fails the step.
A nonzero exit without findings also fails. A completed check that examined nothing gives `UNKNOWN`.
Check the command and its inputs before changing a limit.

The fast plan sums step limits after unit expansion. A sum above the deadline warns about possible
overrun. Elapsed time determines whether the tier times out. Inspect the slow rows and cache misses.
Keep separate crate checks. A [combined check](#trial) can hide a missing dependency feature.

### Set the fast deadline

**Proposed (R-297).** The default is 480 seconds. Version 0.2.1 does not accept this option.
After an upgrade, add `fast_deadline_s` to the existing `[repo]` table in `harness/project.toml`.
Use a whole number from 1 to 3600. For example, this project needs ten minutes.

```toml
[repo]
fast_deadline_s = 600
```

Review this change against the slowest measured cold run. In Git, the merge base sets the limit.
At the trusted default tip, staged edits keep the committed limit. Without either trusted
revision, the current project sets it. The limit covers fast verification, including
tool probes. It does not extend individual step limits, setup, lock waits or the workflow timeout.
Run `harness verify fast`. Inspect the budget warning and `timing.json` in the run folder.
The warning names up to two steps with the largest totals as `id N x timeout_s s`.

## Compare Cargo workers

Use a disposable Linux or macOS worker with Python 3.11+, Rust 1.100 and `du`.
Use a trusted temporary directory outside any Cargo project. For rustup, run the first line.

```sh
export RUSTUP_HOME="$(rustup show home)"
for first in serial alternate grouped; do
  python3 -I -B tools/probe_cargo_workers.py --first "$first" || exit 1
done
```

Each run creates an offline workspace. Compare the [medians and disk use](../plans/active/production-readiness.md#can-cargo-workers-share-more-builds).
Discard incomplete runs. The command limit is 30 seconds per process. A child process can outlive Cargo.

## Reuse the installed runner

This optional step precedes either tool setup. Use isolated Linux or macOS jobs with Python 3.11+.
First upgrade to a template and runner that support `ci.runner_fingerprint`.
Keep `[ci] install_harness` and `[harness] crate_dir` empty. Use `harness` as the runner command.

1. On a trusted worker, use a fresh clone at the reviewed `runner_rev` and clean Cargo output.
   Run these commands from the clone root. Use the same OS, CPU and compatible system libraries in CI.

```sh
set -eu
rev=$(git rev-parse HEAD)
image=$(mktemp -d)
(cd runner && cargo install --locked --path . --bin harness --root "$image")
python3 -I -B tools/ci_runner.py "$rev" --fingerprint "$image/bin/harness"
```

2. Keep the executable in a read-only worker image. Set `HARNESS_RUNNER_FILE` on the worker to its absolute path.
   Keep the builder and its credentials out of PR jobs.
3. Set `[ci] runner_fingerprint` to the printed digest in `harness/project.toml`.
   Review the digest with the source commit. Follow the [two-PR procedure](README.md#5-the-owners-job).
4. Check for `restored the pinned runner` in the install log. A miss builds the pinned source in private folders.
   Check the [next step's PATH](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-commands#adding-a-system-path).

Update the digest with each runner revision. Clear it to return to the default install.
One digest covers one build. The [helper](../../tools/ci_runner.py) checks up to 128 MiB.
The [trial](../plans/active/production-readiness.md#can-ci-reuse-an-installed-runner) covers a wrong binary and a failed fallback.

## Check a worker before CI

**Proposed (R-269).** The helper checks the local bytes in a temporary folder.
It does not run the copy, download files or change PATH.

1. Use the job account, OS, CPU, mounts and environment.
   Set `template` to the absolute path of a trusted template checkout with this command.
2. From the project checkout, run the following command with Python 3.11 or later.

   ```sh
   python3 -I -B "$template/tools/ci_runner.py" --check-image harness/project.toml
   ```

3. Expect exit 0 and `runner-image: local copy matches the project pins`.
   Confirm `restored the pinned runner` in each actual install log.

The helper uses only `runner_rev`, `runner_fingerprint` and `runner_archive`. It cannot confirm which pins an existing
workflow uses, template access, build provenance or executable compatibility.

| Reason after `runner-miss` | Action |
| --- | --- |
| `project-pins` or `local-only` | Check the three settings. The offline check accepts native copies and `file:` archives. |
| `image-unset` or `image-path` | Set an absolute worker directory or file path. |
| `image-missing` or `image-read` | Check the exact file, its size and read access. An explicit directory takes priority over a single file. |
| `archive-digest` or `archive-format` | Check the reviewed gzip digest and use one complete member. |
| `fingerprint` | Check the approved executable, revision, OS and CPU. |
| `restore` | Check the job folder and the source. |

An older pinned helper can still print a generic miss. Use the offline check with the same pins.
Keep the [normal restore](#reuse-the-installed-runner) and the [required binary mode](#require-a-verified-runner) unchanged.

## Run two runner revisions on one worker

Keep the previous files and pins until the last job and the rollback window end.
Older helpers ignore `HARNESS_RUNNER_DIR`. Keep `HARNESS_RUNNER_FILE` and its original bytes for those jobs.

1. For each new build, use a trusted checkout whose helper supports `--stage`.
   Use the [reviewed build](#reuse-the-installed-runner) on the worker OS and CPU.
   Set `store` to an existing absolute directory on a local disk that supports hard links.

   ```sh
   python3 -I -B tools/ci_runner.py "$rev" --stage "$image/bin/harness" "$store"
   ```

2. Review the printed `runner_fingerprint` and `runner_archive` with that commit.
   If the previous helper supports the directory, copy its pinned file into the directory under the name below.
   Recompression can change the archive hash.
3. Before changing CI, make the directory read-only to jobs. Set `HARNESS_RUNNER_DIR` to its absolute path on each worker.
   Keep both commits in any private mirror. Test both pinned helpers with their own files in separate job folders.
   Check for `restored the pinned runner` on both revisions.
4. Put the new pins under `[ci]`. Set `[harness] runner_rev` to the same commit.
   Follow the [two-PR procedure](README.md#5-the-owners-job).
   To roll back, use the earlier revision and its original pins.

| Input | File in `HARNESS_RUNNER_DIR` |
| --- | --- |
| `runner_archive = "file:HASH"` | `HASH.gz` from `--stage` |
| Native copy without an archive | Executable named with its `runner_fingerprint` |

An explicit directory takes precedence for local copies. A missing file there is a miss.
Unset the directory to use the single file again. GitHub downloads keep their explicit source.
Identical archives can share a file. If the contents conflict, staging stops. Check the build and directory before retrying.
Use [binary mode](#require-a-verified-runner) to stop on a miss.

## Delay Rust setup

**Proposed (R-270).** Use this option when jobs can build the runner if the verified copy is unavailable.
The default is `false`. A [required binary](#require-a-verified-runner) still stops on a miss.

1. Upgrade to a runner that supports this key. Keep the default installer and a valid `runner_fingerprint`.
2. Make sure that jobs can clone the pinned template and build from source.
   Workers need Python 3.11 or later and the same `timeout -k` command as the suite timing trial.
3. If custom tools or commands need Cargo, keep Rust setup or supply Cargo on the worker.
4. [Stage the change](README.md#stage-a-ci-change). Set `rust_on_runner_miss = true` in the proposal.
5. After activation, compare the step results with this table. Keep the same pins on each worker.

| Job | Verified copy | Miss |
| --- | --- | --- |
| Fast, full and improve without a Rust pack or components | No Rust setup | Install Rust and build |
| Fast, full and improve with Rust or components | Install Rust | Install Rust and build |
| Upgrade check | No Rust setup | Install Rust and build |
| Scheduled checks | Install Rust for the link checker | Install Rust and build |

With delayed setup, the upgrade check uses the same pinned checkout.
The restore and conditional Rust actions each stop after eight minutes.
The build uses only the time left in the eight-minute install limit after the checkout, restore and Rust setup.
A checkout failure or an expired limit stops installation.
To restore the previous order, stage `rust_on_runner_miss = false`.

## Require a verified runner

**Proposed (R-254).** First use [the worker image procedure](#reuse-the-installed-runner).
Confirm that every worker can read the pinned template and restore the same reviewed build.
Upgrade the runner before you add the new key. In the existing `[ci]` table, set

```toml
require_runner_binary = true
rust_components = [] # Only for a project that needs no Rust components.
```

Keep `runner_fingerprint` and any `runner_archive` pin. Clear `install_harness`.
CI checks the copy with the helper from the pinned checkout.
A missing or incorrect binary stops setup before the job changes PATH.
For a private template, set `HARNESS_TEMPLATE_MIRROR` to an absolute path on the worker.
Use a read-only Git repository with the reviewed commit. Include only content the job can read.
By default, CI clones the mirror into the job folder and checks the commit before it runs the helper.
The upgrade check uses this same checkout. Without a mirror, the worker needs access to `template_repo`.

Before rollback, confirm that each worker can clone `template_repo` directly.
With `require_runner_binary = false`, the mirror override stops and source builds can resume.
Keep the matching binary and checkout available until the workflow change merges.
If the copy is missing, restore it first. The rollback PR still uses the previous settings.

| Job | Rust setup with a required binary |
| --- | --- |
| Upgrade check | None |
| Fast, full and improve | Only for a Rust pack or requested components |
| Scheduled checks | Keep Cargo for the core link checker |

For custom Cargo tools in PR jobs, provide Cargo on the worker or specify the required components.
New projects inherit components from their packs. Existing projects keep their settings.
For Go, keep toolchain setup. Remove duplicate installs of `gotestsum` and `govulncheck` from `ci.setup`.
The [Go pack](../../packs/go/standards/go.md#3-tools) pins both tools and the linter.

## Restore only the template tools

**Proposed (R-257).** Use this option on a prepared worker with a [required binary](#require-a-verified-runner).
Fast, full, scheduled and improve can read only the pinned `tools/` folder.
Upgrade-check still clones the template. All jobs keep the same binary checks.

1. Upgrade to a runner that generates this option. Use the same revision in CI.
   [Sync both workflows](README.md#5-the-owners-job). Check for `HARNESS_TEMPLATE_TOOLS_ONLY` in both files.
2. Set `HARNESS_TEMPLATE_MIRROR` to the absolute path of a read-only bare Git mirror.
   Check that the worker has `git restore` and that the mirror has the reviewed commit.
3. Check the setup commands. Leave the option off if they need Git history or other template files.
4. Set `HARNESS_TEMPLATE_TOOLS_ONLY=1` in an isolated worker pool. Run both workflows with fresh job folders.
   Check that all five jobs ran in this pool.
   Expect `restored the pinned runner` in all five install logs.

Check the install step output and the contents of `$RUNNER_TEMP/harness-runner`.

| Jobs | Extra output | Expected files |
| --- | --- | --- |
| Fast, full, scheduled and improve | `restored pinned tools without a clone` | `tools/` only |
| Upgrade-check | None | Full checkout including `.git/`, `tools/` and `runner/` |

Set the variable to `0` or unset it to resume full clones.
A missing pin, incorrect mirror or occupied job folder stops setup. Fix the input and retry in a new folder.
See the [local comparison](../plans/active/production-readiness.md#can-four-jobs-skip-the-template-clone).

## Publish a versioned release

**Proposed (R-293).** The owner publishes from a reviewed commit on main. Keep the old tags.
Align `VERSION`, both runner pins, the crate and lock file, all packs, the download helper and the [install guide](../../RELEASE.md).
Update the [changelog](../../CHANGELOG.md). Check the PR, independent review and main CI.

1. Create an annotated `vMAJOR.MINOR.PATCH` tag on that commit. Push only that tag.
2. Wait for the five native builds, assembly and attestation jobs in [Runner bundles](../../.github/workflows/runner-bundles.yml). Confirm the run event, repository, tag and commit.
3. From a clean Unix checkout of the tag, run `gh run download RUN_ID -p "harness-*" -D downloads`. Keep one directory per target.
4. Run `python3 -I -B tools/release_assets.py TAG downloads assets`. Compare with the release artifact from that run. Inspect the resource list, manifest, pins, dependency inventory and checksums. Test installation in a fresh project.
5. Download `provenance-COMMIT` from the same run. Verify each asset with the [install guide](../../RELEASE.md). Copy `provenance.jsonl` into `assets/`. Create a draft release with `gh release create TAG --verify-tag --draft --title TAG --notes-file NOTES assets/*`. Download the draft into a new folder. Compare every file with the originals.
6. Publish only after review. Verify the public download and run generated CI with the release pins. Never replace a published asset. Use a new version for corrections.

If the build workflow fails, fix it on main. Keep the tag in place.
Retry with `gh workflow run runner-bundles.yml --ref main -f release_tag=TAG -f release_commit=FULL_COMMIT_ID`.
Check both commits. The run identifies the workflow on main. The artifact names and manifest identify the tagged source.
A manual retry tests assembly only. A tag push must produce the signed release.
Use a new version if the source or signing workflow needs a fix.

| Release dependency | Purpose | Access |
| --- | --- | --- |
| `actions/attest` v4.2.2, pinned by commit | Sign all release digests with GitHub's short-lived identity | The tag job can write attestations. It cannot publish a release. |

## Prepare a runner bundle

**Proposed.** Run [Runner bundles](../../.github/workflows/runner-bundles.yml) on a reviewed commit.
The workflow also tests packaging changes on PRs. Keep PR artifacts for tests only.
Each job builds the locked release, checks the native target and runs the restored binary.
Linux packaging needs `readelf` on the build host. Use the Rust musl target and bundled linker. The packager rejects a dynamic loader or shared library dependency.
Run the binary on the oldest supported worker before publication. Discard Linux artifacts from `2291511` that need glibc 2.39.
The workflow keeps artifacts for seven days. It cannot publish a release.

| Platform | Artifact | Use |
| --- | --- | --- |
| Linux and macOS, x64 and ARM64 | `HASH.gz`, `pins.toml` | Select one platform per CI pin. Stage the archive for `file:HASH`. |
| Windows x64 | `harness.exe` | Standalone CLI. The CI restore helper needs Unix. |

1. Check the trusted run, commit and target. Compare `manifest.json` with that build and its lock file.
2. Check `SHA256SUMS` against the trusted job log. Verify the files with `sha256sum -c SHA256SUMS` or `shasum -a 256 -c SHA256SUMS`. These hashes do not prove who built the files.
3. On Unix, stage the reviewed values with the [two-PR procedure](README.md#5-the-owners-job). Set `require_runner_binary = true` under `[ci]` to prohibit a source build. Run `harness sync` when you activate the settings. Review the generated workflows.
4. For public use, the owner publishes the reviewed gzip file under its exact name on the `runner-cache` release. Verify that download before changing `file:` to `github:`.

## Restore a compressed runner

**Proposed.** Use the [worker build](#reuse-the-installed-runner) and keep its `runner_fingerprint`.
Use a pinned revision that supports `ci.runner_archive`. Upgrade older readers first.
From the same trusted build, create one gzip member. Record the SHA-256 of those exact bytes.

```sh
gzip -1nc "$image/bin/harness" > "$image/harness.gz"
python3 -I -B -c 'import hashlib,sys; print(hashlib.file_digest(sys.stdin.buffer, "sha256").hexdigest())' < "$image/harness.gz"
```

Set `runner_archive` under `[ci]`. Replace `HASH` with that lowercase SHA-256.
Review both hashes with the source commit. Follow the [two-PR procedure](README.md#5-the-owners-job).

| Value | Source |
| --- | --- |
| Empty or omitted | Native copy in the [worker directory](#run-two-runner-revisions-on-one-worker) or, if unset, at `HARNESS_RUNNER_FILE`. |
| `file:HASH` | Use the [worker directory](#run-two-runner-revisions-on-one-worker) or set `HARNESS_RUNNER_FILE` to the absolute gzip path. |
| `release:HASH` | Download the native asset from the versioned release selected by the pinned helper. Use the published worker TOML. |
| `github:HASH` | Request `HASH.gz` from the public `runner-cache` release of `malivix/agent-harness-template`, even for forks. |

Only use the GitHub option after the owner publishes and verifies that asset.
For `release:` and `github:`, optionally set `HARNESS_RELEASE_CACHE` to an existing absolute directory outside the project, template and job install directory.
Use a separate cache for each trust boundary. Jobs check both hashes on every hit.
On a miss, one job can fill the cache while the others wait up to five seconds.
A slow or unavailable cache can cause a second download within the download budget.
A `release:` request sends the version and platform. A `github:` request sends the archive hash. It uses no job token. Keep private builds on isolated workers.
For a private object store, stage the file outside the PR job and use `file:HASH`.

The helper accepts up to 16 MiB compressed and 128 MiB expanded.
It checks the archive before expansion and the private executable before installation.
By default, a missing file, bad hash or download timeout (15 s) starts the pinned source build.
Check for `restored the pinned runner` in the log. A successful build alone can hide a miss.
Clear both fields to disable reuse. See the [fault tests](../plans/active/production-readiness.md#can-ci-restore-a-compressed-runner).

## Use publisher releases on Linux

This option needs Python 3.11 or later and an isolated x64 or ARM64 job.
Use only one restore command per job. Keep the standard installer after setup.
Other hosts keep the usual installation. Use a fresh checkout with one writer.

### Prepare a patch offline

Use the standard installed runner. Set `template` to a clean Git checkout at the reviewed `runner_rev`.
The checkout must include the [planner](../../tools/plan_ci_releases.py).
From the project root, select the Linux worker CPU. Use `aarch64` for ARM64.

```sh
work=$(mktemp -d)
python3 -I -B "$template/tools/plan_ci_releases.py" x86_64 "$work/tools.patch"
```

If the planner prints `release setup already present`, it writes no patch. Otherwise, follow these steps.

1. Review the binary hashes in the private patch. Keep the existing installer.
2. Run `git apply --check "$work/tools.patch"`. If it succeeds, run `git apply "$work/tools.patch"`.
3. Check `[ci] setup` in `harness/project.toml`. The planner puts a new download first.
   If a step provides Python or curl, move the download after that step. Keep the command unchanged.
4. Run `python3 -I -B "$template/tools/plan_ci_releases.py" x86_64 "$work/repeat.patch"` with the same CPU as before.
   Expect `release setup already present` and no new patch.
5. Merge the settings first. Regenerate the workflows in the [second PR](README.md#5-the-owners-job).

The planner keeps other versions, sources and existing hashes. It refuses competing restore commands.
Use the normal TOML table layout and end both files with a newline.

### Set the hashes by hand

1. Pin a reviewed template commit that contains the [helper](../../tools/ci_releases.py) and [hashes](../../tools/ci_releases.toml).
2. In each selected Cargo table of `harness/tools.toml`, set `sha256` to the reviewed **binary** digest for the worker CPU.
   For example, take `[cargo-deny.x86_64]` → `binary` for `[tool.cargo-deny]` on x64. Keep the source, version and probe arguments.
   Leave the install method as Cargo. A table holds one digest. Other CPUs fall back to source.
3. Add this command to `[ci] setup` in `harness/project.toml`. Put it after any steps that provide Python or curl.
   If the worker already has both, put it first. Keep the other commands.
4. Follow the [two-PR procedure](README.md#5-the-owners-job). Confirm that setup runs before the installer in both workflows.

```toml
setup = ['python3 -I -B "$RUNNER_TEMP/harness-runner/tools/ci_releases.py" --download']
```

| Mode | Input |
| --- | --- |
| `--download` | Parallel HTTPS downloads with curl. Each download has 15 seconds and a 16 MiB limit. |
| `--archives /opt/releases` | Read files with the exact release names in the catalog. No network request by the helper. |

The generated [scheduled job](https://docs.github.com/en/actions/reference/workflows-and-actions/variables) also stages Lychee.
Use `--scheduled` to test that job locally. Other jobs request only the three Rust tools.
For a custom runner install, point to the helper in the trusted template clone.

- A missing or different hash, changed pin, missing archive, timeout or wrong hash leaves that tool to the installer. A source build can still need network access.
- If the checkout already has tools or a linked state folder, start with a clean checkout.
- The [threat model](../../tools/THREATS.md#t-02) explains the trust boundary. Keep project files and restored archives separate from the pinned helper and catalog.

To update the catalog, compare the pinned source, tag and file name with the publisher.
Verify the [release asset digest](https://docs.github.com/en/rest/releases/assets) before reading the archive.
Check the executable hash and the version on each supported platform. Review both hashes in a PR.
A matching release digest alone cannot establish how the publisher built the tool.

Run `python3 -B -m unittest tools.test_plan_ci_releases tools.test_ci_releases tools.test_ci_tools` for the offline tests.
See the [Linux trials](../plans/active/production-readiness.md#can-linux-use-pinned-tool-releases) for the install times and fault checks.

## Reuse Linux archives

For `--download`, a worker can set `HARNESS_RELEASE_CACHE` to an existing, dedicated folder outside the checkout.
Use an absolute path without links. Keep the folder and its parents under worker control.
Share a writable folder only between jobs with the same trust level. Remove old archives during worker maintenance.

The helper checks the project pin, archive and executable on each hit.
It fetches missing or damaged archives and replaces each file after verification.
A failed cache write leaves the staged tool available.

On a miss, Linux jobs share a download per archive digest when the folder supports advisory locks.
Each job checks the bytes before it stages a tool. Other archives can download in parallel.
The wait uses up to five seconds of the 15-second download budget.
If the lock stays busy or locking fails, the job can fetch its own copy.
The [four-job trial](../plans/active/production-readiness.md#can-four-jobs-share-one-download) measured both the savings and the extra wait.

Unset the variable to disable reuse. The local `--archives` option ignores it.

## Compare runner test schedules

**Proposed (R-264).** Run [Linux suite timing](../../.github/workflows/suite-timing.yml)
on demand. A PR that changes the trial, its tests or the output reader also runs it.
Required jobs stay unchanged. Use separate Git checkouts for concurrent suites (R-135).

To repeat on a disposable Linux worker with Rust 1.100.0 and Python 3.11 or later,
start at the template root. The [probe](../../tools/probe_suite_timing.py) uses committed files at the current Git revision.

1. Run `(cd runner && cargo fetch --locked)` to populate the Cargo registry.
2. Run `python3 -B -m unittest tools.test_probe_suite_timing`. Expect `OK`.
3. Run `CARGO_INCREMENTAL=0 timeout -k 5s 390s python3 -I -B tools/probe_suite_timing.py`.
4. Check the JSON report for `revision`, CPU architecture and the count and name digest for each suite.

Read the timing fields in seconds.

| Field | Includes |
| --- | --- |
| `checkout_seconds` | One checkout, then two checkouts |
| `cold_serial`, `cold_split` | Build and test with empty targets and a populated registry |
| `warm_serial`, `warm_split` | Two repeats per schedule with the same targets |
| `overlap_seconds` | Time both Cargo commands were active. This includes lock waits |

Compare cold times plus checkout costs for a fresh job. Compare warm times for repeats.
The trial runs only the library and `ci_base` suites. It cannot predict whole-job savings.
If the probe stops, discard the worker. Check the toolchain and run each suite separately on a fresh checkout.

### Compare all runner suites

**Proposed (R-299).** [Linux runner timing](../../.github/workflows/runner-timing.yml)
runs on demand and on PR changes to that workflow, its [probe](../../tools/probe_runner_timing.py),
the [probe tests](../../tools/test_probe_runner_timing.py) or either shared helper.
It has read access to repository contents. Use a disposable worker.
Fetch the locked dependencies as above. Run these commands from the template root.

```sh
RUSTUP_TOOLCHAIN=1.100.0 python3 -B -m unittest tools.test_probe_runner_timing
timeout -k 5s 390s python3 -I -B tools/probe_runner_timing.py
```

| Schedule | Cargo test selection |
| --- | --- |
| Serial | All targets in one default test run |
| Split, first checkout | `--lib` |
| Split, second checkout | `--bins --test '*'`, then `--doc` |

Use one worker and three separate Cargo targets. The probe disables incremental builds
and clears the compiler wrapper variables. It starts with empty targets, serial first.
It then repeats both schedules with warm targets, split first.
Each run must match the serial result by suite, test name, status and ignore reason.
After timing, compare with Cargo's full and ignored lists in the serial checkout.

Read `seconds` for elapsed time and `child_cpu_seconds` for CPU time used by child processes.
Add the corresponding checkout time for a fresh run. `overlap_seconds` counts time when
the library command ran alongside the integration or documentation command.
Neither CPU time nor summed command times give the price of a CI job.
Keep the required gate unchanged. See the [decision criteria](../plans/active/2026-12-15-feedback.md#can-all-runner-suites-finish-sooner).

## Measure tool checks

**Proposed (R-271).** On Linux and macOS, the runner can use the system OpenSSL command for SHA-256 tool checks.
This requires an absolute tool path, `/usr/bin` in PATH and a regular file at `/usr/bin/openssl`.
Other cases keep the previous system command. A failed command stops the check.
The runner still checks each direct binary before and after the version command.

For the [paired trial](../plans/active/production-readiness.md#can-tool-checks-take-less-time), include both the restore and the normal installer.
Compare all three binaries, their records and the installer reports.

## Test a fresh Linux worker

Run [Linux install trial](../../.github/workflows/linux-install.yml) on demand in this repository.
The trial also runs on changes to the installer, tool probes, file hash command or workflow.
Other triggers include the [trial script](../../tools/probe_linux_install.sh), planner, catalog, release and runner helpers, and their tests.
The job compresses a local build, restores it, compares the bytes and uses that copy to check the tools.
It leaves the required jobs unchanged.

On a disposable Linux x64 or ARM64 worker, use the runner from this Git checkout and the Rust components in the workflow.
Run `bash tools/probe_linux_install.sh` for downloads. Append an archive folder for local files.
Read the first real time per tier for staging and the second for the installer.

The trial checks each executable and hash record before and after the install. It also checks the installer report.
A missing release or record stops each timed trial before a source build. Normal jobs keep the fallback.
Between timed downloads, the probe blocks both the Lychee download and the installer's registry request.
Expect three cached tools and an install error. The scheduled trial must recover all four tools.
Check the [expected results](../plans/active/production-readiness.md#can-a-successful-install-hide-a-release-miss) before using the timings.

## Prepare a worker image

Use isolated Linux or macOS workers with Python 3.11 or later.
By default, the helper restores cargo-deny, cargo-llvm-cov and cargo-nextest. For Go, use [the Go option](#reuse-go-tools).
Other tools keep their usual installation and schedule.

1. Use a clean, trusted build of the project. Run `harness tools install` with the approved pins.
2. Run the [helper](../../tools/ci_tools.py) from the pinned template in the project root.
3. Put the three executables in a read-only image folder. Keep the digest in a separate trusted file.
   Use the same compiler and compatible system libraries on the worker.

```sh
python3 -I -B "$template/tools/ci_tools.py" .harness/tools/bin --fingerprint
```

The digest covers the three file hashes, the complete tools file, OS, CPU, compiler report and recipe ID.
The build supplies provenance. The digest only checks identity. Never take the digest from the restore folder or a PR.
Keep PR jobs away from the image builder and its credentials. See [T-01](../../tools/THREATS.md#t-01).

### Reuse Go tools

**Proposed (R-259).** The Go option covers `golangci-lint`, `gotestsum` and `govulncheck`.
Choose one image restore per job. It writes the entire initial tools folder.
Keep the normal installer for version checks, other tools and cache misses.

1. Pin a reviewed template commit that supports `--pack go` on both builder and worker.
   Older helpers such as `2183859` reject this option. Check the command before changing CI.
   Set `template` to a clean checkout of the proposed `runner_rev`.

   ```sh
   python3 -I -B "$template/tools/ci_tools.py" --help | grep -F -- '--pack {rust,go}'
   ```

2. Select the same Go release and target on the trusted builder and workers.
   Use a compiler that supports `go version -m -json`. In a fresh checkout of the project, run

   ```sh
   harness tools install --skip-scheduled
   python3 -I -B "$template/tools/ci_tools.py" --pack go .harness/tools/bin --fingerprint
   ```

3. Check for one 64-character hexadecimal digest. A package, version, compiler or target mismatch stops the command.
   Rebuild all three tools after a compiler change. Store the approved digest separately at `/etc/go-tools.sha256`.
4. Mount the binaries read-only at `/opt/go-tools` on each worker. Test the restore in a fresh checkout.
   Follow the [image procedure](#use-the-image). Append this command after Go setup and toolchain selection

   ```sh
   python3 -I -B "$RUNNER_TEMP/harness-runner/tools/ci_tools.py" --pack go /opt/go-tools --expect "$(cat /etc/go-tools.sha256)"
   ```

5. Expect `restored three Go pack tools. Run the normal installer.` and three `already installed` lines.
   A missing binary keeps the source install. A missing or invalid digest stops setup.
6. Remove the restore command and regenerate CI before you revert the runner pin.
   Keep the digest available until the workflow change merges and queued jobs finish.

The helper disables module downloads during the compiler check. Make the selected toolchain available locally.
Use a trusted compiler on PATH. The tool records do not establish builder identity.

### Restore Go tools and Lychee together

**Proposed (R-285).** Start each Linux job in a fresh checkout without a `.harness/tools` directory.
The generated jobs share the `[ci]` setup list. Use one restore command for both groups.

1. Prepare the [Go image](#reuse-go-tools) with the final project pins.
   Include the [Lychee executable hash](#set-the-hashes-by-hand) before you compute the Go digest.
   Mount the image and separate digest only on workers that reuse the Go tools.
2. Pin a reviewed template commit that supports `--go-tools`. Use the [staged CI change](README.md#stage-a-ci-change).
   Replace the two restore entries in `setup` with this single list item after Go setup. Keep the installer.

```toml
'set -- --download; if [ -f /etc/go-tools.sha256 ]; then set -- "$@" --go-tools /opt/go-tools "$(cat /etc/go-tools.sha256)"; fi; python3 -I -B "$RUNNER_TEMP/harness-runner/tools/ci_releases.py" "$@"',
```

3. Check the scheduled log for these lines and four `already installed` lines with the Go and core packs.

```text
restored three Go pack tools. Run the normal installer.
staged 1 releases. Run the normal installer.
```

Other jobs omit Lychee. For a local trial, add `--scheduled`.
Use `--archives /opt/releases` in place of `--download` for local archives.

Without the digest file, workers use the release helper alone. A malformed digest stops setup.
A Go image miss leaves the entire Go group to the installer. A release miss leaves that release to the installer.
The helper uses one copy of the project pins. It publishes only verified tools in a single rename.
The offline patch planner does not combine restore commands.

### Keep two tool sets during an upgrade

**Proposed (R-272).** Use one trusted builder account. Give workers read-only access.
Use an existing absolute folder on a local disk that supports hard links and atomic directory renames.
Set `store` to that folder. Set `pack` to `go` or `rust`.

1. Follow the build instructions above. Run this command in the project root.

   ```sh
   python3 -I -B "$template/tools/ci_tools.py" --pack "$pack" .harness/tools/bin --stage "$store"
   ```

2. Save the printed SHA-256 separately. It matches `--fingerprint` for the same build.
   Keep the old digest and folder until all old jobs finish.
3. Give each job its trusted `pin` and the matching project revision.
   Use the [image procedure](#use-the-image) with this restore command.

   ```sh
   python3 -I -B "$template/tools/ci_tools.py" --pack "$pack" "$store/$pin" --require "$pin"
   ```

   Expect `restored three Go pack tools. Run the normal installer.` for Go.
   For Rust, expect `restored three Rust pack tools. Run the normal installer.`

Use `--expect` for the usual source fallback. Keep the normal installer.
For rollback, select the previous revision and pin together.

Each folder links to unchanged files in `objects/`. Never edit a stored file in place.
If staging stops, retry with the same inputs. A conflict stops the command without a digest.
Rebuild a damaged store in a fresh folder. The helper does not delete old or unused files.

## Use the image

Use a fresh checkout per job with one writer. Check that the runner pin includes the helper and its pipe reader.
With a custom install, use the paths in that pinned clone.

Follow the [two-PR procedure](README.md#5-the-owners-job) for an existing project.

1. Append the command below to the existing `[ci]` setup list in `harness/project.toml`. Review and merge the setting.
2. Start from the updated default branch. Run `harness sync`. Review and merge the generated workflows.
   Check that the restore precedes the installer in each job. The first branch still uses the old setting.

```toml
setup = ['python3 -I -B "$RUNNER_TEMP/harness-runner/tools/ci_tools.py" /opt/rust-tools --expect "$(cat /etc/rust-tools.sha256)"']
```

| Result | Next step |
| --- | --- |
| Restored | The installer checks hashes and runs the normal version probes. |
| Missing file, linked executable or digest mismatch | The installer uses the usual source route. Check the image before the next run. |
| Bad digest format, linked state or existing tools | Correct the digest or use a clean checkout. |

The helper copies only those three files. It writes new hash records and moves the whole folder into place after verification.
A file above the restore limit gives a miss. The limits are 1 MiB for pins and 128 MiB per tool.
The compiler report has a 16 KiB limit and a 10 second deadline.
It never imports test results, credentials, Cargo metadata or a build directory.

## Require an image for a short trial

**Proposed (R-261).** In the image command, use `--require` in place of `--expect` to stop on a miss.
A missing file or wrong digest returns 1. An invalid digest returns 2.
Keep the normal installer after a hit. It still checks versions and can reinstall a rejected tool.
Use `--expect` when you want the normal source fallback.

### Repeat the Rust and Go pack tests

Use the [Rust](#prepare-a-worker-image) and [Go](#reuse-go-tools) images with independent digests.
Build each image with the matching pack and core only. Use the same compiler and unchanged `harness/tools.toml`.
In the template checkout, run the tests below. The helper needs Python 3.11 or later on Linux or macOS.

```sh
cd runner
HARNESS_TEST_RUST_IMAGE=/opt/rust-tools \
HARNESS_TEST_RUST_SHA256="$(cat /etc/rust-tools.sha256)" \
HARNESS_TEST_GO_IMAGE=/opt/go-tools \
HARNESS_TEST_GO_SHA256="$(cat /etc/go-tools.sha256)" \
cargo test --locked --offline --test packs_e2e -- --ignored --nocapture tests::rust tests::go
```

Expect three passing cases. Each lists three named tools as `already installed`.
A partial pair, relative path or failed restore stops that case.
Both variables must be absent for a pack to use the ordinary source trial.
Run both paths before changing tool pins. The Cargo flag applies to the test build.
Use an isolated offline worker to rule out downloads by child commands.

## Trial

In seven fresh local checkouts on macOS, restore and the standard PR install took 0.70 to 0.74 seconds.
The median was 0.72 seconds. Two simultaneous jobs used separate checkouts. Neither invoked Cargo or curl.
The trial used existing binaries with matching pins. It tested reuse, not image provenance or hosted CI time.
A separate trial used substitute installers. A hit needed zero installations. A corrupt file required all three.
When Cargo failed, the installer returned exit code 4. In a temporary project the first PR held the setting.
The second added the restore before all four install steps across both workflows.

Run `python3 -B -m unittest tools.test_ci_tools` to test the helper. The installer trials ran separately.

Keep crate checks separate. In a three-crate trial, one package needed an undeclared dependency feature.
Clippy failed with E0425 on that package alone. A combined run passed because its sibling enabled the feature.

## Check a native compiler cache

Use this optional trial on a disposable Linux or macOS worker. Use trusted tools on an absolute PATH.
You need Python 3.11+, a C++ compiler and sccache with Unix socket support.

```sh
python3 -I -B tools/probe_native_cache.py --compiler c++
python3 -I -B tools/probe_native_cache.py --compiler c++ --direct
```

The first command sets `SCCACHE_DIRECT=false`. The second enables [preprocessor caching](https://github.com/mozilla/sccache/blob/v0.21.0/docs/Local.md).
Each starts a private local server. After eight matches and the planted error, the probe repairs the header.
It starts another server with a new socket and the same cache. The repair must hit.
The fresh and cached objects must both match the original.
Allow 15 seconds and 128 KiB of captured output per command.
Each object must fit in 1 MiB. Neither command uses the project's sources or remote cache settings.

| Exit | Action |
| --- | --- |
| 0 | All sample objects matched. Compare the real workload with a fresh build before rollout. |
| 1 | `CACHE-01` Reject this mode. Check the named mismatches and the planted compiler error. |
| 2 | `CACHE-02` Trial incomplete. Check the tool versions, hit counts and compiler. |

See the [path trial](../plans/active/production-readiness.md#can-a-cache-hit-change-a-native-object).
Keep shared caches off until you test the actual worker paths, access controls and cache outages.

### Try C++ caching in one Cargo step

Use a disposable Linux worker and a project that builds C++ with `cc`.
Start a private sccache server with `SCCACHE_DIRECT=false` and a unique `SCCACHE_SERVER_UDS`.
Use a fresh cache folder for each trial. Keep the same folder for repeats.
Confirm that the server answers before starting verification.

Merge these keys into the existing Clippy step for the trial. Preserve the compiler and flags.
This example uses GCC and the [CI settings](../packs.md#set-a-program-value-for-ci).

```toml
ci_env = { CXX = "sccache g++", SCCACHE_DIRECT = "false" }
env_passthrough = ["SCCACHE_SERVER_UDS"]
```

Run `harness verify fast --ci --step clippy` with a fresh build directory each time.
Compare with a run without the wrapper. Check the [object hashes, compiler errors and times](../plans/active/production-readiness.md#can-cargo-reuse-c-objects-after-a-server-restart).
Stop the server after each run. Keep cache credentials out of the project and job.
If the service cannot start, run the original step on a fresh worker. Keep the failure record.

## Find failed links in a scheduled run

Run `harness verify scheduled --ci` with the core `links-online` step in a clean Git checkout.
On failure, read the `FAIL` line in the job log. A focused run with `--step links-online` works too.

```text
FAIL      links-online: exited with 2. Link locations v1 <commit> <sha256> E4:1.1,3.1 T4:2.1
```

| Field | Meaning |
| --- | --- |
| commit | Git commit at the start of verification |
| sha256 | SHA-256 of the exact `links-online.stdout` bytes in the worker's run folder |
| E4 | Errors in entry 4 of the recursive Git tree, counting from 1 |
| T4 | Timeouts in the same file |
| 1.1,3.1 | Line 1 column 1 and line 3 column 1, as reported by Lychee |

A report with timeouts and no error does not fail the run (R-325). A server can stall the address of the worker.
The row is `REPORT    links-online: 2 timeouts, 0 errors. Link locations v1 <commit> <sha256> T4:1.1,2.1`.
The row needs QM-82 at the report stage and the shipped step. Decode it from `Link locations`. Check the links by hand if the row repeats.

### Decode one report locally

1. Save one complete failure line in `report.txt`. Start at `FAIL` or `Link locations`. Omit the timestamp.
2. Open a checkout at the reported commit. Run `harness link-locations < report.txt`.
3. Read the JSON. Each group gives the committed path, error or timeout, and line and column pairs.
   Keep the output local. It contains file names. Exit 0 means the decoder read the report.
   The original check still failed, or gave the REPORT row.

The decoder allows 2 seconds to read the saved line and 10 seconds for both Git calls.
Close a pipe after the line. Use `harness link-locations --help` for the command syntax.
The decoder reads the Git tree at that commit. It counts all entries, including symbolic links and submodules.
Only regular files can supply positions. Unsaved changes do not alter the tree.
For response details, run `harness verify scheduled --step links-online` at that commit.
Timing, order and server responses can change between runs.

| Format | Positions | Integrity |
| --- | --- | --- |
| v1 | Absolute line and column | No checksum of the displayed list. A cut at a valid position can go undetected. |
| v2 | First pair, then line differences. Omit an unchanged column. | Final SHA-256 covers the text from `Link locations` through the last position. |

Example v2 group `E4:1.1,2,0.7,0` gives positions `1.1`, `3.1`, `3.7` and `3.7`.
Each file and result type starts a new group. Both formats keep the checksum of the original stdout.
Compare that checksum only with the original bytes. Neither checksum authenticates the source.

The runner requests JSON only for the supported CI step. It uses v2 when v1 exceeds 4,096 bytes.
The display accepts up to 8 MiB of JSON, 1,024 positions and 4,096 bytes of location text.
A dirty checkout, missing position, untracked source, inconsistent count or exceeded limit gives
`Link locations unavailable`. The normal limit on failed rows still applies.
Custom tools, formats and parsers keep their usual output. Treat their logs as private.
