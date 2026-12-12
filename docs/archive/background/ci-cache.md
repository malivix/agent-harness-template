# CI caches on the self-hosted runners

Background research from the nexo project, dated 2026-11-30; kept unchanged. Links to nexo files may not resolve.

Date: 2026-11-30
Recheck: 2027-02-28
Scope: caches and build settings for the `fast`, `full` and `scheduled` jobs on the self-hosted `ghaaf-ci` runners. Gate steps, their order and their programs are out of scope.
Status: research note, **Proposed**. The design below is the author's choice. The owner can change it.

1. Question: which caches and build settings cut the wall time of nexo CI without a weaker check or a stale result?
2. Class: Small choice. Three sources at least, with a search log.
3. Criteria: (a) every gate step still runs on the code under test; (b) no pull request can write a cache that main or another pull request restores; (c) a cached file never makes cargo skip a changed workspace crate; (d) the per-job wall time drops.
4. Decision: the cache steps of `.github/workflows/ci.yml` and `scheduled.yml`, and [harness.md section 15.3](../../../template/docs/standards/harness.md#123-ci-caches).
5. Out of scope: splitting or reordering gate steps, a remote sccache store, and ephemeral runners.

## How to read this

`[V]` means the claim was checked in this session against the named source or a command run here. `[U]` means unverified. Versions and commit SHAs come from the GitHub API on 2026-11-30. Baseline times come from CI run 46327076485 through `gh api repos/ghaaf-labs/nexo/actions/runs/46327076485/jobs` and the run log.

## Terms

| Term | Meaning |
| --- | --- |
| cache scope | The branch or merge ref that a GitHub Actions cache entry belongs to. |
| cache poisoning | A run writes a cache entry that a more trusted run later restores and executes. |
| workspace crate | A package of this workspace, as opposed to a registry dependency. |
| fingerprint | Cargo's record of what a built unit depended on, used to decide whether to rebuild it. |
| merge-base build | The release build of `xtask` and `harness-guard` at the merge base, which `verify --ci` runs as the gate. |
| outer xtask build | The debug build of `xtask` that `cargo xtask` itself makes before any gate step. |

## Answer first

1. Cache `.harness/tools` with `actions/cache`, keyed on the pins with no partial match, and save it only on a push to main. This removes the 193 s cold install. [V] for the baseline time.
2. Restore the registry and the built dependencies with `Swatinem/rust-cache`, saving only on a push to main. It never caches workspace crates, so the code under test always builds. [V]
3. Set no profile or incremental variable for the gates. A gate step clears its environment, so such variables reach only the outer xtask build. [V: `xtask/src/verify/run_step.rs`]
4. rust-cache exports `CARGO_INCREMENTAL=0`. Each `cargo xtask` step sets it back to `1`, so xtask is not built twice. [V: rust-cache source and a local run]
5. Keep the merge-base build cold. Caching its dependencies saves about a third of it, and caching the binary would change the gate's trust statement. Inference.

## Findings

### Baseline

- Run 46327076485 took 5 min 52 s for `fast` and 5 min 56 s for `full`. `tools install` took 193 s in each job. [V: jobs API]
- Inside `tools install`, cargo-deny took 67 s, cargo-llvm-cov 35 s and cargo-nextest 77 s to build. [V: run log]
- `verify fast --ci` took 130 s and `verify full --ci` 154 s. Each held a merge-base build of 33.2 s and 33.4 s. [V: run log]
- The full gate pass ran `test-integrity` in 23.4 s, `test-all` in 24.6 s and `diff-coverage` in 26.0 s. A report-only branch pass followed, since that branch changed the harness. [V: run log]

### GitHub Actions cache scope

- A run can restore caches of its own branch or of the default branch. It cannot restore caches of child or sibling branches. [V: GitHub dependency caching docs]
- A pull request run creates its cache for the merge ref `refs/pull/.../merge`. The base branch and other pull requests cannot restore it. [V: GitHub dependency caching docs]
- `pull_request` and `pull_request_review` runs both use `refs/pull/N/merge` as `GITHUB_REF`. A `schedule` run uses the default branch. [V: GitHub events docs]
- Cache contents are not signed or verified. An extracted cache can change files that a later step runs. [V: GitHub dependency caching docs]
- The limit is 10 GB per repository. Entries not used for 7 days are removed. [V: GitHub dependency caching docs]
- Branches are the security boundary of the Actions cache. A job with code execution can write cache entries without the save step, through the runtime token. [V: Khan, cache poisoning post]
- Since January 2025, a job can no longer write to the cache after it finishes. [V: Khan, cache poisoning post, update note]
- `actions/cache/restore` sets `cache-hit` only for an exact key match. [V: actions/cache restore README]

### Swatinem/rust-cache v2.9.3

- It caches `~/.cargo` (bin, registry, git) and `./target`. The key holds the job id, the rustc version, matching environment variables and hashes of `Cargo.lock`, the manifests, `rust-toolchain.toml` and `.cargo/config.toml`. [V: README]
- Workspace crates are not cached, unless `cache-workspace-crates` is set. [V: README; `src/save.ts` at d1527c8f]
- `save-if` decides whether the post step saves. The default is `true`. [V: README; `src/save.ts`]
- The restore step always exports `CARGO_INCREMENTAL=0`. [V: `src/restore.ts` at d1527c8f]
- Before a save, it removes `~/.cargo/credentials.toml`, unused `registry/src` folders, unused `.crate` files and unused git checkouts from the live `~/.cargo`. [V: `src/cleanup.ts` at d1527c8f]
- `cache-bin: "false"` stops it from removing files that were in `~/.cargo/bin` before the run. The README names long-running self-hosted runners as the case for it. [V: README]
- On a partial key match, it removes restored target files older than one week before the build. [V: `src/restore.ts`, `src/cleanup.ts`]
- v2.9.3 was published 2026-10-20, at commit d1527c8f67ef9af357290475d4af4b0fab8f12e0. Its tag is annotated. [V: GitHub API]

### Cargo freshness

- The fingerprint holds the rustc version, the profile, the features and `RUSTFLAGS`. Registry dependencies do not track file times. [V: cargo `src/compiler/fingerprint/mod.rs`]
- For workspace units, cargo compares the file time of each source with the dep-info file. A source newer than the dep-info makes the unit dirty. [V: cargo fingerprint docs]
- The same docs call file time tracking "notoriously imprecise and problematic". [V: cargo fingerprint docs]
- `CARGO_INCREMENTAL` overrides the `incremental` profile setting. Incremental builds apply only to workspace members and path dependencies. [V: cargo profiles docs]
- The `dev` profile defaults to `debug = true` and `incremental = true`. The `test` profile inherits `dev`. [V: cargo profiles docs]
- `CARGO_INCREMENTAL=0` and an unset variable give different artifact hashes for workspace crates. A build after a switch compiles `xtask` and `harness-guard` again. [V: local run, `cargo build -v -p xtask`]
- `CARGO_INCREMENTAL=1` and an unset variable reuse the same artifacts. [V: local run, both builds `Fresh`]
- The self-hosted runners export `RUSTC_WRAPPER=sccache`. sccache refuses a build with `CARGO_INCREMENTAL=1`, so each `cargo xtask` step also sets `RUSTC_WRAPPER` empty. A gate step drops the wrapper too. [V: CI run 46420387198]

### The nexo harness

- A gate step clears its environment and keeps only `PATH`, `HOME`, `CARGO`, `CARGO_HOME`, `RUSTUP_HOME`, `RUSTUP_TOOLCHAIN`, `CARGO_TARGET_DIR`, `TMPDIR`, a few Windows names and `GITHUB_*` in CI. [V: `xtask/src/verify/run_step.rs`]
- The merge-base build drops every `CARGO_*` variable except `CARGO_HOME`, and every `RUSTC*`, `RUSTDOC*`, `RUSTFLAGS` and `RUSTUP_TOOLCHAIN`. [V: `xtask/src/commands/verify/base_run.rs`]
- The merge-base worktree sits at `RUNNER_TEMP/ci-base`, with its target inside it. The run removes that worktree before and after the build. [V: `base_run.rs`]
- `tools install` skips a tool when its binary hashes to the record in `.harness/tools/sha256/<key>` and reports the pinned version. Install writes that record itself. [V: `xtask/src/commands/tools_install.rs`]
- `harness/tools.toml` holds no SHA-256 for the three cargo-installed tools. Only a binary row with a URL needs one. [V: `harness/tools.toml`]
- On this laptop, a cold release build of `xtask` and `harness-guard` took 18.6 s. With dependencies built and workspace sources touched, it took 12.5 s. [V: local run, `/usr/bin/time`]

### sccache

- The local disk cache lives in `SCCACHE_DIR`, 10 GB by default. Only one sccache server may use it at a time, or builds fail spuriously. [V: sccache `docs/Local.md`]
- sccache cannot cache crates that call the linker: `bin`, `dylib`, `cdylib` and `proc-macro`. [V: sccache README]
- By default, absolute paths must match for a hit. [V: sccache README]

### cargo-nextest archives

- `cargo nextest archive` writes the test binaries, build script output and metadata to a `.tar.zst`. `nextest list` and `nextest run` read it with `--archive-file`. [V: nextest archiving docs]
- The target machine needs the same source revision. The archive holds no source. [V: nextest archiving docs]

### GitHub self-hosted runners

- A self-hosted runner can be persistently compromised by untrusted code in a workflow. [V: GitHub secure use reference]
- GitHub docs give no precedence between a `GITHUB_ENV` variable and a step's `env`. CI run 46420387198 showed that the step's `env` wins. [V: run log]

## Inferences

Inference: the tools cache passes criteria (a) to (c). The key changes with every pin, so a changed pin never restores an old tool. `tools install` still runs and still probes each version.

Inference: the SHA-256 record guards against a changed file on the runner, not against a bad cache. The record travels in the same cache entry. So cache scope is the control: only a push to main saves, and only reviewed code runs there. That holds only when the save reads no folder an earlier job could change. The runners keep `~/.cargo` between jobs, so each cargo step sets `CARGO_HOME` to the job's own temp folder.

Inference: `save-if` alone is not the security boundary. A pull request job could write a cache through the runtime token. But it writes only to its own merge ref, which main and other pull requests never read. `save-if` keeps pull request runs from filling the 10 GB limit.

Inference: a `CARGO_TARGET_DIR` on the runner's disk, kept across jobs, fails criteria (b) and (c). A pull request build would write artifacts that a later main build on that runner reads. The runner also keeps its checkout, so an unchanged file keeps an old file time. A cached workspace crate newer than that time would look fresh to cargo.

Inference: a local sccache store fails criterion (b) for the same reason. It is also one store per runner, and the README warns against concurrent servers. It cannot cache the `xtask` binary, the largest unit.

Inference: rust-cache passes criterion (c) because it never caches workspace crates. Registry dependencies are keyed by version and checksum, not file time.

Inference: workflow `CARGO_PROFILE_*` or `CARGO_INCREMENTAL` values cannot change what a gate measures. The gate steps never see them. They would only split the outer xtask build from the step builds, as the local run showed.

Inference: setting `CARGO_INCREMENTAL: "1"` on each `cargo xtask` step undoes rust-cache's export. The outer xtask build then matches the gate step builds, which run with no such variable.

Inference: a nextest archive would need a build job that `fast` and `full` wait for. That puts a build in series before both jobs, and the gate steps own the nextest call. Rejected.

Inference: `fast` and `full` should stay two parallel jobs on two runners. One shared build would run them in series and raise the wall time.

Inference: caching the dependencies of the merge-base build would save about a third of its 33 s, from the laptop ratio. It needs an xtask change, because the worktree and its target are removed first. Caching the gate binary by merge-base SHA would skip the build. But then the gate is a file from a cache, which changes the trust statement of [harness.md section 15.1](../../../template/docs/standards/harness.md#121-merge-base-checks). Deferred.

Inference: a pull request run reads main's caches only. Until main has run once with this design, a pull request run is cold for both caches.

## Open questions

- Does a step's `env` beat a `GITHUB_ENV` value? Yes. In CI run 46420387198, sccache refused the step's `CARGO_INCREMENTAL=1` over rust-cache's exported `0`.
- The warm wall time of each job. Measured on the pull request runs after main saves its first cache.

## Sources

- GitHub docs, dependency caching reference: https://docs.github.com/en/actions/reference/workflows-and-actions/dependency-caching, read 2026-11-30.
- GitHub docs, events that trigger workflows: https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows, read 2026-11-30.
- GitHub docs, secure use reference: https://docs.github.com/en/actions/reference/security/secure-use, read 2026-11-30.
- GitHub docs, workflow commands: https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-commands, read 2026-11-30.
- GitHub docs, use variables: https://docs.github.com/en/actions/how-tos/write-workflows/choose-what-workflows-do/use-variables, read 2026-11-30.
- actions/cache restore README: https://github.com/actions/cache/blob/main/restore/README.md, read 2026-11-30. Release v6.1.0 at 55cc8345863c7cc4c66a329aec7e433d2d1c52a9 from the GitHub API, read 2026-11-30.
- Swatinem/rust-cache README: https://raw.githubusercontent.com/Swatinem/rust-cache/master/README.md, read 2026-11-30.
- Swatinem/rust-cache `src/restore.ts`, `src/save.ts`, `src/cleanup.ts` and `src/config.ts` at d1527c8f67ef9af357290475d4af4b0fab8f12e0, through the GitHub API, read 2026-11-30.
- Adnan Khan, "The Monsters in Your Build Cache": https://adnanthekhan.com/2024/05/06/the-monsters-in-your-build-cache-github-actions-cache-poisoning/, read 2026-11-30.
- sccache local storage docs: https://raw.githubusercontent.com/mozilla/sccache/main/docs/Local.md, read 2026-11-30.
- sccache README: https://raw.githubusercontent.com/mozilla/sccache/main/README.md, read 2026-11-30.
- cargo-nextest archiving docs: https://nexte.st/docs/ci-features/archiving/, read 2026-11-30.
- Cargo book, profiles: https://doc.rust-lang.org/cargo/reference/profiles.html, read 2026-11-30.
- Cargo book, build cache: https://doc.rust-lang.org/cargo/reference/build-cache.html, read 2026-11-30.
- Cargo source, `src/compiler/fingerprint/mod.rs`: https://raw.githubusercontent.com/rust-lang/cargo/master/src/compiler/fingerprint/mod.rs, read 2026-11-30.
- CI run 46327076485 of this repository, jobs API and log, read 2026-11-30.
- `xtask/src/verify/run_step.rs`, `xtask/src/commands/verify/base_run.rs`, `xtask/src/commands/tools_install.rs` and `harness/tools.toml` at origin/main 675919e, read 2026-11-30.

## Search log

- 2026-11-30: fetched the rust-cache README, then its `src` files at the v2.9.3 commit through the GitHub API.
- 2026-11-30: GitHub docs on dependency caching, events, secure use, workflow commands and variables.
- 2026-11-30: the Khan post on GitHub Actions cache poisoning, fetched by its known address. No search engine was used.
- 2026-11-30: sccache README and `docs/Local.md`; nextest archiving docs; Cargo book profiles and build cache.
- 2026-11-30: the cargo fingerprint module. The `nightly-rustc` page and the old source path gave 404, and the GitHub tree listing gave the new path.
