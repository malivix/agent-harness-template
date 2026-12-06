# Performance, build and binary measures for the agent harness

Background research from the nexo project, dated 2026-11-28; kept unchanged. Links to nexo files may not resolve.

Status: research notes, 2026-11-28
Scope: machine checks for speed, memory, binary size, build time, dependencies and async hygiene. Every check runs through `cargo xtask`. This note extends `rust-quality.md`, which has no performance section.

## How to read this

- **[V]** means verified this session in a primary source: the crates.io API, the GitHub API, the tool's own docs, or the local clippy clone. The source is named.
- **[U]** means UNVERIFIED. It comes from recall or from a page that did not answer the question. Treat it as an open question.
- "crates.io date" is the publish date of the newest version from the crates.io versions API [V]. "Last push" is `pushed_at` from the GitHub API [V].
- "Maintained" means a push or release in the last 6 months. This is my rule, not a standard.
- Numbers called "start value" are my proposals. Each one says so.

Terms used below:

- **Instruction count (Ir):** the number of machine instructions a program executes, counted by a simulator or a CPU counter. It ignores time.
- **Wall time:** elapsed real time, as a stopwatch measures it.
- **RSS:** resident set size, the physical memory a process holds. Peak RSS is its largest value during the run.
- **Ratchet:** a stored baseline that may only move in the good direction. A change that improves the number rewrites the baseline. A change that worsens it fails.
- **Report-only:** the check writes a number to the report and never fails the build.

## 1. Core principle: gate on deterministic counts, report wall time

This principle decides most rows below, so it comes first.

**Evidence.**

- Wall time on shared machines varies a lot. Laaber, Scheuner and Leitner measured microbenchmarks on AWS, GCE and Azure. Coefficients of variation ranged from 0.03% to over 100%. They could detect slowdowns of 10% or less only when test and control ran on the same instance in random order. Source: Empirical Software Engineering 24(4), 2019, doi 10.1007/s10664-019-09681-1 [V abstract via search].
- Setup details bias results. Mytkowicz, Diwan, Hauswirth and Sweeney showed that environment size and link order change measured speed on every machine and compiler they tried. Source: ASPLOS 2009, doi 10.1145/1508244.1508275 [V abstract via search].
- Instruction counts have low noise. The rustc-perf maintainers report that for a no-op change most instruction-count results sat within plus or minus 0.2%, with outliers at +1.3% and -1.1%. Wall time outliers reached -8.9% and +9.7%. Source: internals.rust-lang.org thread 9815, 2019 [V via search summary]. The thread is from 2019; whether rustc-perf still defaults to `instructions:u` is [U].
- Instruction counts miss cache misses, branch mispredictions and slow instructions such as division. The same thread admits this [V]. CodSpeed's simulation mode adds a cache model for this reason (section 3.3).

**Rule for this project.**

1. A gate that fails a PR uses a count that does not depend on the machine: instructions, allocations, bytes, dependency count, file size.
2. Wall time and RSS are report-only on shared CI runners. They gate only against a wide absolute budget that catches gross failures, such as a 10x startup slowdown.
3. Every relative gate compares the PR against the `main` baseline built on the same runner image in the same job. Never compare against numbers from a different machine.
4. Every gate threshold sits above the measured noise floor. Measure noise first by running the suite twice on an unchanged commit. Set the threshold at no less than 3 times the largest change seen. This is a start rule, not a published number.

## 2. Measures

Each measure lists eight fields:

1. what it measures and the formula;
2. what it predicts and its weaknesses, with a source;
3. the tool, its repository, version, date, and whether it is maintained;
4. how `cargo xtask` calls it and what machine output it gives;
5. the threshold and its source;
6. tier: fast (every edit, under about 30 s), full (before a commit or PR), scheduled (nightly or weekly);
7. gate or report-only, and why;
8. how an agent could game it, and the counter-measure.

### 2.1 Instruction count per benchmark

1. **Measures:** Ir per benchmark function, counted by Valgrind Callgrind. Delta = (Ir_PR minus Ir_main) divided by Ir_main.
2. **Predicts:** CPU work done by the code path. It tracks wall time closely for CPU-bound code (section 1). **Weakness:** blind to cache and memory effects, I/O, syscalls, and lock contention. Valgrind runs code 10 to 50 times slower [U, recall].
3. **Tool:** Gungraun, the renamed successor of iai-callgrind. `https://github.com/gungraun/gungraun`. Crate `gungraun` 0.20.0, crates.io date 2026-09-26; docs.rs badge shows 0.20.1 [V]. Last push 2026-11-28; maintained [V]. The old `iai-callgrind` repo redirects to it; `iai-callgrind` 0.16.1 (2025-07-30) is frozen [V]. Needs Valgrind; it does not run on Windows [V guide]. Valgrind on macOS arm64 is not supported upstream [U], so this runs only on Linux CI.
4. **xtask:** run `cargo bench -p <crate> --bench <name> -- --save-baseline=main` on the base commit, then `--baseline=main` on the PR. Machine output: `--output-format=json` (one JSON object per line) or `--save-summary=json`, which writes a `summary.json` per benchmark [V guide]. Schema `summary.v7.schema.json` for 0.20.0 and later; the `gungraun-summary` crate gives typed structs and `gungraun_summary::v7::parse` [V guide]. The xtask parses with that crate. The runner binary `gungraun-runner` must match the library version exactly [U, recall from iai-callgrind]; pin both in one place.
5. **Threshold:** soft limit `ir=3%` per benchmark, set with `--callgrind-limits='ir=3%'` or `GUNGRAUN_CALLGRIND_LIMITS` [V syntax]. A regression makes Gungraun exit with code 3 [V guide]. The 3% is my start value: 2 times the worst rustc-perf noise outlier (1.3%), rounded up. Check it with the noise rule in section 1.
6. **Tier:** full (Linux CI on every PR).
7. **Gate.** The count is deterministic enough to block a PR without flakes.
8. **Gaming:** four ways.
   - (a) Drop `std::hint::black_box`. The optimizer then deletes the work and Ir falls.
   - (b) Move work into setup, which is not measured.
   - (c) Delete a slow benchmark.
   - (d) Edit the limit.

   **Counter:**
   - For (a) and (b), flag any drop of more than 20% as a "suspicious improvement". A human or a second agent reviews it.
   - For (c), `perf-budgets.toml` lists required benchmark IDs. The xtask fails if one is missing from the summary.
   - For (d), limits live only in `perf-budgets.toml`. CODEOWNERS owns it, and it cannot change in the same PR as code under `crates/`.

### 2.2 Estimated cycles and cache behavior

1. **Measures:** Gungraun's Cachegrind or Callgrind cache simulation. Its estimated cycles follow the classic formula EstimatedCycles = Ir + 5 times L2 hits + 35 times RAM hits [U, recall of iai formula]. CodSpeed documents a similar model: cycles about equal Icycles plus L1 misses times L2/L3 cost plus LL misses times RAM cost [V, codspeed.io/docs/instruments/cpu].
2. **Predicts:** memory-bound slowdowns that Ir misses. **Weakness:** a simulated cache, not the real CPU. The guide says to use estimated cycles only as a relative metric [V guide].
3. **Tool:** Gungraun, same as 2.1 [V].
4. **xtask:** same run; read `EstimatedCycles` and L1, LL and RAM hits from `summary.json` [V metric names only partly; field names U].
5. **Threshold:** no evidence-based threshold. Start report-only and ratchet.
6. **Tier:** full (same run as 2.1, no extra cost).
7. **Report-only** until a few weeks of data show its noise.
8. **Gaming:** shrink inputs so data fits in cache. **Counter:** input sizes are fixed in the benchmark file, and benchmark files are listed in `perf-budgets.toml` with a content hash the xtask checks.

### 2.3 Wall-time microbenchmarks

1. **Measures:** time per iteration. Criterion fits a linear regression of total time on iteration count. It bootstraps a confidence interval and tests whether the change is significant.
2. **Predicts:** real speed, including cache, branch prediction and syscalls. **Weakness:** noisy on shared runners (section 1). Criterion 0.8.0 added alloca-based memory layout randomization to reduce layout effects [V changelog]. This addresses the bias Mytkowicz et al. found.
3. **Tool:** Criterion. `https://github.com/criterion-rs/criterion.rs` (moved from `bheisler`). 0.8.2, 2026-02-04; last push 2026-11-24; maintained [V]. Defaults: 100 samples, 3 s warm-up, 5 s measurement, 100,000 bootstrap resamples, noise threshold 1%, confidence 0.95, significance 0.05 [V docs.rs]. MSRV 1.86 [V]. Alternative: Divan `https://github.com/nvzqz/divan`, 0.1.21, 2025-04-10, last push 2026-07-19 [V]. Divan has no published release in over 18 months, so its maintenance is weak. Its README shows no JSON output or baseline compare [V]; whether it has any is [U]. Tango (`tango-bench` 0.9.0, 2026-10-16) runs base and candidate interleaved in one process to cancel noise [V version; method U].
4. **xtask:** `cargo bench -p <crate> -- --save-baseline main`, then `--baseline main`. Criterion writes `target/criterion/<id>/new/estimates.json` [U, recall]. `cargo-criterion` 1.1.0 (2025-11-29) offers JSON messages [V version; flag U]. `critcmp` 0.1.8 (2023, stale) compares saved baselines [V version].
5. **Threshold:** no evidence-based threshold for shared runners. Report-only. On a dedicated quiet machine, flag changes above 5% that Criterion marks significant. The 5% is my start value, set below the 10% that Laaber et al. could detect reliably.
6. **Tier:** scheduled (nightly, one fixed runner).
7. **Report-only.** Wall time on shared CI flakes; a flaky gate trains agents to retry until green.
8. **Gaming:** same as 2.1. **Counter:** same benchmark list. Write the gated logic once and run it under both harnesses, so Gungraun and Criterion measure the same function.

Pick one wall-time harness for the workspace: Criterion. It has JSON files, Bencher and CodSpeed adapters, and active releases. Do not mix Criterion and Divan.

### 2.4 Performance history and change detection

1. **Measures:** a series of one metric over commits. A change point is a commit where the distribution shifts.
2. **Predicts:** slow drifts that no single PR trips. Many 1% steps add up. **Weakness:** needs many data points; finds the change after it merges. Source: Daly et al., "The Use of Change Point Detection to Identify Software Performance Regressions in a CI System", ICPE 2020, MongoDB, using E-Divisive means [V via search]. A human reviews each candidate change point [V].
3. **Tools:**
   - Bencher. `https://github.com/bencherdev/bencher`. CLI v0.6.17; last push 2026-11-28; maintained [V]. Not on crates.io; install with `cargo install --git https://github.com/bencherdev/bencher --branch main --locked bencher_cli` [V docs]. Pin with a tag instead of `main`; the tag name `v0.6.17` is [U]. Self-hosting exists [V]. Threshold tests: `percentage`, `z_score`, `t_test`, `log_normal`, `iqr`, `delta_iqr`, `static` [V docs]. `--error-on-alert` fails the job [V]. Adapters: `rust_criterion`, `rust_gungraun`, `shell_hyperfine`, `json` (Bencher Metric Format) [V]. Built-in measures `--build-time` and `--file-size` [V].
   - CodSpeed. `https://github.com/CodSpeedHQ/codspeed-rust`. `cargo-codspeed`, `codspeed-criterion-compat` and `codspeed-divan-compat` 6.1.0, 2026-11-20; maintained [V]. Modes: CPU simulation (one run, simulated CPU, syscalls excluded) and walltime on their macro runners [V docs]. It is a hosted service [U for account and data terms]. Results leave our CI.
   - Apache Otava (formerly Hunter), Python, implements E-Divisive [V name via search]. CI-only option.
4. **xtask:** `cargo xtask perf history` appends each `main` run as one JSON line to a results branch or artifact. With Bencher, the xtask calls `bencher run --adapter rust_gungraun --err` style commands; confirm flag names on the pinned version [U].
5. **Threshold:** Bencher `t_test` with boundary 0.99 on Ir is a start value. No evidence-based number exists for this project.
6. **Tier:** scheduled.
7. **Report-only.** It opens an issue on alert. It does not block PRs, because it finds drift after merge.
8. **Gaming:** an agent cannot alter history it does not write. **Counter:** the history store is written only by the `main` job with a token that PR jobs do not hold.

Recommendation: start with the xtask JSON-lines history. Add self-hosted Bencher when there are more than about 50 points. Avoid CodSpeed unless the owner accepts results leaving our systems. Build a small E-Divisive in Rust later only if Bencher's tests miss real drifts (section 4).

### 2.5 CLI startup time

1. **Measures:** time from `exec` to exit for fixed commands: `nexo --version`, `nexo --help`, and one stdio MCP handshake with a stub tool. Report mean, median, min, max and standard deviation over N runs.
2. **Predicts:** the delay agents feel when they spawn the CLI many times per session. Human response limits are 0.1 s (feels instant) and 1 s (keeps flow) [U: Nielsen, "Usability Engineering", 1993, citing Miller 1968 and Card et al. 1991; from recall]. **Weakness:** wall time is noisy; a cold disk cache adds large outliers.
3. **Tools:**
   - Hyperfine. `https://github.com/sharkdp/hyperfine`. 2.0.0, 2026-10-07; last push 2026-11-01; maintained [V]. 2.0.0 runs commands without a shell by default, adds `--metrics` (for example `time_wall_clock`, `time_cpu`, `memory_peak_resident`, `cpu_cycles`, `instructions`), and shows peak memory by default [V changelog]. It removed `--reference`; the first command is now the reference [V].
   - Gungraun binary benchmarks: `#[binary_benchmark]` returns a `gungraun::Command`, and `env!("CARGO_BIN_EXE_<name>")` finds the binary [V via search of guide]. This gives a deterministic Ir count for startup.
4. **xtask:** `hyperfine -N --warmup 3 --runs 30 --export-json out.json '<bin> --version'`. JSON schema version 2: `results[i].summary.time_wall_clock.mean`, with `unit`, `count`, `mean`, `stddev`, `median`, `min`, `max`; memory key `memory_peak_resident` in bytes [V changelog]. Hyperfine 1.x parsers break on this schema [V]. Pin 2.0.0. Hyperfine is a Rust binary installed with cargo.
5. **Threshold:** two layers. (a) Gate on startup Ir via Gungraun binary benchmark, `ir=3%`, same basis as 2.1. (b) Gate on wall time only against an absolute ceiling of 100 ms median for `--version` on the CI runner, from the 0.1 s limit above [U source]. Report the actual median, and ratchet a tighter budget once data exists.
6. **Tier:** full.
7. **Gate** on (a) and on the wide ceiling in (b); everything else report-only.
8. **Gaming:** make `--version` a special fast path while real commands stay slow. **Counter:** the budget set includes the real MCP handshake path, not only `--version`.

### 2.6 Request latency for the daemon and gateway

1. **Measures:** latency percentiles p50, p99 and p99.9 of tool calls through the gateway at a fixed request rate. Record into an HDR histogram, a fixed-precision histogram that keeps tail values.
2. **Predicts:** what agents experience under load. **Weakness:** a load tester that waits for each reply before sending the next hides queueing delay. Gil Tene calls this "coordinated omission" [U, recall of his talk "How NOT to Measure Latency"]. Send at a fixed rate and measure from the scheduled send time.
3. **Tool:** no Rust load generator speaks MCP. Write a small xtask driver: open N clients, send JSON-RPC calls on a fixed schedule, record into `hdrhistogram` 7.6.0 (2026-07-18) [V version]. Generic HTTP tools do not know MCP framing, so they do not fit.
4. **xtask:** `cargo xtask perf load --rate 200 --duration 30s` writes JSON with percentiles and the histogram in its standard log format.
5. **Threshold:** no evidence-based threshold. Start report-only and ratchet. The product docs can later set an SLO (a service level objective, a target such as "p99 under 20 ms").
6. **Tier:** scheduled.
7. **Report-only.** It needs a quiet machine and minutes of runtime.
8. **Gaming:** cache stub responses in the gateway. **Counter:** the stub tool returns a value derived from each request, and the driver checks every reply.

### 2.7 Peak RSS of a process

1. **Measures:** maximum resident set size of the CLI or daemon for a fixed scenario. On Unix, `ru_maxrss` from `getrusage` or `wait4` for the child; Linux reports kilobytes, macOS reports bytes [U, recall].
2. **Predicts:** memory cost on user machines. **Weakness:** depends on the allocator, thread count, page size and OS. Not deterministic.
3. **Tools:** Hyperfine 2.0.0 `memory_peak_resident` [V]. Or a few lines in xtask: spawn the child, wait with `wait4`, read `ru_maxrss` (this needs the `libc` or `nix` crate).
4. **xtask:** read `results[i].summary.memory_peak_resident` from the hyperfine JSON [V field name; summary nesting partly U].
5. **Threshold:** no evidence-based threshold. Report-only; gate only against an absolute ceiling picked from the first measurements, with 50% headroom (start value).
6. **Tier:** full.
7. **Report-only** for relative change, because RSS is noisy. Use 2.8 for the strict gate.
8. **Gaming:** free memory before exit. Peak RSS ignores this, so the measure resists it. **Counter:** none needed.

### 2.8 Heap peak and allocation counts in tests

1. **Measures:** for a fixed scenario: total allocations (blocks), total bytes, peak live bytes (`max_bytes`), peak live blocks, and bytes still live at the end [V dhat docs]. These are exact counts for a given build.
2. **Predicts:** memory growth and allocation-heavy hot paths. Allocation count is a strong proxy for allocator time [U]. Go teams use `testing.AllocsPerRun` for the same purpose [U, recall]. **Weakness:** release and debug builds differ; the optimizer can remove allocations [V dhat docs].
3. **Tools:**
   - `dhat` (dhat-rs). `https://github.com/nnethercote/dhat-rs`. 0.3.3, 2024-02-04; last push 2025-02-20 [V]. Not maintained by my rule, but small and stable. Testing mode: `dhat::Profiler::builder().testing().build()`, then `dhat::HeapStats::get()` and `dhat::assert!` [V docs]. Only one profiler at a time; the parallel test runner skews results; put each heap test in its own integration test file or run with one thread [V docs]. Writes `dhat-heap.json` [V].
   - Gungraun DHAT mode with `--dhat-limits` [V option name].
   - Divan `AllocProfiler` counts allocation calls and bytes per benchmark; it misses threads Divan did not spawn [V docs].
   - Fallback: a counting `GlobalAlloc` in a `test-support` crate. Algorithm: wrap the system allocator. On each alloc, add 1 to a block counter and the size to a byte counter, using atomics. Track live bytes and update a peak with a compare-and-swap max. Expose `reset()` and `snapshot()`. About 60 lines; no unsafe beyond the trait impl.
4. **xtask:** run `cargo nextest run -p <crate> --test heap_*` with one thread per test binary. Each test prints its `HeapStats` as one JSON line; the xtask collects them.
5. **Threshold:** each heap test asserts an upper bound written in the test. Start bound: measured value plus 10%, then ratchet. No published source for 10%.
6. **Tier:** full.
7. **Gate.** Counts are deterministic for a fixed toolchain and build.
8. **Gaming:** raise the bound in the test. **Counter:** bounds live in `perf-budgets.toml`, not in test code; the test reads them. The same CODEOWNERS rule applies.

### 2.9 Zero-allocation hot paths

1. **Measures:** whether a marked code region allocates at all. Binary: 0 or more than 0.
2. **Predicts:** no latency spikes from the allocator on the request path. **Weakness:** only covers paths a test drives.
3. **Tool:** `assert_no_alloc` 1.1.2, last published 2021-08-03 [V]. Stale. Use the counting allocator from 2.8: snapshot, run, assert the block delta is 0.
4. **xtask:** part of the 2.8 test run.
5. **Threshold:** 0 allocations in regions listed as hot in `perf-budgets.toml`. Start value.
6. **Tier:** full.
7. **Gate.**
8. **Gaming:** remove a region from the list. **Counter:** CODEOWNERS on the budget file.

### 2.10 Binary size

1. **Measures:** (a) bytes of the stripped release binary for each shipped target; (b) bytes per crate and per function in the `.text` section.
2. **Predicts:** download size, install time, and cold-start page-in cost [U for page-in]. Size jumps often mean a new dependency or generic bloat. **Weakness:** LTO and inlining move bytes between functions, so per-function blame is fuzzy.
3. **Tools:**
   - Total size: `std::fs::metadata(path).len()` in xtask. No tool needed. Bencher's `--file-size <path>` also records it [V].
   - `cargo-bloat` `https://github.com/RazrFalcon/cargo-bloat`. 0.12.1, 2024-05-10; last push 2024-05-10 [V]. Not maintained by my rule. Supports ELF, Mach-O and PE; WASM not supported [V README]. Options `--crates`, `--filter`, `--split-std`, `-n`, `--message-format json` [V].
   - `cargo-binutils` 0.4.0 (2025-08-26) gives `cargo size` (section sizes via llvm-size) [V version].
   - Bloaty (Google, C++) `https://github.com/google/bloaty`, last push 2026-11-05 [V]. Not Rust; CI-only option if cargo-bloat breaks. Its crate-name grouping for Rust is [U].
   - Twiggy is for WASM only and its repo is archived (now `AlexEne/twiggy`) [V]. Not relevant for a native CLI.
   - Reference profile settings for small binaries: `opt-level = "z"`, `lto = true`, `codegen-units = 1`, `panic = "abort"`, `strip = true` [V johnthagen/min-sized-rust].
4. **xtask:** build `--release --locked` for the target, read the file size, then run `cargo bloat --release --crates --message-format json -n 50` for the breakdown.
5. **Threshold:** fail if total size grows more than 5% versus `main`, or more than 100 KiB in one PR, whichever is smaller. Start values. No published source; Chromium runs a per-PR binary size check [U, recall] but its numbers are not ours.
6. **Tier:** full.
7. **Gate** on total size (deterministic for a pinned toolchain); report-only on the per-crate breakdown.
8. **Gaming:** move code behind a non-default feature, or ship a second binary. **Counter:** measure the default build and the `full` feature build, and sum all shipped binaries listed in `dist-workspace.toml`.

### 2.11 Monomorphization bloat

1. **Measures:** LLVM IR lines per generic function summed over all its instantiations ("Lines"), and the number of instantiations ("Copies") [V README].
2. **Predicts:** compile time and code size caused by generics. **Weakness:** shows only the root crate; generic code is charged to the crate that uses it, not the one that defines it [V README]. LTO builds give a fuller picture [V].
3. **Tool:** `cargo-llvm-lines` `https://github.com/dtolnay/cargo-llvm-lines`. 0.4.48, 2026-08-19; maintained [V]. No JSON output is documented [V README]; the xtask parses the three-column table.
4. **xtask:** `cargo llvm-lines -p <crate> --release`; store the `(TOTAL)` row and the top 20 functions.
5. **Threshold:** no evidence-based threshold. Start report-only and ratchet the total per crate.
6. **Tier:** scheduled (it rebuilds each crate).
7. **Report-only.** A rise can be a fair trade for speed; a human judges it.
8. **Gaming:** replace generics with `dyn Trait` everywhere, which shrinks lines but slows hot paths. **Counter:** 2.1 catches the slowdown on hot paths.

### 2.12 Clean and incremental build time

1. **Measures:** (a) wall time of a clean `cargo build --release --locked`; (b) wall time of `cargo check` after touching one leaf file; (c) per-unit compile time and codegen time.
2. **Predicts:** agent loop speed and CI cost. Compile time is a common complaint in Rust surveys [U]. **Weakness:** noisy; depends on cores, disk and cache.
3. **Tools:**
   - `cargo build --timings` writes `target/cargo-timings/cargo-timing.html`. Cargo's docs say this report is "suitable for human consumption only" and gives no machine-readable data [V cargo-build docs].
   - Nightly `-Zbuild-analysis` writes JSONL build logs to `$CARGO_HOME/log/`, with timing and rebuild reasons; `cargo report timings` and `cargo report rebuilds` read them [V unstable docs]. Nightly `-Zsection-timings` adds rustc section timings [V].
   - `measureme` 12.0.3 (2025-12-03) for `rustc -Zself-profile` data [V version]. Its `summarize` tool install path is [U].
   - Bencher `--build-time` [V].
4. **xtask:** time the command with `std::time::Instant` around `std::process::Command`, repeat 3 times, keep the median. On the scheduled nightly job, also enable `-Zbuild-analysis` and parse the JSONL.
5. **Threshold:** fast tier budget: `cargo xtask check --tier fast` warm under 30 s, matching the tier definition. Clean release build: no evidence-based threshold; report-only; flag a rise above 25% (start value, wide on purpose because of noise).
6. **Tier:** (b) full; (a) and (c) scheduled.
7. **Report-only**, except the fast-tier budget, which the xtask prints as a warning when exceeded.
8. **Gaming:** turn off debug info or optimization in the dev profile. **Counter:** the xtask checks profile settings (2.17).

### 2.13 Dependency count

1. **Measures:** number of unique packages in the resolved graph for shipped targets, normal dependencies only. Also: direct dependencies per crate, and duplicate versions of the same crate.
2. **Predicts:** supply-chain risk, build time and binary size. A study of npm found that a few maintainer accounts reach most packages through transitive dependencies [U: Zimmermann et al., "Small World with High Risks", USENIX Security 2019, from recall]. **Weakness:** one large crate can cost more than ten small ones.
3. **Tools:** `cargo metadata --format-version 1 --locked` plus the `cargo_metadata` crate in xtask, filtered by target and kind. No extra install. Duplicates: cargo-deny `multiple-versions` (see `rust-quality.md`), or `cargo-duplicates` 0.9.0 (2026-05-08) [V version]. Size per dependency: `cargo-depsize` 1.0.5 (2026-11-09), very young [V version].
4. **xtask:** walk `resolve.nodes` from workspace roots, skip dev and build kinds, count package IDs. Output JSON with the count and the list.
5. **Threshold:** ratchet. Any new package in the resolved set fails unless `deps-allow.toml` names it with a reason. Start rule, no published number.
6. **Tier:** fast (no build needed; `cargo metadata` takes seconds).
7. **Gate.** Deterministic and cheap; each new dependency is a decision a person signs.
8. **Gaming:** copy a crate's source into the workspace. **Counter:** jscpd duplication check and license scan in `rust-quality.md`; plus a rule that vendored code needs the same allowlist entry.

### 2.14 Build-time code: proc macros and build scripts

1. **Measures:** count of proc-macro crates and of packages with a `build.rs` in the resolved graph.
2. **Predicts:** compile time (proc macros must build before dependents) and supply-chain risk (build scripts run code at build time). **Weakness:** some proc macros are cheap.
3. **Tool:** `cargo metadata` in xtask: target kind `proc-macro`, and target kind `custom-build` [U for exact kind strings; confirm on first run].
4. **xtask:** part of the 2.13 walk.
5. **Threshold:** ratchet, same allowlist as 2.13.
6. **Tier:** fast.
7. **Gate.**
8. **Gaming:** same as 2.13. **Counter:** same.

### 2.15 Async misuse lints (compile time)

1. **Measures:** clippy findings. Group and defaults read from clippy master, 2026-11-27 [V local clone, `clippy_lints/src` and `clippy_config/src/conf.rs`]:
   - `await_holding_lock` (suspicious): a sync mutex guard held across `.await`.
   - `await_holding_refcell_ref` (suspicious).
   - `await_holding_invalid_type` (suspicious), configured with `await-holding-invalid-types`.
   - `large_futures` (pedantic), `future-size-threshold` default 16 KiB.
   - `unused_async` (pedantic): `async fn` with no `.await`.
   - `future_not_send` (nursery).
   - `large_unopt_stack_frames` (suspicious; renamed from `large_stack_frames`), `stack-size-threshold` default 512,000 bytes.
   - `large_stack_arrays` (pedantic), `array-size-threshold` default 16 KiB.
   - `large_enum_variant` (perf), `enum-variant-size-threshold` 200.
   - `large_types_passed_by_value` (pedantic), `pass-by-value-size-limit` 256.
   - Correction to `rust-quality.md`: `redundant_clone` and `needless_collect` are now in **nursery**, not perf [V]. They still work when enabled one by one.
2. **Predicts:** deadlocks, stalled executors, and stack overflows in async code. **Weakness:** clippy sees types, not runtime behavior; it cannot tell whether a call blocks.
3. **Tool:** clippy, shipped with the pinned toolchain.
4. **xtask:** part of `cargo clippy --workspace --all-targets -- -D warnings`. Use `--message-format json` for machine output.
5. **Threshold:** zero findings. Keep defaults for sizes at first. `future-size-threshold` default is a clippy choice, not research.
6. **Tier:** fast.
7. **Gate.**
8. **Gaming:** `#[expect(clippy::large_futures, reason = "...")]`. **Counter:** the xtask counts `expect` attributes per lint and ratchets the count; a new one needs review.

### 2.16 Blocking calls inside async code

1. **Measures:** (a) static: calls to known blocking APIs inside crates that run on the async runtime; (b) dynamic: task polls longer than a threshold during tests.
2. **Predicts:** executor stalls that raise latency for every task on the worker thread. Guidance for Tokio is 10 to 100 microseconds between `.await` points [V, as cited in the tokio-blocked README]. **Weakness:** (a) has false positives for fast calls; (b) sees only paths tests drive.
3. **Tools:**
   - Static, now: clippy `disallowed-methods` in `clippy.toml`, scoped to async crates: `std::thread::sleep`, `std::fs::*`, `std::net::TcpStream::connect`, `std::process::Command::output`, `std::process::Command::status`. Zed bans the blocking process APIs this way (`rust-quality.md`).
   - Static, later: a custom lint with Dylint (`https://github.com/trailofbits/dylint`, `cargo-dylint` 6.4.0, 2026-11-10, maintained [V]). Algorithm in words: for each `async fn` or async block body, walk the HIR (the compiler's typed syntax tree). Resolve each call path. Emit a warning when the call is on a blocking list or carries our own `#[blocking]` attribute. Skip calls inside `spawn_blocking` or `block_in_place`. Follow calls one level into local functions. This beats `disallowed-methods` because it fires only in async context.
   - Dynamic: `tokio-metrics` 0.5.2 (2026-08-28, maintained [V]). `TaskMonitor` gives `total_slow_poll_count`, `slow_poll_ratio` and `long_delay_ratio`; default slow-poll and long-delay thresholds are 50 microseconds [V docs].
   - Dynamic, alternative: `tokio-blocked` 0.1.0 (2025-08-24), needs `RUSTFLAGS="--cfg tokio_unstable"`, logs warnings with `poll_duration_ns` [V README]. No GitHub releases; maintenance unclear [V].
4. **xtask:** static part runs inside clippy. Dynamic part: integration tests wrap spawned tasks in a `TaskMonitor` and print metrics as JSON at the end.
5. **Threshold:** static: zero. Dynamic: zero polls over 10 ms in integration tests (start value, 100 times the 100-microsecond guidance, so CI jitter does not trip it). Report `slow_poll_ratio` at 50 microseconds.
6. **Tier:** static fast; dynamic full.
7. **Gate** for static and for the 10 ms poll rule; report-only for the 50-microsecond ratio.
8. **Gaming:** wrap the call in a helper function the lint does not follow, or add `spawn_blocking` around cheap work. **Counter:** the Dylint lint follows one level and flags `spawn_blocking` closures under 1 line as review items; the dynamic check catches what the static one misses.

### 2.17 Release profile and build settings check

1. **Measures:** whether `[profile.release]` and `[profile.dev]` in the root manifest match the decided values.
2. **Predicts:** silent changes to size, speed and build time. **Weakness:** none of note; it is a config assertion.
3. **Tool:** xtask reads `Cargo.toml` with the `toml` crate. `cargo-wizard` 0.2.3 (2026-04-13) can suggest profiles [V version]; not needed in CI.
4. **xtask:** compare keys `opt-level`, `lto`, `codegen-units`, `panic`, `strip`, `debug` with `perf-budgets.toml`.
5. **Threshold:** exact match.
6. **Tier:** fast.
7. **Gate.**
8. **Gaming:** set values through `RUSTFLAGS` or `.cargo/config.toml`. **Counter:** the xtask also checks `.cargo/config.toml` and fails if CI sets `RUSTFLAGS` outside the xtask.

### 2.18 Benchmark coverage

1. **Measures:** share of entries in a "hot paths" list that have a benchmark in the Gungraun summary. Coverage = benchmarked hot paths divided by listed hot paths.
2. **Predicts:** whether 2.1 can see regressions where they matter. **Weakness:** the list is written by people and can miss paths.
3. **Tool:** none exists in Rust. Small xtask: read `perf-budgets.toml`, read all `summary.json` files, compare IDs.
4. **xtask:** `cargo xtask perf coverage`, JSON output.
5. **Threshold:** 100% of listed paths. Start rule.
6. **Tier:** full.
7. **Gate.** Without it, deleting a benchmark is the easiest way to pass 2.1.
8. **Gaming:** rename a benchmark so it no longer matches. **Counter:** IDs are exact strings in the budget file.

### 2.19 Benchmark sensitivity (benchmark mutation)

1. **Measures:** whether each benchmark notices a known slowdown. Inject a fixed extra cost into the function under test, rerun the benchmark, and record whether the gate trips. Sensitivity = caught injections divided by total injections.
2. **Predicts:** whether the perf gate is real or decorative. This mirrors mutation testing for unit tests. Academic work on "performance mutation testing" exists [U, recall of Delgado-Pérez et al.; not confirmed].
3. **Tool:** none exists in Rust. Algorithm in words: for each hot path in `perf-budgets.toml`, compile a variant with a `cfg(perf_mutant = "<id>")` flag. The flag adds a loop of known Ir cost at function entry, for example 5% of the baseline. Run that one Gungraun benchmark and expect exit code 3. The flag is set by the xtask only, through `RUSTFLAGS`.
4. **xtask:** `cargo xtask perf sensitivity`, JSON with caught and missed IDs.
5. **Threshold:** no evidence-based threshold. Start report-only; aim for every listed path caught.
6. **Tier:** scheduled (weekly).
7. **Report-only** until proven; then gate.
8. **Gaming:** an agent cannot easily game it, since it controls neither the injection nor the expected outcome. **Counter:** the injection hooks live in a macro the xtask checks for.

## 3. Notes on tools that did not make the list

- **Divan** (2.3): good ergonomics; stale releases and no documented JSON output. Fine for local exploration, not for gates.
- **cargo-criterion** 1.1.0 and **critcmp** 0.1.8: optional helpers; critcmp is stale.
- **samply** 0.13.1 (crates.io 2025-02-01, repo active 2026-11-23) and **flamegraph** 0.6.15 (2026-11-02): profilers for humans. Not measures [V versions].
- **cargo-show-asm** 0.2.65 (2026-11-11): inspect generated assembly in review; not a measure [V version].
- **cargo-unused-features** 0.2.0 is stale (2023-08-06) [V]. **cargo-features-manager** 0.12.0 (2026-04-06) prunes features [V version]. Report-only at most.
- **bytehound** heap profiler: last push 2023-07-28 [V]. Stale.
- **heaptrack** crate 0.4.0 (2019) is unrelated to the KDE tool [V]. Skip.
- **cargo-valgrind** 2.4.1 (2026-03-22) runs tests under Memcheck for leaks [V version]. Overlaps with Miri in `rust-quality.md`.
- **sccache** 0.20.1 (2026-11-24) and **cargo-chef** 0.1.78 speed up CI builds; they change build-time numbers, so measure builds with caches off [V versions].

## 4. Measures other communities use that Rust lacks

| Practice | Where it comes from | Rust status | Worth building? |
|---|---|---|---|
| Size budget file per artifact with PR comments | JS `size-limit` and `bundlesize` [U]; Chromium binary size bot [U] | No tool | Yes, small. It is 2.10 plus a budget file. |
| Allocations per operation in unit tests | Go `testing.AllocsPerRun`, `b.ReportAllocs` [U] | dhat testing mode exists but is stale | Yes, the counting allocator in 2.8. About 60 lines. |
| Statistical compare of two runs with a rank test | Go `benchstat` [U], Python `pyperf compare_to` [U] | critcmp has no rank test | Maybe. A Mann-Whitney U test is about 80 lines; only needed for wall time, which is report-only. |
| Change point detection on history | MongoDB and Apache Otava (E-Divisive) [V] | Bencher has threshold tests but no change point method [V list] | Later. Use Bencher first. |
| Benchmark sensitivity checks | Performance mutation research [U] | None | Yes (2.19). It makes the perf gate trustworthy. |
| Dead-code-elimination guard in benchmarks | JMH `Blackhole` [U] | `std::hint::black_box` exists; no lint checks for it | Yes, cheap. A Dylint or grep check that each benchmark body passes inputs and outputs through `black_box`. |
| Layout randomization | Stabilizer (Curtsinger and Berger, ASPLOS 2013) [U] | Criterion 0.8 adds alloca randomization [V] | No. Gate on instructions instead. |
| Performance budgets for user-facing timings | Web Lighthouse budgets [U] | None for CLIs | Yes, it is 2.5 with a budget file. |
| Startup macrobenchmarks on cold caches | Android Macrobenchmark [U] | None | Later. Needs a dedicated machine to drop caches. |

## 5. Proposed `perf-budgets.toml` shape

One file holds every number in this note. The xtask reads it; tests read it; CODEOWNERS protects it; the xtask refuses a PR that changes it together with files under `crates/`.

```toml
[gungraun]
callgrind_limits = "ir=3%"
required = ["core::route_call", "core::parse_request", "cli::startup_version"]

[startup]
version_median_ms_ceiling = 100

[binary]
max_growth_percent = 5
max_growth_bytes = 102400

[heap]
"core::route_call" = { max_blocks = 12, max_bytes = 4096 }

[deps]
allowlist_file = "deps-allow.toml"

[async]
max_poll_ms = 10
```

The values are start values from sections 2.1 to 2.16. The benchmark IDs are placeholders.

## 6. Summary table

| Measure | Aspect | Tool | Version | Tier | Gate or report | Threshold | Verified |
|---|---|---|---|---|---|---|---|
| Instruction count per benchmark | CPU work | Gungraun | 0.20.0 (docs 0.20.1) | full | gate | `ir=3%` vs main (start value) | yes |
| Estimated cycles, cache hits | memory-bound CPU | Gungraun | 0.20.0 | full | report | ratchet | partly (formula U) |
| Wall-time microbenchmarks | real speed | Criterion | 0.8.2 | scheduled | report | 5% and significant, quiet machine only | yes |
| Perf history, change detection | drift | Bencher CLI (self-hosted) | 0.6.17 | scheduled | report | `t_test` 0.99 (start value) | yes (tag name U) |
| CLI startup Ir | latency | Gungraun binary bench | 0.20.0 | full | gate | `ir=3%` | yes |
| CLI startup wall time | latency | hyperfine | 2.0.0 | full | gate on ceiling only | median under 100 ms | yes (100 ms source U) |
| Gateway latency percentiles | latency | xtask driver + hdrhistogram | 7.6.0 | scheduled | report | ratchet | yes (method U) |
| Peak RSS | memory | hyperfine `memory_peak_resident` | 2.0.0 | full | report (ceiling gate later) | first value plus 50% | yes |
| Heap peak, allocation counts | memory | dhat testing mode or own counting allocator | 0.3.3 | full | gate | measured plus 10%, ratchet | yes |
| Zero-allocation hot paths | memory | own counting allocator | n/a | full | gate | 0 blocks | n/a (own code) |
| Binary size total | size | xtask file size | n/a | full | gate | +5% or +100 KiB | n/a (own code) |
| Binary size by crate | size | cargo-bloat | 0.12.1 (2024, stale) | full | report | none | yes |
| Monomorphization lines | size, compile time | cargo-llvm-lines | 0.4.48 | scheduled | report | ratchet | yes |
| Incremental check time | build | xtask timer | n/a | full | report (warn) | fast tier under 30 s | n/a |
| Clean build time, per-unit timings | build | cargo `--timings`, nightly `-Zbuild-analysis` | toolchain | scheduled | report | flag +25% | yes |
| Dependency count | supply chain, build | xtask over `cargo metadata` | n/a | fast | gate | ratchet with allowlist | n/a (own code) |
| Proc macros and build scripts | build, supply chain | xtask over `cargo metadata` | n/a | fast | gate | ratchet with allowlist | partly (kind strings U) |
| Async misuse lints | async hygiene | clippy | pinned toolchain | fast | gate | zero | yes |
| Blocking calls, static | async hygiene | clippy `disallowed-methods`; later Dylint | Dylint 6.4.0 | fast | gate | zero | yes |
| Blocking polls, dynamic | async hygiene | tokio-metrics | 0.5.2 | full | gate at 10 ms, report at 50 us | 0 polls over 10 ms | yes |
| Release profile check | build config | xtask | n/a | fast | gate | exact match | n/a |
| Benchmark coverage | harness integrity | xtask | n/a | full | gate | 100% of listed paths | n/a |
| Benchmark sensitivity | harness integrity | xtask + Gungraun | n/a | scheduled | report | all listed paths caught | n/a (idea U) |

## 7. Open spikes

1. Measure Gungraun noise on our CI runner image: run the suite 10 times on one commit; set the `ir` limit from the result.
2. Confirm `gungraun-runner` must match the library version, and find the exact pin method.
3. Confirm Bencher git tag names, and whether `bencher run` flags match the docs on v0.6.17.
4. Confirm Criterion output file paths (`estimates.json`) on 0.8.2.
5. Test dhat testing mode with nextest's one-process-per-test model; nextest may remove the parallel-skew problem.
6. Check whether cargo-bloat 0.12.1 still parses binaries from Rust 1.100 on macOS and Linux; if not, pick Bloaty as CI-only.
7. Prototype the Dylint async-blocking lint on one crate; measure false positives.
8. Decide the startup ceiling from real numbers on the target machines, and confirm the Nielsen source.
9. Confirm `cargo metadata` target kind strings for proc macros and build scripts.
10. Decide whether results may leave our systems; this decides CodSpeed versus self-hosted Bencher.

## 8. Sources

Primary sources read this session:

- crates.io API (`/api/v1/crates/<name>` and `/versions`) for every version and date above.
- GitHub API (`/repos/<owner>/<repo>`) for push dates and archive status.
- Gungraun: `https://github.com/gungraun/gungraun`, `https://gungraun.github.io/gungraun/latest/html/index.html`, `.../regressions.html`, `.../cli_and_env/output/machine_readable.html`, binary benchmark pages via search.
- Hyperfine: `https://github.com/sharkdp/hyperfine/releases`, `CHANGELOG.md` on master.
- Criterion: `https://docs.rs/criterion/latest/criterion/struct.Criterion.html`, `CHANGELOG.md` on master.
- Divan: `https://github.com/nvzqz/divan`, `https://docs.rs/divan/latest/divan/struct.AllocProfiler.html`.
- dhat: `https://docs.rs/dhat/latest/dhat/`.
- Bencher: `https://bencher.dev/docs/explanation/thresholds/`, `.../adapters/`, `.../how-to/install-cli/`, `.../reference/changelog/`.
- CodSpeed: `https://codspeed.io/docs/instruments/cpu`.
- cargo-bloat README, cargo-llvm-lines README, `https://github.com/johnthagen/min-sized-rust`.
- Cargo: `https://doc.rust-lang.org/cargo/reference/timings.html`, `.../commands/cargo-build.html`, `.../reference/unstable.html`.
- tokio-metrics: `https://docs.rs/tokio-metrics/latest/tokio_metrics/struct.TaskMetrics.html` and `TaskMonitor`.
- tokio-blocked README: `https://github.com/theduke/tokio-blocked`.
- Clippy master clone (commit date 2026-11-27): `clippy_lints/src/*.rs`, `clippy_config/src/conf.rs`.
- Laaber et al. 2019 (doi 10.1007/s10664-019-09681-1); Daly et al. ICPE 2020 (arXiv 2003.00584); Mytkowicz et al. ASPLOS 2009 (doi 10.1145/1508244.1508275); internals.rust-lang.org thread 9815. All read through search summaries, not full text.
