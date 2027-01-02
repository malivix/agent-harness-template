# Reuse the runner and the tools in CI

Status: Proposed
Owner: agent
Date: 2026-12-23

Without this guide, generated CI builds the pinned runner and installs the pinned tools.
Every option here keeps the standard installer and all checks. R numbers are [rulings](../rulings.md). The [threat model](../../THREATS.md) names what each helper trusts.

| Need | Section |
| --- | --- |
| An unclear or failed run | [Diagnosis](#diagnose-a-stopped-ci-run), [result](#read-the-result), [failed links](#find-failed-links-in-a-scheduled-run) |
| A run that reached its time limit | [Time limit](#set-the-time-limit-of-a-run) |
| A valid `Cargo.lock` after a merge | [Rust merge](#check-a-rust-merge-before-a-long-build) |
| Setup commands for some jobs | [Setup by job](#select-setup-by-job) |
| A faster or stricter runner install | [Runner options](#choose-how-ci-gets-the-runner), [`runner-miss`](#check-a-worker-before-ci) |
| A faster tool install | [Tool options](#choose-how-ci-gets-the-tools) |
| Faster builds | [Compiler cache](#use-a-rust-compiler-cache), [build folder cache](../../packs/standards/docs/harness.md#123-ci-caches), [more jobs](../../packs/standards/docs/harness.md#12-ci-layout) |
| A release of this template | [Release](#publish-a-versioned-release) |

## Change a CI setting

1. Upgrade the runner first. An older runner rejects an unknown key.
2. Edit `harness/project.toml` through [two pull requests](README.md#5-the-owners-job). The version, commit ID and digests of the runner need [only one](README.md#upgrade-the-runner).
3. Run `harness sync`. Review the workflow and run `actionlint .github/workflows/ci.yml`.

Set `HARNESS_*` variables on the worker. The helpers need Python 3.11 or later on Linux or macOS.
`$template` is the absolute path of a clean, trusted template clone at the reviewed `runner_rev`.

## Diagnose a stopped CI run

| Symptom | Action |
| --- | --- |
| The template clone asks for a username | Give the worker read access to `[harness] template_repo`, or use a [mirror](#require-a-verified-runner). |
| A clean checkout has generated drift | Compare the revision in `harness --version` with the trusted `runner_rev`. Install that revision before `harness sync`. |
| `pr-inputs` stops verification | The checkout or target branch changed. Retry in a fresh checkout that no other process uses. |
| `gate.json` says that all passed, but the job fails | The checks of the default branch failed. Read the last line of the log. |
| `warning: <check>: broke` | A check that only reports did not finish. It fails nothing. Its log says why. |
| Exit code 4 | A pinned tool is missing. Only its checks did not run. Run `harness tools install`. |
| CI is down | Run `HARNESS_CI_UNAVAILABLE=1 harness verify --ci` locally. Checks that only CI runs then give no result (R-258). Check the same commit in CI later. |

`harness doctor` cannot confirm what a worker can reach. An old pass does not prove the current merge preview or [review state](../../packs/standards/docs/harness.md#122-owner-approval-at-the-head-commit).

## Read the result

The last line of the log names each failed check. A pull request has one last line for both passes. A problem that the checks of the default branch found has the note `found by the checks of <branch>`. All that those checks printed is in `<scratch>/merge-base.log`. The state of every check is in `gate.json` of the run folder, and its time in `timing.json`.

In GitHub Actions, `harness verify --ci` adds the result to the job summary and marks up to ten errors with locations. Open the run folder for the full list. A check with no location still appears in the log.

A passing `protected-diff` can still list files for review (R-286). The log shows at most ten. Without the gate log, review the entire diff.

## Set the time limit of a run

A run stops after 3600 seconds. The result then names what was stopped and what did not run. A check that must pass has no limit of its own, so a cold build has the time that it needs. To change the limit, set 1 to 21600 seconds:

```toml
[repo]
run_limit_s = 5400
```

A branch can change it for its own run. The job in CI gets an hour more for its setup. The slow steps are in `timing.json` in the run folder. To find a test that hangs sooner, set a limit for each test in your test runner.

## Check a Rust merge before a long build

Two valid branches can merge into an invalid lockfile (R-253).

1. In a **disposable clone** with the pinned toolchain and a filled Cargo cache, check out the target commit. Set `BASE` and `HEAD_SHA` to the full target and pull request commit IDs.
2. Run this at the root. For a nested workspace, add `--manifest-path`.

   ```sh
   set -eu
   test "$(git rev-parse HEAD)" = "$BASE"
   changes=$(git status --porcelain)
   test -z "$changes"
   git merge --no-commit --no-ff "$HEAD_SHA"
   test "$(git rev-parse MERGE_HEAD)" = "$HEAD_SHA"
   cargo metadata --locked --offline --format-version 1 >/dev/null
   ```

3. For `no matching package named`, check the name and fill the cache. For `cannot update the lock file`, merge the target into the branch and repair the lockfile.
4. Delete the clone. Repeat if either commit changes.

## Select setup by job

`[ci] setup` runs in every job. The lines of `setup_fast` and `setup_full` run after it, in the jobs that check a change and not in the scheduled one (R-296).

## Choose how CI gets the runner

| Option | Use it when | Set |
| --- | --- | --- |
| Source build (default) | The build time is acceptable | `template_repo` and a full `runner_rev` in `[harness]` |
| Release binary | You use a published version | The [TOML asset](../../RELEASE.md#ci-without-a-runner-build) |
| [Native copy](#reuse-the-installed-runner) | Your workers hold one revision | `runner_fingerprint`, `HARNESS_RUNNER_FILE` |
| [Compressed copy](#restore-a-compressed-runner) | The same, or a private store | Also `runner_archive = "file:HASH"` |
| [Worker directory](#run-two-runner-revisions-on-one-worker) | An upgrade needs two revisions | `HARNESS_RUNNER_DIR` |
| `github:HASH` | The owner published `HASH.gz` on the `runner-cache` release of `malivix/agent-harness-template` | `runner_fingerprint`, `runner_archive` |

- Leave `[ci] install_harness` and `[harness] crate_dir` empty.
- A fingerprint covers one build for one OS and CPU. Change it together with `runner_rev`.
- After a miss, CI builds from source. A green build can hide a miss: look for `restored the pinned runner` in each install log.
- `runner-miss: no verified runner (download)` names why the file did not arrive, such as `the server answered HTTP 503`. A fault of the network is tried three times. A file with a wrong checksum is refused at once and never asked for again.
- To go back to the source build, clear `runner_fingerprint` and `runner_archive`.
- Clone, restore and build share 30 minutes. The source build skips optimization, so also measure verification.

### Reuse the installed runner

1. On a trusted worker with the OS, CPU and system libraries of CI, run this in a fresh template clone at `runner_rev`:

   ```sh
   set -eu
   rev=$(git rev-parse HEAD)
   image=$(mktemp -d)
   (cd runner && cargo install --locked --path . --bin harness --root "$image")
   python3 -I -B tools/ci_runner.py "$rev" --fingerprint "$image/bin/harness"
   ```

2. Put the executable in a read-only worker image. Set `HARNESS_RUNNER_FILE` to its absolute path.
3. Set `[ci] runner_fingerprint` to the digest. Keep the builder away from pull request jobs.

### Restore a compressed runner

1. After the build above, run this. `$store` is an existing absolute folder on a local disk with hard links.

   ```sh
   python3 -I -B tools/ci_runner.py "$rev" --stage "$image/bin/harness" "$store"
   ```

2. Copy the two printed pins to `[ci]`. Set `HARNESS_RUNNER_FILE` to the path of `HASH.gz`.

### Run two runner revisions on one worker

1. Stage the new build as above. Copy the old file unchanged into the same folder. Name an archive `HASH.gz` and a native copy by its `runner_fingerprint`.
2. Make the folder read-only for jobs. Set `HARNESS_RUNNER_DIR` to its absolute path. It wins over `HARNESS_RUNNER_FILE` (R-255), which older helpers still need.
3. Test both revisions with their own pins. Then change the pins.
4. Keep the old files until the last old job and the rollback window end.

### Check a worker before CI

Run this in the project with the account and environment of the job (R-269). It downloads and runs nothing.

```sh
python3 -I -B "$template/tools/ci_runner.py" --check-image harness/project.toml
```

Expect `runner-image: local copy matches the project pins`. Otherwise follow the `help:` line after `runner-miss`.

### Require a verified runner

With `[ci] require_runner_binary = true`, a miss stops setup (R-254).

1. Confirm that every worker restores the build.
2. For a private template, set `HARNESS_TEMPLATE_MIRROR` to the absolute path of a read-only Git repository with the commit.
3. To roll back, confirm that workers can clone `template_repo`, then set `false`. Keep the binary until that change merges.

Without this key, CI ignores the mirror. Map the URL in the Git configuration of the worker:

```ini
[url "file:///worker/template.git"]
    insteadOf = https://example.org/team/private-template.git
```

### Delay Rust setup

With `rust_on_runner_miss = true`, a job without other need for Rust installs it only after a miss (R-270). It needs a `runner_fingerprint` and a `timeout` command with `-k` on the worker.

By default, every job installs Rust. With these keys:

| Job | `require_runner_binary` | `rust_on_runner_miss` |
| --- | --- | --- |
| Upgrade check | No Rust | On a miss |
| The checks, with no Rust pack and `rust_components = []` | No Rust | On a miss |
| All others | Rust | Rust |

If a custom tool needs Cargo, supply it on the worker.

### Restore only the template tools

With a required binary, all jobs except the upgrade check can skip the template clone (R-257).

1. Check that no setup command needs other template files.
2. On isolated workers, set `HARNESS_TEMPLATE_MIRROR` to a read-only **bare** mirror and `HARNESS_TEMPLATE_TOOLS_ONLY=1`.
3. Expect `restored pinned tools without a clone` in each job. To go back, set `0`.

## Choose how CI gets the tools

Add one single-quoted restore command to `[ci] setup`, after the steps for Python, curl and the toolchain. Use only one, because each creates the whole `.harness/tools` folder.
Each command starts with `python3 -I -B "$RUNNER_TEMP/harness-runner/tools/`.

| Option | Tools | Rest of the command |
| --- | --- | --- |
| [Releases](#use-publisher-releases-on-linux), Linux | `cargo-deny`, `cargo-llvm-cov`, `cargo-nextest`, scheduled Lychee | `ci_releases.py" --download`, or `--archives /opt/releases` for local files |
| [Rust image](#prepare-a-tool-image) | The first three | `ci_tools.py" /opt/rust-tools --expect "$(cat /etc/rust-tools.sha256)"` |
| [Go image](#prepare-a-tool-image) | `golangci-lint`, `gotestsum`, `govulncheck` | `ci_tools.py" --pack go /opt/go-tools --expect "$(cat /etc/go-tools.sha256)"` |
| [Go image and releases](#restore-go-tools-and-lychee-together) | Go tools and Lychee | One item |

The installer then checks these tools and installs the rest. After a miss, it uses the normal source.

### Use publisher releases on Linux

1. In the project root, write a patch for the worker CPU (`x86_64` or `aarch64`):

   ```sh
   work=$(mktemp -d)
   python3 -I -B "$template/tools/plan_ci_releases.py" x86_64 "$work/tools.patch"
   ```

2. Review the hashes. Run `git apply --check "$work/tools.patch"`, then `git apply "$work/tools.patch"`.
3. If a setup step provides Python or curl, move the download after it.
4. Repeat step 1 with a new file name. Expect `release setup already present`.

By hand, set `sha256` in the Cargo tables of `harness/tools.toml` to the `binary` hashes of the [catalog](../../tools/ci_releases.toml). A worker with another CPU, version or source gets a miss.

### Share downloads between jobs

Set `HARNESS_RELEASE_CACHE` to an existing absolute folder without links, outside the checkout, template and job folders. It serves tool and runner downloads.
Share it only between jobs of equal trust. Nothing removes old files.

### Prepare a tool image

1. On a trusted builder with the OS, CPU and compiler of the workers, run this in a fresh project checkout. For Rust, use `--pack rust`.

   ```sh
   harness tools install --skip-scheduled
   python3 -I -B "$template/tools/ci_tools.py" --pack go .harness/tools/bin --fingerprint
   ```

2. Put the three executables in a read-only image folder and the digest in a separate trusted file.
3. Add the restore command. Expect `restored three Go pack tools. Run the normal installer.` and three `already installed` lines.

The digest also covers all of `harness/tools.toml` and the compiler. After a change, build again.
On a miss, `--expect` lets the installer continue and `--require` stops setup (R-261). A malformed digest always stops.

### Keep two tool sets during an upgrade

1. Above, use `--stage "$store"` in place of `--fingerprint` (R-272). Choose the [store](#restore-a-compressed-runner) as for the runner.
2. Save the printed digest separately. Give each job the digest of its project revision as `pin`.
3. Restore with `ci_tools.py --pack go "$store/$pin" --require "$pin"`.
4. Keep the old folder until its jobs finish. Never edit a stored file, because folders share files.

### Restore Go tools and Lychee together

Set the Lychee `sha256` before you compute the Go digest. Put this item after the Go setup (R-285):

```toml
'set -- --download; if [ -f /etc/go-tools.sha256 ]; then set -- "$@" --go-tools /opt/go-tools "$(cat /etc/go-tools.sha256)"; fi; python3 -I -B "$RUNNER_TEMP/harness-runner/tools/ci_releases.py" "$@"',
```

In the scheduled log, also expect `staged 1 releases. Run the normal installer.` For a local test, add `--scheduled`.

## Use a Rust compiler cache

Generated jobs configure none (R-220). An isolated worker can supply one, such as sccache.

1. Give each job a private temporary folder at the same absolute path. Keep the checkout, registry and compiler paths equal.
2. Set `CARGO_INCREMENTAL=0` on the worker and pass the needed names. Add `SCCACHE_DIR` for a disk cache. Pass no credentials.

   ```toml
   [repo]
   env_passthrough = ["RUSTC_WRAPPER", "SCCACHE_SERVER_UDS", "CARGO_INCREMENTAL", "CARGO_BUILD_JOBS"]
   ```

3. For the merge-base runner, set the wrapper in `$CARGO_HOME/config.toml`, because that build ignores `RUSTC_WRAPPER`. Let no pull request code write to that cache.
4. Run the full check twice and compare the cache hits. Confirm that a planted compile error still fails.

## Find failed links in a scheduled run

```text
error[links-online]: `lychee` ended with exit code 2: 1 timeout, 2 errors
  | docs/guide.md:1:1
  | docs/guide.md:3:1
  | docs/guide.md:2:1 (timeout)
  = note: full log: .artifacts/verify/<time>/links-online.log
  = help: correct the link at each position; the log holds its URL and status
```

The log shows the first 20 positions as `path:line:column`. For the whole list, download the artifact `verify-logs-scheduled` of the run and open `links-online.log`. GitHub keeps it for seven days.

Timeouts alone give a warning (R-325). Check those links by hand if it repeats.
After `the places of the links are not known`, read the same log, or run `harness verify links-online` at that commit.

## Prepare a runner bundle

1. Run [Runner bundles](../../.github/workflows/runner-bundles.yml) on a reviewed commit with empty inputs. Artifacts last seven days.
2. Check the commit, target and `manifest.json`. Compare `SHA256SUMS` with the job log and run `sha256sum -c SHA256SUMS`. This does not prove who built the files.
3. Test the binary on your oldest worker. Put `HASH.gz` on the [worker](#restore-a-compressed-runner) and `pins.toml` in the project.
4. For public use, the owner publishes `HASH.gz` on the `runner-cache` release. Verify it before you change `file:` to `github:`.

## Publish a versioned release

Only the owner publishes, from a reviewed commit on `main` (R-293).

1. Align `VERSION`, `harness/project.toml`, `template/harness/project.toml`, `runner/Cargo.toml` and its lock, each `pack.toml`, `RELEASE_VERSION` in `tools/ci_runner.py`, [RELEASE.md](../../RELEASE.md) and the [changelog](../../CHANGELOG.md).
2. After green CI on `main`, create an annotated tag `vMAJOR.MINOR.PATCH`. Push only that tag.
3. Wait for the build, assemble and attest jobs. In a clean checkout of the tag, run:

   ```sh
   gh run download RUN_ID -p "harness-*" -D downloads
   python3 -I -B tools/release_assets.py TAG downloads assets
   ```

4. Compare `assets/` with the `release-COMMIT` artifact. Inspect the manifest and pins. Test an installation in a fresh project.
5. Download `provenance-COMMIT` and verify each file as RELEASE.md says. Copy `provenance.jsonl` into `assets/`.
6. Run `gh release create TAG --verify-tag --draft --title TAG --notes-file NOTES assets/*`. Download the draft and compare every file.
7. Publish after review. Verify the download and run generated CI with the release pins.

Never move a tag or replace a published file: use a new version. To test a workflow fix, start the workflow on `main` with `release_tag` and `release_commit`. Use a tag after `v0.4.0`: older ones expect five builds. Only a tag push signs a release.

## Update the release catalog

1. Compare each source, tag and file name with the publisher. Verify the [asset digest](https://docs.github.com/en/rest/releases/assets) before you open an archive.
2. Check the executable hash and version on each platform. Review both hashes in the pull request.
3. Run `python3 -B -m unittest tools.test_plan_ci_releases tools.test_ci_releases tools.test_ci_tools` and read the [Linux install trial](../../.github/workflows/linux-install.yml).
