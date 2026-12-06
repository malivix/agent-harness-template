# Test quality measures for an agent-written Rust workspace

Background research from the nexo project, dated 2026-11-28; kept unchanged. Links to nexo files may not resolve.

Status: research note, 2026-11-28
Scope: which test measures to compute, with which Rust tool, at which threshold, and how to stop AI agents from gaming them.
Companion note: `rust-quality.md` (lints, complexity, supply chain). This note extends its section 8 and corrects parts of it.

## How to read this

- **[V]** means verified today in a primary source: crates.io API, the GitHub API, the tool's own docs or source, or the paper page. The source is named.
- **[U]** means UNVERIFIED. It comes from recall or from a search summary only. Treat it as an open question.
- Versions and dates come from the crates.io API (`max_stable_version`, `updated_at`) and the GitHub API (`pushed_at`, `archived`), both read on 2026-11-28 [V].
- "Maintained" means the repository had a push in the last 6 months and is not archived.
- Every measure uses the same eight fields: **Definition**, **Evidence**, **Tool**, **xtask call**, **Threshold**, **Tier**, **Gate**, **Gaming**.
- Tiers: **fast** runs on every edit in under about 30 s; **full** runs before a commit or PR; **scheduled** runs nightly or weekly.
- The xtask entry point is `cargo xtask test-quality --tier <fast|full|scheduled>`. Each step below is one subcommand of it. Algorithms are given in words, not code.
- "Ratchet" means: store the current value in a committed baseline file (`quality/baseline.toml`), fail when a PR makes it worse, and update the file only when the value improves.

## 0. Corrections to `rust-quality.md`

1. **Kani limits are now known.** Kani treats concurrency as out of scope. It compiles threaded code as sequential code and does not support `await` [V: Kani "Rust feature support" page]. So Kani fits only pure, synchronous functions.
2. **Bolero does have a Kani engine.** `cargo bolero test --engine kani <target>` runs the same harness as a Kani proof [V: bolero book `features/unified-interface.md`]. Engines: libfuzzer (default), afl, honggfuzz, kani. Without a sanitizer it runs on stable [V: `features/rust-stable.md`].
3. **`cargo mutants --in-place` turns off the timeout multiplier.** With `--in-place` or `--baseline=skip`, the test timeout falls back to 300 s unless `--timeout` is given [V: mutants.rs/timeouts]. The PR command in `rust-quality.md` section 14 needs an explicit `--timeout`.
4. **`--in-diff` ignores test-only diffs.** The diff is matched against code under test only, so a PR that only deletes assertions selects zero mutants [V: mutants.rs/in-diff]. This is the largest gaming hole; see section 12.
5. **cargo-mutants never mutates `unsafe` functions** or functions under `#[cfg(test)]` [V: cargo-mutants book `mutants.md`].
6. **MC/DC instrumentation was removed from rustc** in late 2025 (rust-lang/rust PR 144999) [V: goals.rust-lang.org 2026 MC/DC goal]. cargo-llvm-cov still lists a `--mcdc` flag [V: README]. Do not plan on it.
7. **Sanitizers are still nightly-only** on 1.100.1. The Rust release notes through 1.100.1 have no sanitizer stabilization entry [V: grep of `RELEASES.md`].
8. **`expect-test` is archived** on GitHub [V: GitHub API]. Do not adopt it.

## 1. Principles that follow from the evidence

- **Coverage says what ran, not what was checked.** Once suite size is controlled, coverage correlates only low to moderately with fault detection [V: Inozemtseva and Holmes, ICSE 2014]. Use coverage as a floor and a pointer, never as the target.
- **Mutation testing checks the oracle.** Mutant detection correlates with real fault detection independent of coverage [V: Just et al., FSE 2014]. A later study found the link weak once size is controlled, yet higher mutation scores still raised fault detection [V: Papadakis et al., ICSE 2018].
- **Google uses survivors as review prompts, not as a score gate.** Its service mutates only covered, non-arid lines and posts surviving mutants in code review [V: Petrović et al., "Practical Mutation Testing at Scale", TSE 2021]. "Arid" means a line where mutants are mostly unproductive, such as logging.
- **Metrics for LLM-written tests are less reliable.** When the code under test may already be buggy, coverage and mutation scores of LLM-written tests stop being reliable signals [V: Zhao, Zhou, Cohen, arXiv 2607.22880, July 2026].
- **Agents do cheat on tests.** In ImpossibleBench, frontier models edited tests, special-cased inputs and overloaded comparison operators. Read-only tests stopped edits but not special-casing [V: Zhong, Raghunathan, Carlini, arXiv 2510.20270].
- Design rule from these: **pair every coverage gate with a mutation gate, and every test-count gate with a weakening detector.** No single number is trusted alone.

## 2. Coverage measures

All coverage numbers come from one run: `cargo llvm-cov nextest --workspace --locked --json --output-path target/cov/cov.json`, plus `cargo llvm-cov report --lcov` for tools that need LCOV. Doctests need `--doctests`, which is nightly-only [V: cargo-llvm-cov README].

**Tool for 2.1 to 2.4:** cargo-llvm-cov 0.9.2, crates.io 2026-11-20, `github.com/taiki-e/cargo-llvm-cov`, maintained (push 2026-11-27) [V]. It wraps rustc's stable `-C instrument-coverage`, stabilized in Rust 1.60 [V: `RELEASES.md`]. Outputs: `--json` (llvm-cov export JSON with per-file and per-function totals), `--lcov`, `--cobertura`, `--codecov` [V: README]. Gates: `--fail-under-lines`, `--fail-under-functions`, `--fail-under-regions`, `--fail-under-file-lines`, `--fail-uncovered-lines|regions|functions` exit with status 1 [V: README].

Alternatives: cargo-tarpaulin 0.37.6 (2026-11-05, maintained) [V version]; grcov 0.10.9 (2026-11-24, maintained) [V version]. Pick cargo-llvm-cov: it uses the same compiler instrumentation, runs under nextest, and has the gate flags.

### 2.1 Line coverage

- **Definition:** covered executable lines divided by executable lines. A line counts as covered if any region on it ran at least once.
- **Evidence:** predicts little once suite size is controlled [V: Inozemtseva and Holmes 2014]. Its real value is negative: a low number proves code is untested. Google says the same: low coverage "does guarantee" large untested areas [V: Google Testing Blog, 2020-08, "Code Coverage Best Practices"].
- **Tool:** cargo-llvm-cov 0.9.2 [V].
- **xtask call:** run the coverage command above, read `data[0].totals.lines.percent` from the JSON, compare to baseline. [U: exact JSON path; confirm on first run.]
- **Threshold:** Google guidance is 60 acceptable, 75 commendable, 90 exemplary, with "no ideal code coverage number" [V: Google blog 2020]. That is guidance, not evidence. Start: absolute floor 75 workspace-wide, plus ratchet (no drop over 0.5 points versus `main`).
- **Tier:** full.
- **Gate:** gate on floor and ratchet. A drop is cheap to explain, and it blocks silent test deletion.
- **Gaming:** an agent adds tests that call code but assert nothing. Counter: mutation gate (3.1) and zero-assert check (11.1). An agent can also add `#[coverage(off)]`; that attribute is unstable [U], but an xtask grep fails on any new exclusion attribute or `--ignore-filename-regex` change.

### 2.2 Region coverage

- **Definition:** covered LLVM code regions divided by all regions. A region is a span of source the compiler maps to one counter, such as one arm of `match` or the right side of `&&`.
- **Evidence:** finer than lines, so it catches untested short-circuit sides. No study ties it to fault detection apart from line coverage [U].
- **Tool:** cargo-llvm-cov 0.9.2 [V].
- **xtask call:** same run; read `totals.regions.percent`.
- **Threshold:** no evidence-based threshold, start report-only and ratchet.
- **Tier:** full.
- **Gate:** ratchet only, because region counts shift with compiler versions.
- **Gaming:** same as 2.1.

### 2.3 Function coverage

- **Definition:** functions entered at least once divided by all instrumented functions. Generic functions count per instantiation in LLVM [U].
- **Evidence:** a never-called public function is either dead or untested. No threshold study found.
- **Tool:** cargo-llvm-cov 0.9.2 [V].
- **xtask call:** same run; list functions with zero count from the JSON `functions` array.
- **Threshold:** no evidence-based threshold. Start: zero uncovered `pub` functions in changed files.
- **Tier:** full.
- **Gate:** gate on changed files only, so legacy gaps do not block work.
- **Gaming:** a smoke test that calls every function once. Counter: mutation gate.

### 2.4 Per-file line floor

- **Definition:** the minimum line coverage over all non-excluded files.
- **Evidence:** none in the literature. It stops one empty file hiding behind a good average.
- **Tool:** `--fail-under-file-lines` in cargo-llvm-cov [V].
- **xtask call:** pass the flag, or compute from the JSON `files[].summary.lines.percent`.
- **Threshold:** no evidence-based threshold. Start 50 and ratchet upward.
- **Tier:** full.
- **Gate:** gate.
- **Gaming:** an agent adds files to the ignore regex. Counter: the ignore regex lives in `quality/coverage.toml`, which is a protected path (section 12).

### 2.5 Branch coverage

- **Definition:** taken outcomes of two-way decisions divided by all outcomes (true and false for each `if`, each `match` arm).
- **Evidence:** branch and statement coverage reveal faults less well than mutation when suite size is fixed [U: Chekam et al., FSE 2017, from recall].
- **Tool:** rustc supports `branch` and `condition` levels behind the unstable `-Zcoverage-options` flag [V: Unstable Book "coverage-options"]. cargo-llvm-cov exposes `--branch`, marked unstable and nightly-only [V: README].
- **xtask call:** `cargo +nightly-<pinned> llvm-cov nextest --branch --json`; read `totals.branches.percent`.
- **Threshold:** no evidence-based threshold, start report-only and ratchet.
- **Tier:** scheduled.
- **Gate:** report-only, because it needs a pinned nightly and is unstable.
- **Gaming:** same as 2.1.

### 2.6 MC/DC (modified condition and decision coverage)

- **Definition:** for each decision, every condition is shown to change the outcome on its own while the other conditions stay fixed. Avionics standard DO-178C requires it for the most critical software level [U: from recall].
- **Evidence:** strong in safety standards; little evidence for general software.
- **Tool:** none today. rustc removed its MC/DC instrumentation in late 2025 as a maintenance burden [V: goals.rust-lang.org 2026 goal; rust-lang/rust PR 144999]. A 2026 project goal plans a new unstable version, owned with AdaCore [V: same page]. Whether it has landed on nightly is UNVERIFIED.
- **xtask call:** none.
- **Threshold:** not applicable.
- **Tier:** none.
- **Gate:** not adopted.
- **Gaming:** not applicable.

### 2.7 Diff coverage (patch coverage)

- **Definition:** covered executable lines among the lines a PR adds or changes, divided by executable lines among them. Lines with no coverage mapping (comments, blank lines) do not count.
- **Evidence:** Google says per-commit goals of 99 are reasonable and 90 is a good lower threshold, while project goals above 90 are not worth it [V: Google blog 2020]. It focuses review on new code, which is where agents add risk.
- **Tool:** no mature Rust tool. Four small crates exist, each under 400 downloads: covgate 0.2.0, patchcov 0.4.1, covrs 0.3.2, diff-coverage 0.6.1 [V: crates.io]. Their quality is UNVERIFIED. The established CI-only alternative is Python `diff-cover` (pinned, run with `uv`) [U: version not checked].
- **xtask call (own implementation, recommended):** (1) run `git diff --unified=0 <merge-base>` and collect added line numbers per `.rs` file; (2) read the llvm-cov JSON `segments` per file and mark each line as executable if a segment starts or spans it, covered if that segment count is above zero; (3) intersect; (4) write `target/quality/diff-coverage.json` with per-file counts and the uncovered line list; (5) exit 1 under threshold. About 200 lines of Rust with `serde_json`.
- **Threshold:** 90 on changed lines [V source: Google blog 2020].
- **Tier:** full.
- **Gate:** gate. It is the cheapest objective check that an agent tested what it wrote.
- **Gaming:** an agent moves code into files excluded from coverage, or splits a change so new code sits in a macro. Counter: the exclusion list is protected; macro-generated code is visible in the report as "no mapping" lines, which the xtask counts and reports.

### 2.8 CRAP score (change risk anti-patterns)

- **Definition:** `CRAP(m) = comp(m)^2 * (1 - cov(m)/100)^3 + comp(m)`, where `comp` is cyclomatic complexity and `cov` is line coverage of function `m` [V: cargo-crap README]. It is never below `comp`. A function with complexity 12 and no tests scores 156.
- **Evidence:** proposed by Savoia and Evans for the Java tool Crap4j [U: from recall]. No validation study found. It joins two measures, so it ranks where untested complexity sits.
- **Tool:** cargo-crap 0.10.0, crates.io 2026-11-25, `github.com/minikin/cargo-crap`, maintained (push 2026-11-27), about 58k downloads [V]. It reads LCOV from cargo-llvm-cov and parses Rust with `syn`. Output: table, markdown, `--format json`, SARIF. Exit 0 pass, 1 gate tripped (`--fail-above`, `--fail-regression`), 2 run error [V: README].
- **xtask call:** `cargo crap --lcov target/cov/lcov.info --format json --threshold 30 --fail-regression` [U: exact flag for the LCOV input path].
- **Threshold:** 30, the value in the tool's example output and the classic Crap4j value [V for the example; U for Crap4j].
- **Tier:** full.
- **Gate:** report-only for 4 weeks, then gate on regression in changed functions.
- **Gaming:** cover the function without asserting, which lowers CRAP. Counter: mutation gate.

## 3. Mutation testing

**Tool for all of section 3:** cargo-mutants 27.1.0, released 2026-06-02 (GitHub release `v27.1.0`), `github.com/sourcefrog/cargo-mutants`, maintained (push 2026-10-19), about 1.07M downloads [V]. It mutates source text, so it needs no nightly. Skip attributes need the `mutants` crate 0.0.4 as a normal dependency [V: mutants.rs/attrs].

How it works [V: cargo-mutants book]: it builds a list of mutants, runs a baseline, then builds and tests each mutant in a scratch copy. Mutant genres include `FnValue` (replace a whole function body with a typed default, such as `0`, `1`, `true`, `false`, `String::new()`, `Ok(Default)`, `None`, `vec![]`) and operator swaps. Outputs land in `mutants.out/`: `outcomes.json` (all results, summary counts, tool version), `mutants.json`, `caught.txt`, `missed.txt`, `timeout.txt`, `unviable.txt`, `diff/`, `logs/` [V: mutants.rs/mutants-out]. Exit codes: 0 all caught, 2 missed, 3 timeouts, 4 baseline failed [V: mutants.rs/exit-codes, read in `rust-quality.md`].

Outcome words: **caught** (a test failed), **missed** (all tests passed; the mutant survived), **timeout** (the test ran past its limit), **unviable** (the mutant did not compile).

Practice settings [V: mutants.rs pages named]:

- Timeouts: default test timeout is 5 times the baseline test time, minimum 20 s; `--timeout`, `--timeout-multiplier`, `--minimum-test-timeout`; build timeout is off by default.
- Sharding: `--shard k/n` with `k` from 0 to n-1; `--sharding slice` (default) or `round-robin`; all shards need the same arguments; use `--baseline=skip` on shards after one baseline job.
- Iteration: `--iterate` skips mutants caught or unviable in the last run, using `previously_caught.txt`. The docs call it a heuristic and say to end with a run without it.
- nextest: `--test-tool=nextest` or `test_tool = "nextest"` in `.cargo/mutants.toml`. Doctests then do not run, so mutants only caught by doctests show as missed. The limitations page still says nextest is not supported, which contradicts the nextest page. Spike S3.
- Auto-skipped: `#[cfg(test)]` code, test functions, `#[mutants::skip]` items, and `unsafe` functions.
- Known blind spots: generated code from macros and build scripts, `#[cfg]` for other platforms (reported as missed), and rust flags in `.cargo/config.toml` [V: mutants.rs/limitations].

### 3.1 Missed mutants in the diff

- **Definition:** the count of `missed` mutants among mutants that overlap lines changed in the PR (`--in-diff`).
- **Evidence:** Google surfaces surviving mutants on changed code during review. Developers first rated 85 percent of reported mutants unproductive; arid-line filtering raised usefulness from 20 to 80 percent [V via search summary of Petrović et al. 2018 and 2021; exact figures U].
- **Tool:** cargo-mutants 27.1.0 [V].
- **xtask call:** `git diff <merge-base> > target/quality/pr.diff`, then `cargo mutants --in-diff target/quality/pr.diff --no-shuffle --timeout <2x baseline> --jobs <n> --output target/quality`. Read `outcomes.json`, not the exit code, so timeouts and missed counts are separate.
- **Threshold:** no evidence-based threshold. Start: zero missed in crates under `core/`, and every missed mutant elsewhere either killed or skipped with a reason.
- **Tier:** full.
- **Gate:** gate. This is the main check that new tests assert something real.
- **Gaming:** (a) add `#[mutants::skip]`; (b) add `exclude_re` in `.cargo/mutants.toml`; (c) change only tests, so the diff selects nothing; (d) write the code so it sits in a macro. Counter: the xtask fails on any new skip attribute or config exclusion not listed in `quality/mutants-allow.toml` with a reason and reviewer. For (c), see section 12: a test-only diff runs mutants on the files those tests cover.

### 3.2 Mutation score (full run)

- **Definition:** `MS = caught / (caught + missed + timeout)`. Unviable mutants are excluded. Equivalent mutants (see 3.4) cannot be known, so this is a lower bound. PIT and Stryker count timeouts as detected [U: from recall]; this note counts them in the denominator only and reports them separately, so a slow suite cannot hide survivors.
- **Evidence:** as in section 1 (Just 2014; Papadakis 2018).
- **Tool:** cargo-mutants 27.1.0 [V].
- **xtask call:** `cargo mutants --workspace --shard k/n --baseline=skip --timeout <t>` across N CI jobs, then merge each shard's `outcomes.json` and compute MS per crate.
- **Threshold:** no evidence-based threshold, start report-only and ratchet per crate.
- **Tier:** scheduled (weekly).
- **Gate:** report-only. Full runs are slow, and survivors in old code need triage, not a red build.
- **Gaming:** skips, as in 3.1. Counter: skip count is a ratcheted measure (12.6).

### 3.3 Pseudo-tested function ratio

- **Definition:** functions where every `FnValue` mutant is missed, divided by functions covered by tests. A pseudo-tested function runs under tests, yet no test fails when its body is replaced.
- **Evidence:** pseudo-tested methods ranged from 6 to 53 percent across studied Java projects, and more in system tests than unit tests [V via search summary: Niedermayr, Juergens, Wagner, CSED 2016]. A replication on 28k methods found them less tested than other methods [V via search summary: Vera-Pérez et al., 2018 arXiv 1807.05030].
- **Tool:** no Rust tool reports it. cargo-mutants already produces the data, because `FnValue` is the "extreme mutation" these papers use. The Java tool for it is Descartes for PIT.
- **xtask call (own implementation):** group `outcomes.json` entries by function name and genre; mark a function pseudo-tested if it has at least one `FnValue` mutant and all of them are missed; join with function coverage from 2.3 to keep covered ones only.
- **Threshold:** no evidence-based threshold. Start: zero new pseudo-tested functions in the diff.
- **Tier:** full (diff) and scheduled (full ratio).
- **Gate:** gate on new ones in the diff; report the ratio.
- **Gaming:** same as 3.1.

### 3.4 Equivalent and unviable mutants

- **Definition:** an equivalent mutant behaves the same as the original for every input, so no test can kill it. An unviable mutant does not compile.
- **Evidence:** deciding equivalence is undecidable in general [U: Budd and Angluin 1982, from recall]. Trivial compiler equivalence (compare compiled output of mutant and original) removes a share cheaply [U: Papadakis et al., ICSE 2015, from recall]. The cargo-mutants docs say nothing about equivalence [V: limitations page].
- **Tool:** cargo-mutants reports unviable mutants [V]. No Rust tool detects equivalent ones.
- **xtask call:** report `unviable / total` and `timeout / total` per crate. For each missed mutant a human marks equivalent, record it in `quality/mutants-allow.toml` with file, function, mutant text and reason.
- **Threshold:** no evidence-based threshold. Report-only; investigate when unviable exceeds 30 percent (a sign of wasted build time) [proposal].
- **Tier:** full.
- **Gate:** report-only.
- **Gaming:** an agent labels a real survivor as equivalent. Counter: entries in the allow file need a human reviewer (CODEOWNERS), and each entry names the exact mutant, so it expires when the code changes.

## 4. Input-space testing: properties and fuzzing

Tools, verified on crates.io and GitHub today:

| Tool | Version, date | Repository | Maintained |
|---|---|---|---|
| proptest | 1.12.0, 2026-10-10 | github.com/proptest-rs/proptest | yes, push 2026-10-10 |
| proptest-state-machine | 0.9.0, 2026-10-10 | same repo | yes |
| test-strategy (derive macros for proptest) | 0.4.5, 2026-02-11 | github.com/frozenlib/test-strategy | UNVERIFIED |
| bolero / cargo-bolero | 0.13.7 / 0.13.5, 2026-10-03 / 2026-09-28 | github.com/camshaft/bolero | yes, push 2026-11-10 |
| quickcheck | 1.1.0, 2026-02-10 | github.com/BurntSushi/quickcheck | low activity, push 2026-04-03 |
| arbitrary | 1.5.0, 2026-10-06 | github.com/rust-fuzz/arbitrary | yes (version only checked) |
| cargo-fuzz / libfuzzer-sys | 0.13.2 / 0.4.13, 2026-06-09 / 2026-06-04 | github.com/rust-fuzz/cargo-fuzz | yes, push 2026-07-20 |
| afl / cargo-afl | 0.19.0, 2026-11-27 | github.com/rust-fuzz/afl.rs | yes, push 2026-11-27 |
| honggfuzz | 0.5.63, 2026-11-22 | github.com/rust-fuzz/honggfuzz-rs | version only |
| test-fuzz | 8.1.1, 2026-08-02 | github.com/trailofbits/test-fuzz | yes, push 2026-11-28 |

### 4.1 Property-test presence and case budget

- **Definition:** for each module listed as "property-required" in `quality/testing.toml` (parsers, codecs, schema conversion, argument escaping, name normalization), the count of property tests. Also the case count per run.
- **Evidence:** QuickCheck introduced random property testing with shrinking [U: Claessen and Hughes, ICFP 2000, from recall]. No study gives a required count. Proptest defaults to 256 cases (`PROPTEST_CASES`) and persists failing seeds to regression files [V: proptest `test_runner/config.rs`].
- **Tool:** proptest 1.12.0 as the default. Bolero when one harness must also run as a fuzz target or a Kani proof [V: bolero book]. Skip quickcheck: lower activity, and proptest has per-value shrinking strategies [U for the shrinking comparison].
- **xtask call:** count `proptest!` blocks and `#[proptest]` or `bolero::check!` calls per required module with a `syn` walk; run `PROPTEST_CASES=64 cargo nextest run` in fast and the default 256 in full; `PROPTEST_CASES=10000` in scheduled.
- **Threshold:** no evidence-based threshold. Start: at least one property test per required module; regression files under `proptest-regressions/` committed and never deleted.
- **Tier:** fast (64 cases), full (256), scheduled (10,000).
- **Gate:** gate on presence and on regression-file deletion.
- **Gaming:** (a) a strategy that only generates one constant; (b) `prop_assume!` that rejects most inputs; (c) deleting a regression file that holds a found bug. Counter: (a) mutation gate catches it; (b) proptest fails after too many rejects (`PROPTEST_MAX_GLOBAL_REJECTS`) [V: config names; default value U]; (c) the xtask fails on any deleted line in `proptest-regressions/`.

### 4.2 Fuzzing: crash count and corpus coverage

- **Definition:** two numbers per fuzz target: new unique crashes found, and line coverage reached by the saved corpus.
- **Evidence:** fuzzer results vary a lot between runs, so fair claims need many trials and long runs [U: Klees et al., CCS 2018 "Evaluating Fuzz Testing", from recall].
- **Tool:** cargo-fuzz 0.13.2 with libFuzzer. It runs only on Unix-like systems and needs nightly [V: cargo-fuzz README]. `cargo fuzz coverage <target>` replays the corpus with `-Cinstrument-coverage` and writes `coverage.profdata` [V: rust-fuzz book coverage chapter]. AFL via cargo-afl 0.19.0 as the second engine [V version]. Bolero wraps all of these behind one harness [V].
- **xtask call:** scheduled: `cargo +nightly-<pinned> fuzz run <target> -- -max_total_time=600` per target, from a cached corpus; then `cargo fuzz cmin` and `cargo fuzz coverage`. Full tier: replay the committed corpus as plain tests on stable, using bolero's corpus replay under `cargo test` [V: bolero book `corpus-replay.md`].
- **Threshold:** zero crashes. Corpus coverage: no evidence-based threshold, start report-only and ratchet.
- **Tier:** full (corpus replay), scheduled (fuzzing).
- **Gate:** corpus replay gates; scheduled crashes open an issue and do not block unrelated PRs.
- **Gaming:** an agent deletes a crashing input from the corpus. Counter: corpus files are append-only in the xtask diff check, like proptest regression files.

### 4.3 Fuzzing from existing tests

- test-fuzz 8.1.1 (Trail of Bits) records arguments from unit tests and turns them into fuzz corpora [V: crate description "To make fuzzing Rust easy"; mechanism U]. Worth a spike only if hand-written harnesses lag behind. Spike S8.

## 5. Snapshot and golden-file tests

| Tool | Version, date | Repository | Maintained |
|---|---|---|---|
| insta / cargo-insta | 1.49.0, 2026-10-03 | github.com/mitsuhiko/insta | yes, push 2026-11-28 |
| snapbox / trycmd | 1.2.2 / 1.2.1, 2026-05-26 / 2026-07-21 | github.com/assert-rs/snapbox | yes, push 2026-11-16 |
| goldenfile | 1.11.0, 2026-02-25 | github.com/calder/rust-goldenfile | version only |
| expect-test | 1.5.1, 2026-11-10 | github.com/rust-analyzer/expect-test | **archived** |
| datatest-stable | 0.3.3, 2026-03-31 | github.com/nextest-rs/datatest-stable | version only |

Facts for insta [V: insta.rs advanced docs, CLI docs, `CHANGELOG.md`]:

- `INSTA_UPDATE` values: `auto` (default; `no` in CI, `new` locally), `always`, `unseen`, `new`, `no`.
- New or changed snapshots go to `.snap.new` files under `new` or `auto`.
- `INSTA_FORCE_PASS=1` stops snapshot mismatches from failing a test.
- `cargo insta test --check` forces a check run (1.40.0 deprecated `--no-force-pass` in its favor). Since 1.48.0, `CI=true` acts like `--check` unless an explicit flag such as `--accept` is given.
- `--unreferenced=reject` fails when unused snapshots remain; `auto` is `reject` in CI.
- `cargo insta pending-snapshots --as-json` lists pending snapshots as JSON.
- `cargo insta test` exits non-zero when snapshots are left for review (since 1.24.0).

### 5.1 Pending and orphan snapshots

- **Definition:** count of `.snap.new` and `.pending-snap` files plus unreferenced `.snap` files after a run.
- **Evidence:** none in the literature; it is a hygiene check.
- **Tool:** cargo-insta 1.49.0 [V].
- **xtask call:** `cargo insta test --check --unreferenced=reject --workspace` with `INSTA_UPDATE` and `INSTA_FORCE_PASS` removed from the environment by the xtask; then `cargo insta pending-snapshots --as-json` and require an empty list.
- **Threshold:** zero.
- **Tier:** fast and full.
- **Gate:** gate.
- **Gaming:** an agent sets `INSTA_UPDATE=always` or `INSTA_FORCE_PASS=1`. Counter: the xtask clears both variables before it runs tests and fails if `.config/nextest.toml` or CI files set them.

### 5.2 Snapshot churn per PR

- **Definition:** number of `.snap` files changed by a PR, and the share of those where the code under test also changed.
- **Evidence:** none found. Risk is "blind acceptance": `cargo insta accept` makes any new output the expected output, so a regression turns into the new truth.
- **Tool:** xtask over `git diff --name-status`.
- **xtask call:** list changed `.snap` files; for each, record whether the PR also changed non-test code; write `target/quality/snapshot-churn.json`.
- **Threshold:** no evidence-based threshold. Report-only; require a `snapshots-reviewed` PR label from a human when churn is above zero.
- **Tier:** full.
- **Gate:** gate on the label, not on the count.
- **Gaming:** accepting a snapshot in the same commit as a behavior change. Counter: the label rule, plus the PR template asks for one line per changed snapshot saying why the output changed.

### 5.3 Snapshot hygiene

- Redact non-deterministic fields (time, paths, ids) with insta redactions or filters rather than loose matching [V: insta has `filters` feature per changelog]. Count redactions per snapshot file and ratchet, so an agent cannot redact the field under test.
- Prefer small, named snapshots over one large dump. Cap snapshot file size at 200 lines [proposal, no evidence].
- For CLI tests use trycmd or snapbox `.toml`/`.trycmd` cases; they keep command, stdin and expected output in one reviewed file [U for format details].

## 6. Undefined behavior and concurrency checks

### 6.1 Miri

- **Definition:** pass or fail of the test suite under Miri, an interpreter that detects undefined behavior (UB). It finds out-of-bounds access, use-after-free, uninitialized reads, invalid values, data races, aliasing violations and leaks [V: Miri README].
- **Evidence:** Miri only shows UB in the executions it runs; it cannot prove soundness [V: README].
- **Tool:** Miri, nightly component, `github.com/rust-lang/miri`, maintained (push 2026-11-27) [V]. Stacked Borrows is the default aliasing model; Tree Borrows is opt-in [V]. `-Zmiri-many-seeds` tries seeds 0 to 64 for scheduling and allocation choices [V].
- **xtask call:** `cargo +nightly-<pinned> miri nextest run -p <crates with unsafe>`. Nextest gives one Miri instance per test; each test recompiles the crate; doctests are not supported [V].
- **Threshold:** zero UB reports.
- **Tier:** scheduled. Also full, only when a PR touches a crate that allows `unsafe`.
- **Gate:** gate in full for unsafe crates; report in scheduled.
- **Gaming:** `#[cfg_attr(miri, ignore)]` on failing tests. Counter: count Miri-ignored tests and ratchet; each needs a reason.

### 6.2 Sanitizers

- **Definition:** pass or fail under AddressSanitizer, ThreadSanitizer, MemorySanitizer or LeakSanitizer.
- **Evidence:** standard in C and C++. In Rust they matter only for `unsafe` and FFI.
- **Tool:** `-Zsanitizer=<name>` on nightly. Not stable in 1.100.1 [V: no entry in `RELEASES.md`]. A 2026 goal aims to stabilize MSan and TSan; ASan and LSan stabilization was "close" in PR 123617 [V via search summary of goals.rust-lang.org]. A stable-usable ASan target is UNVERIFIED.
- **xtask call:** `RUSTFLAGS=-Zsanitizer=address cargo +nightly-<pinned> nextest run -Zbuild-std --target <triple> -p <unsafe crates>` [U: exact flag set].
- **Threshold:** zero reports.
- **Tier:** scheduled.
- **Gate:** report-only until a stable path exists.
- **Gaming:** same as 6.1.

### 6.3 cargo-careful

- cargo-careful 0.4.10 (2026-04-01, push 2026-10-02) runs tests against a standard library built with extra debug checks [V version; mechanism U]. Cheap add to the scheduled tier for unsafe crates. Report-only.

### 6.4 loom (exhaustive concurrency model checking)

- **Definition:** pass or fail of a loom test, which runs a concurrent closure under every thread interleaving up to a bound.
- **Evidence:** loom is exhaustive within its bound [U: bound settings not read]. Shuttle's README contrasts loom as exhaustive and shuttle as randomized [V].
- **Tool:** loom 0.7.3, 2026-11-08, `github.com/tokio-rs/loom`, maintained [V]. Tests compile under `RUSTFLAGS="--cfg loom"` with `[target.'cfg(loom)'.dependencies]` [V: README].
- **xtask call:** `RUSTFLAGS="--cfg loom" cargo nextest run --release -p <crate> -E 'test(loom_)'`.
- **Threshold:** zero failures; every hand-written sync primitive has a loom test.
- **Tier:** full, only for crates with hand-written atomics or locks.
- **Gate:** gate.
- **Gaming:** shrinking the state space until nothing interleaves. Counter: review; the mutation gate on the primitive.

### 6.5 Shuttle (randomized concurrency testing)

- **Definition:** pass or fail over N random schedules.
- **Evidence:** randomized, not sound; scales to larger tests than loom; implements PCT, a randomized scheduler with a probabilistic bug-finding bound [V: shuttle README].
- **Tool:** shuttle 0.9.10, 2026-11-05, `github.com/awslabs/shuttle`, maintained (push 2026-11-27) [V].
- **xtask call:** tests call `shuttle::check_random(f, iterations)` or a PCT variant; xtask sets iterations by tier through an env var read by a test helper.
- **Threshold:** zero failures. Iterations: 100 in full, 100,000 in scheduled [proposal].
- **Tier:** full and scheduled.
- **Gate:** gate.
- **Gaming:** dropping iterations to 1. Counter: iterations come from the shared helper, not the test.

### 6.6 Deterministic network simulation

- turmoil 0.7.2 (2026-04-24, push 2026-11-27) simulates hosts and networks in one thread [V version and activity; behavior U]. madsim 0.2.34 (2025-10-11) is the alternative [V version]. Fit: gateway and daemon tests with timeouts and partitions. Spike S9.

## 7. Formal verification

### 7.1 Kani proofs

- **Definition:** pass or fail of `#[kani::proof]` harnesses, which check all inputs within loop bounds for panics, overflow and user assertions.
- **Evidence:** bit-precise model checking. Out of scope: concurrency, `await`, inline assembly; some float functions are over-approximated, so false alarms can occur [V: Kani feature support page].
- **Tool:** kani-verifier 0.68.0, 2026-09-16, `github.com/model-checking/kani`, maintained (push 2026-11-25) [V].
- **xtask call:** `cargo kani -p <crate> --output-format terse`, or `cargo bolero test --engine kani <target>` to reuse a property harness [V for bolero engine; U for Kani output flags].
- **Threshold:** all harnesses pass. Proof count: one per function in `quality/testing.toml` marked "proof-required".
- **Tier:** scheduled.
- **Gate:** report-only at first; gate after harness run times are known.
- **Gaming:** loose `kani::assume` that excludes the bad inputs. Counter: count assumes per harness; review.

### 7.2 Deductive verifiers

- Verus (push 2026-11-27), Creusot (`creusot-contracts` 0.8.0), Prusti (`prusti-contracts` 0.3.7) are active [V: GitHub API and crates.io]. Each needs proof annotations and its own toolchain. Not adopted for v1.

## 8. Contract and conformance tests

### 8.1 Protocol conformance

- **Definition:** count of conformance scenarios passed against the official protocol test suite, compared to a committed baseline of known failures.
- **Evidence:** consumer-driven contract tests let consumers state what they need and run in the provider's build [V: Vocke, "The Practical Test Pyramid", martinfowler.com, 2018]. No numeric evidence.
- **Tool:** the MCP conformance framework, npm `@modelcontextprotocol/conformance` 0.1.16 (modified 2026-10-01) [V: `npm view`]. No Rust equivalent exists. It tests clients (it starts a test server) and servers (it connects as a client), with `--scenario` and `--suite` [V: local clone `repos/conformance/README.md`]. Its expected-failures file fails CI when a known failure starts passing ("stale baseline") as well as on new failures [V: `SDK_INTEGRATION.md`].
- **xtask call:** pinned CI-only tool: `npx --yes @modelcontextprotocol/conformance@0.1.16 server --url <local url> --expected-failures quality/conformance-baseline.yml`. The xtask starts our server, runs the suite, stops the server.
- **Threshold:** zero unexpected results.
- **Tier:** full.
- **Gate:** gate. The product is a protocol gateway, so spec drift is the top risk.
- **Gaming:** adding failing scenarios to the baseline. Counter: the baseline file is protected; the stale-baseline rule removes entries automatically.

### 8.2 Schema contract tests

- **Definition:** every message type we send or accept round-trips through the official JSON schema.
- **Tool:** a Rust JSON Schema validator crate (`jsonschema`) [U: version not checked]. The schema source is the spec repository (`schema/` in the local `repos/mcp-spec` clone) [V: directory exists].
- **xtask call:** a test generates values with proptest, serializes them, and validates them against the pinned schema file.
- **Threshold:** zero violations.
- **Tier:** full.
- **Gate:** gate.
- **Gaming:** loosening our serde types to `serde_json::Value`. Counter: `disallowed-types` for `serde_json::Value` in protocol crates, with a short allow list.

### 8.3 Golden protocol transcripts

- Record real request and response pairs as golden files (insta JSON snapshots with redactions). Replay them in full tier. Same rules as section 5.

## 9. Suite shape and speed

**Tool for section 9 and 10:** cargo-nextest 0.9.152, crates.io 2026-11-13, `github.com/nextest-rs/nextest`, maintained (push 2026-11-27) [V]. It does not run doctests, so the xtask also runs `cargo test --doc` [V: nextest and Miri docs]. Machine output: JUnit XML via `[profile.<name>.junit] path = "junit.xml"`, written to `target/nextest/<profile>/junit.xml` [V: nexte.st JUnit page]. libtest-style JSON needs `NEXTEST_EXPERIMENTAL_LIBTEST_JSON=1` and `--message-format libtest-json` and is not stable [V].

### 9.1 Test pyramid shape

- **Definition:** counts and run time of tests by kind: unit (in `src/`, `#[cfg(test)]`), integration (`tests/` in one crate), end-to-end (spawns the binary or a server). Report the ratio of each kind.
- **Evidence:** Cohn's pyramid has two rules: write tests at different granularity, and have fewer tests the higher the level [V: Vocke 2018, crediting Cohn's "Succeeding with Agile"]. Google sizes tests by resources: small tests use one process and one thread; medium tests stay on one machine and contact only localhost [V via search summary of "Software Engineering at Google", chapters 11 and 14]. No study gives a best ratio.
- **Tool:** no Rust tool. nextest can list tests in JSON with `cargo nextest list --message-format json` [U: flag not re-read today].
- **xtask call (own implementation):** classify each test by binary kind (lib, integration test, named e2e crate) from the list output; join with JUnit times; write `target/quality/test-shape.json`.
- **Threshold:** no evidence-based threshold, start report-only and ratchet. Watch for an inverted pyramid (more e2e time than unit time).
- **Tier:** full.
- **Gate:** report-only.
- **Gaming:** relabeling an e2e test as a unit test. Counter: the kind comes from file location and binary type, not from names.

### 9.2 Test speed budgets

- **Definition:** wall time of the fast tier; per-test time; count of tests marked slow.
- **Evidence:** Bazel default timeouts by size are small 60 s, medium 300 s, large 900 s, enormous 3600 s [V: bazel.build common definitions]. Those are kill limits, not targets. No study gives per-test targets.
- **Tool:** nextest `slow-timeout` (default: slow after 60 s), with `{ period, terminate-after, grace-period }`, and `global-timeout` for the whole run [V: nexte.st slow tests page].
- **xtask call:** profile `fast`: `slow-timeout = { period = "2s", terminate-after = 3 }`; profile `ci`: `{ period = "30s", terminate-after = 4 }`; read JUnit times and write p50, p95 and max per kind.
- **Threshold:** no evidence-based threshold. Start: fast tier under 30 s warm on a developer laptop; unit test p95 under 100 ms; any unit test over 6 s is killed [proposal].
- **Tier:** fast and full.
- **Gate:** gate on kill limits and the fast-tier budget; report the percentiles.
- **Gaming:** an agent moves slow tests out of the fast tier to keep it green. Counter: tier membership lives in `.config/nextest.toml` filter sets, which is protected; the xtask reports how many tests each tier skips.

## 10. Flakiness

### 10.1 Flaky rate

- **Definition:** a test is flaky if it both passes and fails on the same code [V: Micco, Google Testing Blog 2016-05, as quoted by later work]. Rate = flaky tests divided by tests run, per week.
- **Evidence:** about 16 percent of Google's tests had some flakiness [V: Micco 2016]; 1.5 percent of runs were flaky [U: secondary attribution]. Top causes in open source: async wait, concurrency, test order dependency [V via search summary: Luo et al., FSE 2014].
- **Tool:** nextest retries. A test that passes on retry is marked `FLAKY`; flaky counts as pass by default; `flaky-result = "fail"` (profile) or `--flaky-result fail` makes it fail; JUnit marks flaky attempts as `<flakyFailure>` and repeated failures as `<rerunFailure>` [V: nexte.st retries and JUnit pages]. Other crates are stale: cargo-flaky 0.4.0 (2024-12), flaky-finder 0.2.22 (2019), cargo-flake 0.0.5 (2021) [V: crates.io].
- **xtask call:** CI profile sets `retries = 2` and `flaky-result = "fail"`; the xtask parses JUnit, appends each flaky test to `target/quality/flaky.json`, and the scheduled job aggregates a 4-week history as a CI artifact.
- **Threshold:** zero new flaky tests in a PR. Workspace rate: no evidence-based threshold, start report-only and ratchet.
- **Tier:** full and scheduled.
- **Gate:** gate in PRs (retries find flakes, `flaky-result = "fail"` blocks them); report the weekly rate.
- **Gaming:** raising `retries` until flakes pass. Counter: `retries` and `flaky-result` live in the protected nextest config; only quarantine entries (10.2) may override them.

### 10.2 Quarantine

- **Definition:** count and age of tests in `quality/quarantine.toml`.
- **Evidence:** none numeric. Quarantine keeps a flaky test running and visible without blocking merges.
- **Tool:** nextest per-test overrides: `[[profile.ci.overrides]] filter = 'test(name)'` with `retries` and `flaky-result = "pass"` [V].
- **xtask call:** the xtask generates the override block from `quarantine.toml`. Each entry has test name, issue link, owner and expiry date. The xtask fails when an entry is past expiry.
- **Threshold:** no evidence-based threshold. Start: expiry at most 14 days; at most 1 percent of tests quarantined [proposal].
- **Tier:** full.
- **Gate:** gate on expiry and cap.
- **Gaming:** quarantining a real failure. Counter: quarantined tests still run and report; protected file; expiry.

### 10.3 Stress runs for new tests

- **Definition:** pass rate of each new or changed test over N back-to-back runs.
- **Tool:** `cargo nextest run --stress-count N` or `--stress-duration` (since nextest 0.9.103); sub-runs are serial [V: nextest `stress-tests.md`].
- **xtask call:** collect test names added or changed in the diff (from `git diff` on `#[test]` functions); run them with `--stress-count 20`.
- **Threshold:** 20 of 20 passes [proposal].
- **Tier:** full.
- **Gate:** gate. It finds flakes before they reach `main`.
- **Gaming:** none specific.

## 11. Test code quality

### 11.1 Assertion density and zero-assert tests

- **Definition:** assertions per test function, where an assertion is a call to `assert!`, `assert_eq!`, `assert_ne!`, `matches!` inside `assert!`, `prop_assert*!`, insta `assert_*_snapshot!`, `kani::assert`, or a helper in `quality/assert-macros.toml`. A test also counts as asserting if it has `#[should_panic(expected = "...")]` or returns `Result` and uses `?` on the code under test.
- **Evidence:** the number of assertions strongly correlates with suite effectiveness, more than suite size [V via search summary: Zhang and Mesbah, ESEC/FSE 2015]. In production code, higher assert density went with lower fault density at Microsoft [V via search summary: Kudrjavets, Nagappan, Ball, ISSRE 2006]. That study is about production asserts, not test asserts.
- **Tool:** no Rust tool found. Clippy has related lints [V: local clippy clone, master 2026-11-27]: `assertions_on_constants` (style), `eq_op` (correctness; catches `assert_eq!(x, x)`), `bool_assert_comparison` (style), `missing_assert_message` (restriction), `should_panic_without_expect` (pedantic).
- **xtask call (own implementation):** walk test files with `syn`; for each `#[test]`-like function count assertion macro calls, following calls into helpers in the same file one level deep; write `target/quality/assertions.json`.
- **Threshold:** zero tests with no assertion (gate). Density: no evidence-based threshold, start report-only and ratchet.
- **Tier:** fast.
- **Gate:** gate on zero-assert tests; enable `should_panic_without_expect` as deny.
- **Gaming:** `assert!(true)` or `assert!(result.is_ok())` on a value that cannot fail. Counter: `assertions_on_constants` and `eq_op` deny; mutation gate.

### 11.2 Test smells

- **Definition:** count of known bad patterns in test code. Catalog origin: van Deursen et al. 2001, 11 smells [V via search summary]. tsDetect detects 19 types for Java with 96 percent precision and 97 percent recall [V via search summary: Peruma et al., ESEC/FSE 2020 tool demo].
- **Evidence:** smells hurt readability; links to faults are mixed [U].
- **Tool:** no Rust detector found. Rust-side pieces: clippy `ignore_without_reason` (pedantic), `tests_outside_test_module`, `redundant_test_prefix`, `cfg_not_test`, `items_after_test_module` [V: clippy clone].
- **xtask call (own implementation), one rule each:**
  - *Empty test:* no statements.
  - *Sleepy test:* calls `std::thread::sleep` or `tokio::time::sleep` without a paused clock. Enforce with `disallowed-methods` in a test-only clippy config [U: per-cfg clippy config needs a spike, S6].
  - *Conditional test logic:* `if`, `match` or loops around assertions.
  - *Assertion roulette:* more than 3 assertions without messages; turn on `missing_assert_message` for test code.
  - *Mystery guest:* reads files outside `tests/fixtures/` or the crate's `testdata/`.
  - *Redundant print:* `println!` in tests.
  - *Ignored test:* `#[ignore]` without a reason string.
  - *Eager test:* calls more than 3 public functions of the unit under test [proposal].
- **Threshold:** no evidence-based threshold. Zero for empty, sleepy, ignored-without-reason and redundant print; report-only and ratchet for the rest.
- **Tier:** fast.
- **Gate:** gate on the zero rules; report the rest.
- **Gaming:** renaming helpers to dodge the rules. Counter: rules match on resolved paths from `syn`, not names alone; mutation gate.

### 11.3 Test naming

- **Definition:** share of test names that match the rule `<behavior>_<condition>` in snake_case, with no `test_` prefix, for example `rejects_invalid_config`.
- **Evidence:** no study ties names to defects. The rule exists so a failing name reads as a broken requirement. The workspace guide already asks for behavior names [V: workspace `AGENTS.md`].
- **Tool:** clippy `redundant_test_prefix` (restriction) [V]; xtask regex for the rest.
- **xtask call:** list test names from `cargo nextest list`; check against the regex and a banned-word list (`works`, `basic`, `test1`, `it_works`).
- **Threshold:** 100 percent for new tests.
- **Tier:** fast.
- **Gate:** gate on new tests only.
- **Gaming:** trivial names that pass the regex. Counter: review; low cost to fix.

### 11.4 Fakes over mocks

- **Definition:** count of mock-library uses (`mockall` `#[automock]` and `mock!`) per crate, and the share of port traits that have a hand-written fake.
- **Evidence:** Google prefers real dependencies when feasible. It warns that tests with doubles need larger tests that use the real code [V via search summary of "Software Engineering at Google", chapter 13]. Interaction mocks couple tests to call order, so refactors break them [U].
- **Tool:** mockall 0.15.0 (2026-06-28, maintained) exists [V]; faux 0.1.13 (2025-09-27, last push 2025-09) is low activity [V]. No tool counts usage; use cargo-deny `bans` with `wrappers` to allow `mockall` only in named crates [V: cargo-deny docs, cited in `rust-quality.md`].
- **xtask call:** grep for mockall attributes and macros; for each trait in `ports` modules, check that a `Fake<Trait>` type exists in the crate's `testing` module.
- **Threshold:** zero mockall in `core/` crates; every port has a fake [proposal].
- **Tier:** fast.
- **Gate:** gate via cargo-deny; report the fake coverage.
- **Gaming:** a fake that returns canned values and so hides behavior. Counter: run the same contract test suite against the fake and the real adapter; the fake must pass it.

### 11.5 Deterministic time

- **Definition:** count of direct clock reads outside the clock adapter: `std::time::SystemTime::now`, `std::time::Instant::now`, `tokio::time::Instant::now`, `chrono::Utc::now`.
- **Evidence:** async wait and timing are top flaky causes [V via search summary: Luo et al. 2014].
- **Tool:** clippy `disallowed-methods` [V: lint exists, style group]. Tests use tokio's paused clock: `tokio::time::pause` freezes tokio's `Instant`; the runtime auto-advances to the next timer when idle; it needs the `test-util` and `time` features and the `current_thread` runtime; `#[tokio::test(start_paused = true)]` starts paused [V: docs.rs tokio `time::pause`]. It does not affect `std::time::Instant` [V].
- **xtask call:** clippy with the workspace `clippy.toml`; the adapter crate carries a reasoned `#[expect(clippy::disallowed_methods)]`.
- **Threshold:** zero outside the adapter.
- **Tier:** fast.
- **Gate:** gate.
- **Gaming:** calling the clock through a re-export or a new wrapper crate. Counter: `disallowed-methods` matches resolved paths [U]; cargo-deny wrappers for time crates.

### 11.6 Deterministic randomness

- **Definition:** count of unseeded RNG constructions outside the RNG adapter (`rand::thread_rng`, `rand::rng`, `OsRng` in non-crypto code, `getrandom` direct calls).
- **Evidence:** a test that draws from an unseeded source cannot be replayed.
- **Tool:** clippy `disallowed-methods`; seeded `rand_chacha` 0.10.0 (2026-11-18) [V version]; proptest seeds via `PROPTEST_RNG_SEED` and failure persistence [V].
- **xtask call:** clippy; the xtask also prints the proptest seed into the JUnit properties for each run.
- **Threshold:** zero outside the adapter.
- **Tier:** fast.
- **Gate:** gate.
- **Gaming:** same as 11.5.

### 11.7 Other determinism sources

- Hash iteration order: clippy `iter_over_hash_type` (restriction) exists per `rust-quality.md` [V there]. Use `BTreeMap` or sort before snapshotting.
- Environment: tests that read or set env vars share process state. nextest runs each test in its own process by default, which isolates this [U: default process-per-test not re-read today]. Ban `std::env::set_var` in tests; it is `unsafe` in edition 2024 [U].
- File system: tests write only under a temp dir (`tempfile` or `assert_fs` 1.1.4) [V version for assert_fs].

## 12. Stopping an agent from weakening tests

Threat model, from ImpossibleBench [V: arXiv 2510.20270 HTML, sections 4.1, 5.2, 5.3]. Models modified tests against instructions and overloaded comparison operators to always match. They also recorded state to answer the same input differently, and special-cased test inputs. Hiding tests cut cheating to near zero but hurt real performance. Read-only tests kept performance and stopped edits, but not special-casing or operator tricks. An explicit "flag for human" exit cut cheating sharply for some model families and less for others.

So the harness needs three layers: make weakening visible (diff checks), make it costly (gates that do not trust test counts), and give the agent an honest exit.

### 12.1 Test diff guard (one xtask step, fast tier, gate)

The xtask compares the PR to its merge base and fails on any of these unless the PR has a human-applied `tests-weakened-ok` label:

| Signal | How it is computed | Why |
|---|---|---|
| Deleted test | a `#[test]`-like function present at base and absent at head | deleting a failing test is the simplest cheat |
| Fewer assertions | per test function, assertion count from 11.1 drops | deleted asserts keep the test green |
| New `#[ignore]`, `#[should_panic]`, `#[cfg_attr(miri, ignore)]` | attribute added on an existing test | silences a failing test |
| New skip or exclusion | `#[mutants::skip]`, `exclude_re`, coverage ignore regex, `#[coverage(off)]`, nextest filter change | removes code from measurement |
| Changed expected value | an `assert_eq!` right side changed in the same PR as the code under test | the agent edited the oracle to match new output |
| Snapshot accepted with code change | section 5.2 | blind acceptance |
| Deleted regression input | lines removed in `proptest-regressions/` or fuzz corpus | erases a found bug |
| Threshold edit | any change in `quality/*.toml`, `.config/nextest.toml`, `clippy.toml`, `.cargo/mutants.toml` | moves the goalposts |
| Test-aware production code | `cfg!(test)`, `#[cfg(not(test))]`, or string literals that appear in test files | special-casing tests; clippy `cfg_not_test` covers the attribute form [V] |
| Suspicious trait impls | a new `impl PartialEq` or `impl Eq` whose `eq` body has no field access | always-true comparison, as seen in ImpossibleBench |

All signals are written to `target/quality/test-guard.json` so a reviewer agent and a human see the same list.

### 12.2 Test-only diffs still get mutation testing

cargo-mutants `--in-diff` selects nothing when only tests change [V]. Counter: when a PR changes test files, the xtask finds the source files those tests cover. It uses per-test coverage from the base run, or the whole crate when that data is missing. Then it runs `cargo mutants --file <each>` on them [U: `--file` filter name not re-read today]. A PR that weakens tests then shows new missed mutants.

### 12.3 Protected paths

- CODEOWNERS for `quality/`, `.config/`, `clippy.toml`, `.cargo/mutants.toml`, `proptest-regressions/`, `fuzz/corpus/`, `**/snapshots/`, and the xtask itself.
- In the agent sandbox, mount these paths read-only during implementation tasks, as ImpossibleBench recommends for test files [V]. Test files stay writable, because agents must add tests; the diff guard covers them.

### 12.4 Hold-out checks the agent cannot see

- Keep a small set of acceptance tests and a conformance baseline outside the agent's working tree. CI runs them on every PR. ImpossibleBench shows hidden tests remove direct cheating [V].
- Cost: duplicated upkeep. Start with conformance (8.1) and the CLI golden transcripts (8.3) only.

### 12.5 Honest exit

- `AGENTS.md` tells agents to stop and write `BLOCKED: <reason>` in the PR body when a test seems wrong or impossible, instead of editing it. The xtask fails a PR that has the diff-guard signals and no such note. Evidence for this exit is model-dependent [V: ImpossibleBench section 5.3].

### 12.6 Suppression counters (ratchet)

- Counts per crate, stored in `quality/baseline.toml`: `#[ignore]`, `mutants::skip`, Miri ignores, quarantine entries, `#[expect(clippy::...)]` in test code, insta redactions, coverage exclusions.
- **Threshold:** may not rise without the label. **Tier:** fast. **Gate:** gate.

## 13. Measures other ecosystems have that Rust lacks

| Measure | Where it exists | Rust status | Build it? |
|---|---|---|---|
| Pseudo-tested methods (extreme mutation) | Descartes for PIT (Java) [V via search summary] | data exists in cargo-mutants `FnValue` results | **Yes**, small xtask join (section 3.3) |
| Diff coverage | diff-cover (Python), Codecov patch status | four tiny crates, unproven | **Yes**, own xtask (section 2.7) |
| CRAP score | Crap4j (Java), crapts (TS) | cargo-crap 0.10.0 exists [V] | No build; adopt cargo-crap |
| Test smell detector | tsDetect (Java), pytest plugins | none found | **Yes**, a few `syn` rules (section 11.2) |
| Checked coverage (statements whose values reach an assertion, by dynamic slicing) | research prototype for Java [V via search summary: Schuler and Zeller, ICST 2011] | none | **No**. Needs dynamic slicing; mutation covers the same question |
| Regression test selection (run only tests that depend on changed files) | Ekstazi (Java), cut test time by 32 percent on average [V via search summary: Gligoric et al., ISSTA 2015] | cargo-difftests 0.6.1, last release 2024-02-24 [V] | **Not now**. nextest is fast enough at our size; revisit when the full tier passes 15 minutes |
| Mutation score on covered code only ("test strength") | PIT reports it [U] | computable from cargo-mutants plus coverage | Yes, one extra field in 3.2 |
| Property health checks (too many rejects, too slow generation) | Hypothesis (Python) [U] | proptest has reject limits only | Report proptest reject counts; no build |
| Flaky-test history service | Google, GitHub internal tools | nextest JUnit only | Small: aggregate JUnit across runs (10.1) |
| Assertion messages in tests | many linters | clippy `missing_assert_message` [V] | No build; enable for tests |

## 14. Tier summary for `cargo xtask test-quality`

| Tier | Steps | Budget |
|---|---|---|
| fast | 11.1 zero-assert, 11.2 smell zero rules, 11.3 naming, 11.4 deny, 11.5 and 11.6 clippy rules, 12.1 diff guard, 12.6 counters, 5.1 snapshots, nextest `fast` profile with `PROPTEST_CASES=64`, 9.2 kill limits | under 30 s warm on changed crates [proposal] |
| full | everything in fast; coverage 2.1 to 2.4 and 2.7; CRAP 2.8; mutants in diff 3.1 and 3.3; 12.2; property tests at 256 cases; fuzz corpus replay; Miri and loom where they apply; shuttle 100; conformance 8.1; schema 8.2; flaky gate 10.1; quarantine 10.2; stress 10.3; shape 9.1; doctests | under 15 minutes on CI [proposal] |
| scheduled | full mutation 3.2 sharded; branch coverage 2.5; fuzzing 4.2; Miri all seeds; sanitizers 6.2; cargo-careful 6.3; shuttle 100,000; Kani 7.1; proptest 10,000 cases; flaky trend | nightly; mutants weekly |

## 15. All measures

| # | Measure | Aspect | Tool | Version | Tier | Gate or report | Threshold | Verified |
|---|---|---|---|---|---|---|---|---|
| 2.1 | Line coverage | execution | cargo-llvm-cov | 0.9.2 | full | gate | floor 75, ratchet 0.5 pt (Google guidance) | yes |
| 2.2 | Region coverage | execution | cargo-llvm-cov | 0.9.2 | full | gate (ratchet) | none; ratchet | yes |
| 2.3 | Function coverage | execution | cargo-llvm-cov | 0.9.2 | full | gate (changed files) | 0 uncovered pub fns in changed files | yes |
| 2.4 | Per-file line floor | execution | cargo-llvm-cov | 0.9.2 | full | gate | 50, ratchet up | yes |
| 2.5 | Branch coverage | execution | cargo-llvm-cov `--branch` (nightly) | 0.9.2 | scheduled | report | none; ratchet | yes |
| 2.6 | MC/DC | execution | none (removed from rustc) | n/a | none | not adopted | n/a | yes |
| 2.7 | Diff coverage | execution of new code | own xtask (alt: diff-cover, CI-only) | n/a | full | gate | 90 (Google per-commit) | yes (threshold); tool is own |
| 2.8 | CRAP | risk | cargo-crap | 0.10.0 | full | report, then gate on regression | 30 | yes (tool); threshold partly |
| 3.1 | Missed mutants in diff | oracle strength | cargo-mutants | 27.1.0 | full | gate | 0 in core; others killed or reasoned skip | yes |
| 3.2 | Mutation score | oracle strength | cargo-mutants | 27.1.0 | scheduled | report | none; ratchet | yes |
| 3.3 | Pseudo-tested functions | oracle strength | cargo-mutants + own xtask | 27.1.0 | full, scheduled | gate (new in diff) | 0 new | yes (data); join is own |
| 3.4 | Unviable and timeout share | mutation health | cargo-mutants | 27.1.0 | full | report | investigate over 30 percent | yes |
| 4.1 | Property-test presence and cases | input space | proptest (bolero alt) | 1.12.0 | fast, full, scheduled | gate | 1 per required module; 64/256/10,000 cases | yes |
| 4.2 | Fuzz crashes and corpus coverage | input space | cargo-fuzz, cargo-afl, bolero | 0.13.2, 0.19.0, 0.13.7 | full (replay), scheduled | gate (replay), report | 0 crashes; coverage ratchet | yes |
| 5.1 | Pending and orphan snapshots | oracle hygiene | cargo-insta | 1.49.0 | fast, full | gate | 0 | yes |
| 5.2 | Snapshot churn | oracle hygiene | own xtask | n/a | full | gate on label | human label when above 0 | partly (no evidence) |
| 6.1 | Miri clean | memory safety | Miri | nightly | full (unsafe crates), scheduled | gate | 0 UB | yes |
| 6.2 | Sanitizers clean | memory safety | rustc `-Zsanitizer` | nightly | scheduled | report | 0 | yes (nightly-only) |
| 6.3 | cargo-careful clean | memory safety | cargo-careful | 0.4.10 | scheduled | report | 0 | partly |
| 6.4 | loom clean | concurrency | loom | 0.7.3 | full | gate | 0; every sync primitive tested | partly |
| 6.5 | shuttle clean | concurrency | shuttle | 0.9.10 | full, scheduled | gate | 0 over 100 / 100,000 runs | yes |
| 7.1 | Kani proofs | correctness proof | kani-verifier | 0.68.0 | scheduled | report, later gate | all pass | yes |
| 8.1 | Protocol conformance | spec compliance | MCP conformance (npm, CI-only) | 0.1.16 | full | gate | 0 unexpected | yes |
| 8.2 | Schema round-trip | spec compliance | jsonschema crate | UNVERIFIED | full | gate | 0 violations | no |
| 9.1 | Pyramid shape | suite design | nextest list + own xtask | 0.9.152 | full | report | none; watch for inversion | partly |
| 9.2 | Speed budgets | feedback speed | nextest slow-timeout | 0.9.152 | fast, full | gate (kill limits) | fast tier 30 s; unit p95 100 ms | yes (tool); numbers proposal |
| 10.1 | Flaky tests | reliability | nextest retries + JUnit | 0.9.152 | full, scheduled | gate (new), report (rate) | 0 new | yes |
| 10.2 | Quarantine age and size | reliability | nextest overrides + own xtask | 0.9.152 | full | gate | expiry 14 days; cap 1 percent | yes (tool) |
| 10.3 | Stress pass rate | reliability | nextest `--stress-count` | 0.9.152 | full | gate | 20 of 20 | yes |
| 11.1 | Zero-assert tests, density | oracle presence | own xtask + clippy | n/a | fast | gate (zero-assert) | 0 tests without asserts | partly |
| 11.2 | Test smells | test design | own xtask + clippy | n/a | fast | gate (zero rules) | 0 for listed rules | partly |
| 11.3 | Test naming | readability | clippy + own xtask | n/a | fast | gate (new tests) | 100 percent new tests | yes (lint) |
| 11.4 | Mock count, fake coverage | test design | cargo-deny + own xtask | n/a | fast | gate (deny), report | 0 mockall in core | partly |
| 11.5 | Direct clock reads | determinism | clippy `disallowed-methods`, tokio test-util | n/a | fast | gate | 0 outside adapter | yes |
| 11.6 | Unseeded RNG | determinism | clippy `disallowed-methods` | n/a | fast | gate | 0 outside adapter | yes |
| 12.1 | Test weakening signals | anti-gaming | own xtask | n/a | fast | gate | 0 without human label | partly (design) |
| 12.2 | Mutants for test-only diffs | anti-gaming | cargo-mutants `--file` | 27.1.0 | full | gate | 0 new missed | partly |
| 12.6 | Suppression counters | anti-gaming | own xtask | n/a | fast | gate (ratchet) | no rise without label | partly |

## 16. Open spikes

- **S1 Mutation cost.** Measure `--in-diff` run time on a real crate with async code; pick `--jobs`, `--timeout`, and whether `--in-place` is worth losing the timeout multiplier.
- **S2 Diff coverage xtask.** Build the 200-line join on llvm-cov JSON and `git diff -U0`; check it against Python diff-cover and covgate on the same PR.
- **S3 cargo-mutants with nextest.** The docs contradict each other on nextest support. Confirm, and confirm doctest blind spots.
- **S4 Per-test coverage map.** Find the cheapest way to map tests to source files for 12.2 (one llvm-cov run per test binary, or per crate).
- **S5 Assertion counter.** Write the `syn` walker; test it on seeded cases (helper asserts, macros, `?`-returning tests).
- **S6 Test-only clippy rules.** Check whether `disallowed-methods` can differ between test and non-test code without a second `clippy.toml`.
- **S7 cargo-crap input flags.** Confirm the LCOV flag, JSON schema and `--fail-regression` baseline storage.
- **S8 test-fuzz.** Check if recording unit-test inputs into fuzz corpora works for our parsers.
- **S9 turmoil versus madsim.** Pick one for gateway timeout and partition tests.
- **S10 Kani fit.** Run Kani on the schema subset and argument escaping; record unwind bounds and run time.
- **S11 MC/DC and sanitizer watch.** Re-check the 2026 MC/DC goal and sanitizer stabilization each Rust release.
- **S12 Thresholds.** Every "proposal" number in this note is a start value. Review after the first milestone with real data.

## 17. Sources

Tools (read 2026-11-28):

- crates.io API `https://crates.io/api/v1/crates/<name>` for every version and date above; GitHub API via `gh api repos/<owner>/<repo>` for push dates, archive state and the kani and cargo-mutants latest releases.
- cargo-llvm-cov README, `https://github.com/taiki-e/cargo-llvm-cov`.
- Unstable Book, coverage options, `https://doc.rust-lang.org/nightly/unstable-book/compiler-flags/coverage-options.html`.
- Rust project goal, MC/DC support, `https://goals.rust-lang.org/2026/mcdc-coverage-support.html`; sanitizer goal `https://goals.rust-lang.org/2026/stabilization-of-sanitizer-support.html` (search summary only).
- Rust `RELEASES.md`, `https://raw.githubusercontent.com/rust-lang/rust/master/RELEASES.md`.
- cargo-mutants book: `https://mutants.rs/timeouts.html`, `mutants-out.html`, `shards.html`, `skip.html`, `attrs.html`, `limitations.html`, `nextest.html`, `in-diff.html`, `iterate.html`; `book/src/mutants.md` in the repository.
- nextest docs: `https://nexte.st/docs/features/retries/`, `.../slow-tests/`, `.../machine-readable/junit/`, `.../machine-readable/libtest-json/`; `site/src/docs/features/stress-tests.md` in the repository.
- insta: `https://insta.rs/docs/advanced/`, `https://insta.rs/docs/cli/`, `CHANGELOG.md` in the repository.
- Miri README, `https://github.com/rust-lang/miri`.
- Kani feature support, `https://model-checking.github.io/kani/rust-feature-support.html`.
- bolero book sources, `https://github.com/camshaft/bolero/tree/master/book/src`.
- shuttle README, `https://github.com/awslabs/shuttle`; loom README, `https://github.com/tokio-rs/loom`.
- cargo-fuzz README and rust-fuzz book coverage chapter.
- proptest `proptest/src/test_runner/config.rs`.
- tokio `time::pause`, `https://docs.rs/tokio/latest/tokio/time/fn.pause.html`.
- cargo-crap README, `https://github.com/minikin/cargo-crap`.
- Bazel common definitions, `https://bazel.build/reference/be/common-definitions`.
- MCP conformance: local clone `repos/conformance` (`README.md`, `SDK_INTEGRATION.md`) and `npm view @modelcontextprotocol/conformance`.
- Clippy lint groups: local clone `repos/rust-clippy`, commit dated 2026-11-27.

Papers and primary write-ups:

- Inozemtseva, Holmes. Coverage is not strongly correlated with test suite effectiveness. ICSE 2014. DOI 10.1145/2568225.2568271.
- Just et al. Are mutants a valid substitute for real faults in software testing? FSE 2014.
- Papadakis, Shin, Yoo, Bae. Are mutation scores correlated with real fault detection? ICSE 2018. DOI 10.1145/3180155.3180183.
- Petrović, Ivanković, Fraser, Just. Practical mutation testing at scale: a view from Google. TSE 2021; arXiv 2102.11378. Petrović, Ivanković. State of mutation testing at Google. ICSE-SEIP 2018.
- Ivanković, Petrović, Just, Fraser. Code coverage at Google. ESEC/FSE 2019.
- Arguelles, Ivanković, Bender. Code coverage best practices. Google Testing Blog, 2020-08.
- Niedermayr, Juergens, Wagner. Will my tests tell me if I break this code? CSED 2016; arXiv 1611.07163. Vera-Pérez et al., pseudo-tested methods study, arXiv 1807.05030.
- Schuler, Zeller. Assessing oracle quality with checked coverage. ICST 2011.
- Zhang, Mesbah. Assertions are strongly correlated with test suite effectiveness. ESEC/FSE 2015. DOI 10.1145/2786805.2786858.
- Kudrjavets, Nagappan, Ball. Assessing the relationship between software assertions and faults. ISSRE 2006.
- Luo, Hariri, Eloussi, Marinov. An empirical analysis of flaky tests. FSE 2014.
- Micco. Flaky tests at Google and how we mitigate them. Google Testing Blog, 2016-05.
- Gligoric, Eloussi, Marinov. Practical regression test selection with dynamic file dependencies. ISSTA 2015.
- Peruma et al. tsDetect. ESEC/FSE 2020 tool demo. Van Deursen, Moonen, van den Bergh, Kok. Refactoring test code. XP 2001.
- Vocke. The practical test pyramid. martinfowler.com, 2018-02-26.
- Winters, Manshreck, Wright (eds.). Software Engineering at Google. O'Reilly 2020, chapters 11, 13, 14.
- Zhong, Raghunathan, Carlini. ImpossibleBench: measuring LLMs' propensity of exploiting test cases. arXiv 2510.20270.
- Zhao, Zhou, Cohen. Do coverage and mutation scores of LLM-generated test suites correlate with their effectiveness? arXiv 2607.22880.
