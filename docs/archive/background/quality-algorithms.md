# Research notes: algorithms (design.md, prefix DES, plus performance.md)

Background research from the nexo project, dated 2026-11-28; kept unchanged. Links to nexo files may not resolve.

Date: 2026-11-28
Recheck: 2027-05-28
Scope: stated cost, scaling tests, accidental quadratic idioms, calls per item to a slow port, hand-rolled algorithms, boundaries and overflow, worst-case outside input and fuzz limits. It feeds the Algorithms section of [design.md](../../../template/docs/standards/design.md) and [performance.md](../../../template/docs/standards/performance.md).
Status: research notes, **Proposed**. Every recommendation is Proposed. Only the owner accepts a rule.

1. Question: which algorithm rules can a lint, an own syn check or a two-size count test enforce in a Rust workspace?
2. Class: New layer. It feeds a new standards section. Sections 1 and 2 list 32 facts and sources.
3. Criteria: a primary source read this session; a deterministic measure such as an instruction count or a call count; a check that names its start value, false positives and gaming.
4. Decision: the rules and QM rows of the Algorithms section of design.md, and two performance.md rules.
5. Out of scope: whether an algorithm fits its problem, and whether a cost claim is tight (section 4).

Review marks. A second agent reviewed the draft built on this note on 2026-11-28, not this note. Its verification log gives two marks here. **Review: contradicted** means the review found the claim wrong at its source. Read the claim as [U], whatever label it shows. The review's corrected fact follows the mark. **Review: not confirmed** means the review left the claim open.

Rule IDs, QM numbers and spike names inside this note are its own working labels. They are not standards IDs. The standards assign their own IDs.

The review did not open commit a7c663e. It read clippy master and the master lint list, lint by lint.

## How to read this

Labels follow README: [V] confirmed at the primary source, [A] seen in an abstract or search summary only, [U] unverified.
Source reading used shallow clones in a scratch folder that the repository does not keep (data only, nothing built or run): clippy master commit a7c663e56904313689262e451eaf81a0ba369470, gungraun commit 36a1e78b117636607ef0d70a9be4939cc4ff413b (crate version 0.20.1), std library sources from rust-lang/rust master, proptest main.

## 0. What exists already (do not repeat)

- CODE-08 bounds every queue, buffer, input length, retry loop and wait. Review only.
- CODE-46 and QM-12 to QM-16 limit branching, nesting and size.
- QM-109: `indexing_slicing`, `arithmetic_side_effects`, `as_conversions`, `string_slice`, deny in crates marked `checked_arithmetic = true`.
- QM-09: `overflow-checks = true` in release.
- TEST-09, QM-55 to QM-57: listed parsers get fuzz targets and listed modules get property tests.
- PERF-01 to PERF-10: Ir counts per benchmark against `main` (QM-73), required benchmark IDs (QM-74), counting allocator heap bounds (QM-75), no blocking in async (PERF-08).
- Not covered: stated complexity, accidental quadratic idioms, scaling across input sizes, N+1 calls, boundary tests, choosing std or a vetted crate, reference-model tests for algorithms.

## 1. Key verified facts that shape the rules

| # | Fact | Label | Source |
| --- | --- | --- | --- |
| F1 | Clippy has no lint for contains-in-loop, `remove(0)` in a loop, nested scans, N+1 or any complexity class. I searched the declared lint list and doc comments for quadratic, O(n), loop-related names. | [V]; **Review: not confirmed.** that no lint targets a scan or an `.await` inside a loop under a name without `loop` or `await` | clippy `clippy_lints/src/declared_lints.rs`, `rust-lang/rust-clippy` master a7c663e |
| F2 | No `await_in_loop` lint exists in clippy master. | [V] | same file |
| F3 | The `perf` group is default **warn**. `pedantic`, `restriction`, `nursery` are default allow. | [V] | https://github.com/rust-lang/rust-clippy README table |
| F4 | `cognitive-complexity-threshold` default 25. `too-many-lines-threshold` default 100. `excessive-nesting-threshold` default 0. `array-size-threshold` default 16384. `enum-variant-size-threshold` default 200. `disallowed-methods` entries take `path`, `reason`, `replacement`, `allow-invalid`. | [V] | https://doc.rust-lang.org/clippy/lint_configuration.html |
| F5 | Std documents costs: Vec remove/insert O(n-i), VecDeque O(min(i, n-i)), HashMap O(1) expected, BTreeMap O(log n). Std says HashMap has only expected cost and that "Vec or HashMap" cover most uses. | [V] | https://doc.rust-lang.org/std/collections/index.html |
| F6 | Std source states `Vec::insert` takes O(len), `swap_remove` is O(1) and does not keep order, `remove` is O(n) worst case, `push` is amortized O(1), `sort` is O(n log n) worst case, `select_nth_unstable` is O(n). Doc headings use `# Time complexity`. This is precedent for a `# Complexity` rustdoc section. | [V] (master source, stable text not diffed). **Review: contradicted.** The review reports std uses `# Time complexity` for some calls, not all, and names `Vec::insert` and `Vec::push`. **Review: not confirmed.** The std text on the pinned toolchain. | `library/alloc/src/vec/mod.rs` lines 957, 2160, 2224, 2306; `library/core/src/slice/mod.rs` lines 3113, 3497 |
| F7 | proptest integer `ANY` is "uniformly distributed over the whole range". It does not favour 0, MIN or MAX. A 32-bit boundary value turns up with chance about 2^-32 per draw. | [V] | proptest `proptest/src/num.rs` (main), `int_any` doc comment |
| F8 | cargo-mutants swaps `<` to `==` or `>`, `<=` to `>`, `>=` to `<`. It does not swap `<` with `<=`, because that gives too many false positives. So off-by-one boundary mutants are not generated. | [V] | https://mutants.rs/mutants.html |
| F9 | Rust reference: debug builds panic on overflow. `/` and `%` of MIN by -1 check even without overflow-checks. Float to int `as` saturates and maps NaN to 0 with no panic. | [V] | https://doc.rust-lang.org/reference/expressions/operator-expr.html |
| F10 | Gungraun library benchmarks take parameter lists (`#[benches::name(args = [..], setup = fn)]`), and the setup cost is not counted. The review reports that `#[benches::name(args = ..)]` gives ids `name_0` and `name_1`, so named size ids need `#[bench::id(..)]`. Limits come in two kinds: soft (percent change against the previous run) and hard (absolute cap on the new run). Env vars such as `GUNGRAUN_CALLGRIND_LIMITS` exist. `--save-summary` writes `summary.json`. A runner and library version mismatch gives an explicit error. | [V] | gungraun source: `crates/gungraun/src/lib.rs` lines 100 to 135, `CHANGELOG.md` line 709, `crates/gungraun-runner/src/error.rs` line 126, `args.rs` line 1325 |
| F11 | Gungraun is the renamed Iai-Callgrind lineage. It needs Valgrind tools or Linux perf. | [V] for name and tools | https://github.com/gungraun/gungraun |
| F12 | `bigoish` 0.1.4 (2026-06-06) asserts that a function's measured cost fits a model (`assert_best_fit(model, function, inputs)`). Models: constant, n, n^2, n^3, sqrt n, log n, n log n, log log n. On Linux it counts instructions of the current thread, if available. Elsewhere it uses CPU time. One owner. Functions must be single threaded. No licence shown on the page. | [V] page text, [U] licence and adoption | https://docs.rs/crate/bigoish/latest |
| F13 | Google Benchmark has `->Complexity()` with a fitted BigO coefficient and an RMS error row. Prior art for fit-based checks. | [V] | https://google.github.io/benchmark/user_guide.html |
| F14 | `regex` states worst case O(m * n) for searches and O(m * n^2) for iterating all matches, and calls compiling the same pattern in a loop an anti-pattern. | [V] | https://docs.rs/regex/latest/regex/ |
| F15 | The std `HashMap` default is SipHash 1-3, randomly seeded, chosen against HashDoS. `with_hasher` "can expose a DoS attack vector". | [V] | https://doc.rust-lang.org/std/collections/struct.HashMap.html |
| F16 | libFuzzer: `-timeout` default 1200 s, `-rss_limit_mb` default 2048, `-max_total_time` default 0 (run forever), `-max_len` default guessed from corpus. A timeout counts as a failure (the page: "the process is treated as a failure case"). **Review: not confirmed.** How a step tells a timeout from a crash. Slow inputs can be saved via `-artifact_prefix`. Passing files re-runs them with no fuzzing. | [V] | https://llvm.org/docs/LibFuzzer.html |
| F17 | cargo-nextest `slow-timeout = { period, terminate-after, grace-period }` with per-test overrides by filter. | [V] | https://nexte.st/docs/features/slow-tests/ |
| F18 | Kani checks panics, arithmetic overflow and custom properties for all inputs. Loops need an unwind bound (`#[kani::unwind(N)]`), and a too low bound gives an inconclusive unwinding failure. A wrong `kani::assume` makes a proof vacuous. | [V] first part, [A] unwind details | https://model-checking.github.io/kani/ ; search summary of the Kani tutorial |
| F19 | `proptest-state-machine` compares a system under test with a reference state machine (`ReferenceStateMachine`, `StateMachineTest`). Sequential only. | [V] | https://proptest-rs.github.io/proptest/proptest/state-machine.html |
| F20 | dhat-rs offers heap usage tests that assert allocation counts or sizes. | [V] | https://nnethercote.github.io/perf-book/heap-allocations.html |

## 2. Studies and books (evidence for why)

| Source | What it supports | Label |
| --- | --- | --- |
| Crosby and Wallach, USENIX Security 2003, https://www.usenix.org/conference/12th-usenix-security-symposium/denial-service-algorithmic-complexity-attacks | Worst-case input to hash tables drove a server to drop up to 71 percent of traffic; universal hashing defends. Basis for "untrusted input meets worst-case cost". | [A] abstract |
| Petsios et al., SlowFuzz, CCS 2017, https://arxiv.org/abs/1708.08437 | Evolutionary search finds worst-case inputs, for example 300 times slowdown in bzip decompression. Supports fuzzing for cost, not only crashes. | [A] abstract |
| Lemieux et al., PerfFuzz, ISSTA 2018, https://conf.researchr.org/event/issta-2018/issta-2018-technical-papers-perffuzz-automatically-generating-pathological-inputs | Per-location execution count feedback finds inputs with 1.9x to 24.7x longer paths. Built on AFL, tested on C programs. No Rust tool verified. | [A] |
| Goldsmith, Aiken, Wilkerson, ESEC/FSE 2007, https://www.doi.org/10.1145/1287624.1287681 | Fit a power law to counts at several workload sizes to measure empirical complexity. Basis of the scaling test. | [A] |
| Jin et al., PLDI 2012, https://www.doi.org/10.1145/2254064.2254075 | 109 real performance bugs; many follow a small set of patterns that rules can detect. | [A] |
| Olivo, Dillig, Lin, PLDI 2015, https://www.cs.utexas.edu/~lin/papers/pldi15.pdf | Redundant traversals of an unchanged collection found by static analysis in Java, 92 instances, 5 false positives. Prior art for "scan in a loop". | [A] |
| ENAMEL, ICLR 2025, https://arxiv.org/abs/2406.06647 | 30 LLMs fall short of expert code on efficiency; weak at advanced algorithm design. | [A] |
| EffiBench-X, https://arxiv.org/abs/2505.13004 | Best LLM code reached about 62 percent of expert runtime. Both papers test Python, C++, Java and others, not Rust. | [A] |
| Bloch, 2006, https://research.google/blog/extra-extra-read-all-about-it-nearly-all-binary-searches-and-mergesorts-are-broken/ | `(low + high) / 2` overflow lived in a textbook binary search for years. Fix: `low + (high - low) / 2`. | [V]; **Review: not confirmed.** as worded here; the review reworded this claim to what the post says |
| Rust Performance Book heap chapter, https://nnethercote.github.io/perf-book/heap-allocations.html | `with_capacity`, reuse a Vec with `clear`, `clone_from`, dhat-rs tests. | [V] |
| Accidentally Quadratic blog (Tumblr, `accidentallyquadratic`) | Catalogue of real quadratic bugs. I only saw links to it in search results. | [U] |
| Skiena, Cormen, Bentley, Spolsky "Shlemiel" essay | Standard sources for design method and string-concat cost. I did not fetch them. | [U] |

**Review: not confirmed.** The studies in this table, and the N+1 name origin. Gap in the evidence: no study of agent-written Rust performance. The LLM papers use other languages. Treat the agent risk as plausible, not measured. Spike idea: run the quadratic-idiom check over the first 20 agent merges and count hits.

## 3. Candidate rules with machine checks

For each rule: ID guess, rule text, source, check, start threshold, false positives, gaming and counter, unverified parts. File choice in brackets.

### DES-01 Stated cost on non-trivial functions [design.md]

- Rule: A `pub` function, or any function with a loop, recursion or a call to a listed O(n) operation, has a rustdoc `# Complexity` section. It states time and extra space in named variables (n, m, k), not "fast".
- Source: std does this (F6); Google Benchmark declares a class per benchmark (F13).
- Check: own `syn` check `check:complexity-docs`. It parses each crate, finds functions with `for`, `while`, `loop`, a self call, or an iterator chain with two or more adapters taking closures, and fails when the doc has no `# Complexity` heading with an `O(` token. Measure: count of qualifying functions without the section. Start threshold: 0 in new code, ratchet on old code (none yet, M0).
- False positives: tiny private loops of fixed length (for example over a 3 element array). Allow `#[expect(...)]` style marker is not available for docs, so allow an explicit `# Complexity` line `O(1) (fixed bound NAME)`.
- Gaming: copy a boilerplate `O(n)`. Counter: DES-02 ties the claim to a measurement for listed functions, and review reads the claim against the code.
- Unverified: whether the doc check should cover private functions. Spike: count qualifying functions on the M1 code.

### DES-02 A stated class has a scaling test [design.md and performance.md]

- Rule: Each function in `harness/perf.toml` under `scaling` has one Gungraun benchmark at two input sizes. The Ir ratio must fit the stated class.
- Source: Goldsmith et al. (F: section 2), bigoish (F12), Gungraun parameter lists and setup exclusion (F10).
- Check: `check:perf-scaling` (own xtask step). **Review: contradicted.** `args = [..]` gives index ids, not size ids (see F10). **Review: not confirmed.** Whether a case id with literal sizes binds the real input size. Run the benchmark with `args = [N, 8N]` (start N = 1024 items, an 8 times step). Read both Ir counts from `summary.json`. Compute r = Ir(8N) / Ir(N). Start limits for an 8 times step: constant class r <= 2; linear or n log n class r <= 16; quadratic class r <= 80. Worked numbers: a linear function gives about 8, n log n at N = 1024 gives about 10.4, quadratic gives about 64, so a limit of 16 leaves a margin of 4 over quadratic. Also run the counting allocator at the same two sizes and bound the peak bytes ratio the same way for the space claim (QM-75 allocator exists).
- Where it runs: full tier, Linux CI only, as `perf-counts` does (Valgrind limit in performance.md section 3).
- False positives: large fixed setup inside the measured function raises the small run and lowers r (a false pass, not a false fail). Cache effects barely change Ir. Functions with a real phase change at a size threshold (for example a switch from insertion sort to merge sort) show a ratio above the pure class; state the class with the larger bound.
- Gaming: choose tiny sizes where fixed cost dominates so r stays low. Counter: the check requires N >= 1024 items and the sizes sit in `perf.toml`, a protected file. Another game: make the benchmark input already sorted or empty. Counter: the input generator is in the benchmark file and review plus PERF-04 `black_box` rule apply; add one fixed worst-case input per function listed in `perf.toml` (for example sorted, reversed, all equal, all distinct).
- Alternative tool: `bigoish` fits models and needs no own ratio code. Costs: one maintainer, a single-thread rule, fallback to CPU time where counters are missing (F12), an unverified licence. Do not adopt before a licence and maintenance check. A two-point ratio is easy to explain and to gate. A fit with many points is more robust to noise, and Ir is nearly noise free, so two points are enough.
- Unverified: that Ir noise is low enough on the CI image (SQ-09 already open); the exact limit numbers; that a summary JSON field gives Ir per `args` case (read `crates/gungraun-summary` before coding).

### DES-03 No accidental quadratic idiom [design.md]

- Rule: Do not write the idioms below. When the bound is small and named, mark the line with `#[expect(clippy::disallowed_methods, reason = "n <= MAX_X")]` or the own check's marker.
- Idiom list (each is quadratic or worse when done once per item of the same collection): `Vec::contains` or `iter().any(..)` as a membership test inside a loop; `Vec::remove(0)` or `Vec::insert(0, ..)` in a loop (use `VecDeque`, `swap_remove` or `retain`); `s = s + &x` or `s = format!("{s}{x}")` in a loop; `String::insert(0, ..)`, `insert_str(0, ..)` in a loop; `chars().nth(i)` or `.iter().nth(i)` with a loop index; `.len()` computed by `chars().count()` in a loop condition; sorting inside a loop; `.clone()` of a whole collection per item; nested `for` over the same or two inputs both sized by user data; `Vec<(K, V)>` linear lookup in a loop (use `HashMap` or `BTreeMap`).
  - Note on strings: `s += &x` or `push_str` is amortized O(1) per call in Rust, so plain `+=` in a loop is fine. **Review: not confirmed.** The review reports the std String calls state no O class, only a quadratic-in-a-loop note. The Rust form of the Shlemiel bug is rebuilding the string each pass, or prepending.
- Source: std costs (F5, F6), clippy findings (F1), Olivo et al. (section 2), Jin et al. (section 2).
- Checks, in two layers:
  1. Type-aware, no loop context: `clippy.toml` `disallowed-methods` for `Vec::remove`, `Vec::insert`, `String::insert`, `String::insert_str`, `<[T]>::contains`, `Iterator::nth` and `Vec::contains`-like paths. Each use then needs an `#[expect]` with a reason, which `allow_attributes_without_reason` (already in code.md) forces. Measure: number of `expect` markers for these lints, report per crate. Start: deny. Exact paths: [U] until the scaffold confirms they resolve (SP-14 already covers this class; `<[T]>::contains` is the least certain path form). **Review: not confirmed.** Whether `clippy.toml` can exempt test code from `disallowed_methods`.
  2. Loop-aware, no types: own `syn` check `check:quadratic-idioms`. It flags, inside the body of `for`, `while`, `loop`, or inside a closure passed to `map`, `for_each`, `filter`, `flat_map`, `any`, `all`, `fold`: calls named `contains`, `remove` or `insert` with literal first argument 0, `position`, `iter().find`, `nth`, `sort*`, `dedup`, `clone` on a path that is the loop's iterated collection, plus assignment `x = x + ..`, `x = format!(..x..)`. Nested loop depth 2 over distinct data is a report row, not a fail. Start: report, then gate when the false-positive count over the baseline is 0.
  3. Clippy lints that already catch parts, all verified on master: `manual_memcpy` (perf), `iter_overeager_cloned` (perf), `unnecessary_to_owned` (perf), `vec_init_then_push` (perf), `extend_with_drain` (perf), `manual_retain` (perf), `map_entry` (perf, double lookup then insert), `box_collection` (perf), `useless_vec` (perf), `cmp_owned` (perf), `expect_fun_call` (perf), `regex_creation_in_loops` (perf; the review reports it sees only literal patterns), `slow_vector_initialization` (perf), `large_enum_variant` (perf), `manual_contains` (perf, only `iter().any` to `contains`; the review reports it cuts no cost class), `redundant_allocation` (perf), `iter_nth` and `iter_nth_zero` (style), `unnecessary_sort_by` (complexity), `iter_count` (complexity), `manual_find` (complexity), `manual_flatten` (complexity), `stable_sort_primitive` (pedantic), `linkedlist` (pedantic), `inefficient_to_string` (pedantic), `format_push_string` (pedantic), `string_add_assign` (pedantic), `implicit_clone` (pedantic), `large_stack_arrays` (pedantic), `naive_bytecount` (pedantic), `string_add` (restriction), `needless_collect` (nursery), `iter_with_drain` (nursery), `or_fun_call` (nursery), `redundant_clone` (nursery, already noted in code.md), `collection_is_never_read` (nursery). `perf` is default warn (F3), so `-D warnings` already denies it. Pedantic lints are already on in code.md. Nursery lints would be deny by name, only after SP-14 or SQ-30 confirms them on the pinned toolchain. Names and groups come from master a7c663e; confirm on the pinned toolchain. **Review: not confirmed.** Every group on the pin.
- False positives (**Review: not confirmed.** whether the `HashSet` and `BTreeSet` false-hit rate keeps this check useful): `contains` on a `HashSet` or `BTreeSet` (syn cannot see types); `insert(0, x)` on `VecDeque`-like APIs; loops over a fixed small array. The type-aware layer has none of these because it resolves the receiver type.
- Gaming: hide the call in a helper function so the loop body has no call; use a macro. Counter: layer 1 bans the call itself everywhere, and DES-02 scaling tests catch the cost wherever the call sits. Another game: add `#[expect]` with a false reason. Counter: DES-03a below.
- Unverified: the own check's false-positive rate; clippy path forms for the disallowed list.

### DES-03a A reason that names a bound [design.md]

- Rule: An `#[expect]` for a DES-03 lint has a `reason` that names a `const` limit, such as `n <= MAX_TOOLS`. The `const` exists and has a `CODE-08` limit test.
- Check: own `syn` step reads `expect` attributes whose lint is in the list, extracts upper-case identifiers from the reason, and resolves them to `const` items in the workspace. Fails when none resolves. Measure: unresolved reasons, start 0.
- Gaming: name a real const that is large (for example `MAX_INPUT_BYTES`). Counter: review reads the number; the check also prints the const value in the report so a reviewer sees "n <= 1_000_000". A numeric ceiling (for example reject const values above 4096 for a quadratic marker) is a start idea: [U].

### DES-04 No call per item to a slow port, the N+1 rule [design.md]

- Rule: Code that handles a collection calls an I/O port, a process, a lock or a network once per batch, not once per item, unless the port offers no batch and the number of items has a named bound.
- Source: Jin et al. patterns (section 2). I found no primary source on N+1 in Rust; the name comes from ORM literature [U].
- Checks:
  1. Own `syn` check `check:call-in-loop`: flags `.await` inside `for`, `while`, `loop` bodies and inside closures passed to `map`, `for_each`. Clippy has no such lint (F2). Start: report. Allow an in-code marker comment with a const name, like DES-03a.
  2. Behaviour test, the stronger one: the fake port from TEST-07 counts calls. A test feeds n items at two sizes (n = 10 and n = 100) and asserts `calls(100) <= calls(10) + K`, where K is fixed in `perf.toml`. Measure: calls per run. Deterministic, no timer.
- False positives: a sequential protocol that must go one item at a time (a handshake). Allow with the marker.
- Gaming: put the await in a called helper. Counter: the call-count test sees the effect, not the syntax.
- Unverified: whether tokio-style `join_all` or `buffer_unordered` counts as batching; policy choice for the owner.

### DES-05 Use std or a vetted crate before hand-rolling [design.md]

- Rule: Do not hand-roll sort, search, hash, heap, regex, parsing of a standard format, big-number arithmetic or a graph search when std or an allowlisted crate has it. A hand-rolled algorithm has an ADR line saying why, and a DES-06 reference-model test.
- Source: std offers sorts with stated worst case (F6), `regex` with a stated linear bound (F14), ENAMEL result on weak algorithm choice (section 2).
- Checks:
  1. Own `syn` heuristics, report only: nested loops with `swap` (hand sort); `(lo + hi) / 2` and `(a + b) / 2` (use `manual_midpoint`, pedantic [V], added in 1.87.0 per the review, and `arithmetic_side_effects`); a function named `sort`, `search`, `hash`, `find_*` that contains a `while lo < hi` shape.
  2. Dependency proxy: existing allowlist (QM-62) already makes a new crate need an entry. Extend the entry with a `purpose` field and fail if two crates share one purpose.
  3. `algorithms` list in `harness/architecture.toml`, like `parsers`: modules that hold a hand-rolled algorithm. `check:input-tests` fails when a listed module has no reference-model test (DES-06).
- Why no stronger check exists: "this should have used the library" needs semantic understanding. See section 4.
- False positives: legitimate small helpers (a clamp, a midpoint). Gaming: rename the function, split it. Counter: heuristics are report only; review carries the decision; the reference-model test is required either way.

### DES-06 A hand-rolled algorithm is tested against a simple model [design.md, testing.md link]

- Rule: Each module in the `algorithms` list has a property test that compares it with an obviously correct slow version, or with std, on random inputs. Stateful structures use a reference state machine.
- Source: proptest-state-machine (F19); QM-55 already lists modules for property tests.
- Check: extend QM-55 `property_required` with the `algorithms` list. Measure: listed modules lacking a `proptest!` block that calls both the function and a function in a `reference` module, or an `assert_eq!` against a std call. Mutation score in listed modules must meet the existing QM-50 per-crate ratchet. Start: planned; report at M1.
- Gaming: the "reference" copies the real code. Counter: review, and the reference must live in the test crate and may not import the module under test (own `syn` check on `use` paths). A one-constant strategy: already countered by mutation testing in QM-55.
- Unverified: proptest default case count and reject limit (already open in testing.md).

### DES-07 Boundaries and overflow are handled and tested [design.md]

- Rule: Arithmetic on sizes, counts, indexes and time uses checked, saturating or wide types. A numeric limit has a test at limit minus 1, the limit and limit plus 1. Property tests of numeric code use an edge-biased strategy, not plain `any::<uN>()`.
- Sources: Bloch (section 2, [V]), reference overflow rules (F9), proptest uniform generation (F7), cargo-mutants gap (F8).
- Checks:
  1. Lints: QM-109 set stays. Add the cast family. `cast_possible_truncation`, `cast_possible_wrap`, `cast_sign_loss`, `cast_lossless`, `checked_conversions`, `manual_midpoint` are all pedantic [V], so code.md already turns them on; list them by name in QM-109 so the intent is visible. `integer_division` is restriction [V]; report only (it fires on routine code). `cast_precision_loss`: pedantic, [U] from memory, not confirmed in this pass.
  2. Own `syn` check `check:limit-tests`: for every `const MAX_*`, `LIMIT_*` or `*_LIMIT` in listed crates, find test code that mentions the const inside an expression with `+ 1` or `- 1`, or in a boundary table. Measure: share of limit consts with such a test. Start: report, then gate at 100 percent for consts listed in `perf.toml`. This fills the off-by-one gap in the mutation gate (F8).
  3. Own `syn` check on property tests in `checked_arithmetic` crates: flag `any::<u8|u16|u32|u64|usize|i*>()` or a bare integer range used as a size, length or count argument. Require a helper from the test-support crate such as `edge_u64()`, which draws 0, 1, MAX, MAX - 1 and a random value with fixed weights. Start: report.
  4. Kani proofs for pure arithmetic kernels (index math, size computation, midpoint). Kani checks overflow and panics for all inputs (F18). Run on a scheduled tier only. Loop bounds make results inconclusive when too low, and wrong `assume` makes proofs vacuous, so count `kani::assume` calls and require review of each. Start: spike (new SQ), no gate. Version, install size and Rust version support: [U].
  5. Fuzz targets (TEST-09) with debug assertions on, so overflow panics show up (F9). Release builds with `overflow-checks = true` already per QM-09.
- False positives: `+ 1` appears for other reasons; the limit-test check only needs one mention, so it cannot fail a correct test, but it can pass an empty one (TEST-02 covers assertions).
- Gaming: write `MAX_X + 1` in a comment or an unused binding. Counter: the check requires the expression inside an `assert*!`, a call argument or a `#[case]`, via `syn`.
- Unverified: whether `any::<u64>()` edge bias differs in other proptest versions. I read `main`; the pinned version may differ.

### DES-08 Untrusted keys and patterns use safe structures [design.md]

- Rule: A map or set keyed by outside data uses the std default hasher. A regex is built once, outside loops, and a pattern from outside input has a length cap and `size_limit`.
- Sources: Crosby and Wallach (section 2), HashMap docs (F15), regex docs (F14).
- Checks: `clippy.toml` `disallowed-methods` for `HashMap::with_hasher`, `HashMap::with_capacity_and_hasher`, `HashSet::with_hasher`; `disallowed-types` for fast hashers by path, with an allowlist of modules that hold no outside keys. `regex_creation_in_loops` (perf, [V]; the review reports it misses a non-literal pattern). `check:deps-allowlist` bans other hasher and backtracking regex crates by name [U for which names qualify]. **Review: not confirmed.** That the hasher constructor ban, the `BuildHasherDefault` ban and the allowlist close every custom-hasher path. Measure: count of `expect` markers.
- False positives: internal ID keyed maps are fine and are the reason fast hashers exist. Allow by module list.
- Gaming: a type alias to a fast hasher map hides the type. Counter: `disallowed_types` resolves aliases to the underlying type [U, confirm in SP-14].

### DES-09 Recursion on outside data has a depth limit [design.md]

- Rule: A recursive function that handles outside input carries a depth parameter and a named limit, or uses an explicit stack.
- Source: CODE-08 spirit. I found no study; Rust has no guaranteed tail calls [U].
- Check: own `syn` check for direct self calls: report each self-recursive function and require a marker const in the same function. Mutual recursion is not detected. Start: report.
- Gaming: indirect recursion via two functions or a closure. Counter: a fuzz target with deep nesting inputs (TEST-09), and a stack-size test run with a small thread stack.

### DES-10 Input-size limits cut the worst case [performance.md]

- Rule: Test and fuzz time limits catch slow inputs, not only wrong ones.
- Checks:
  1. nextest `slow-timeout = { period, terminate-after }` (F17) with a small period for unit and corpus-replay tests. Measure: tests terminated, start 0.
  2. cargo-fuzz runs set `-timeout=<seconds>` well under the 1200 s default (F16) and `-max_len` explicit, so a quadratic input counts as a failure. The flags are passed after `--` to libFuzzer; I did not confirm the exact cargo-fuzz syntax on the primary page (the book page I fetched was only the introduction) [U].
  3. A fuzz target asserts that its run cost stays within a bound for the given input length, by reading `Instant` or a counting allocator. Nothing verified exists for instruction-guided fuzzing in Rust (PerfFuzz and SlowFuzz are C tools, section 2). Mark as spike.
- Gaming: raise the timeout. Counter: the timeout values live in `harness/perf.toml` (protected file).

### PERF-11 Space and allocation scale (extends performance.md section 4) [performance.md]

- Rule: A listed scenario states its allocation count as a function of n (constant or linear) and the two-size allocation test checks it.
- Check: the PERF-06 counting allocator runs at two sizes; ratio of blocks and of peak bytes. Start: report, bounds in `perf.toml`.
- Source: dhat-rs heap tests (F20), perf book (section 2).
- Gaming: a pre-sized buffer hides growth. Counter: peak bytes ratio still shows it.

### PERF-12 Reserve capacity when the size is known [performance.md]

- Rule: Use `with_capacity`, `reserve` or `collect` from a sized iterator when the final size is known.
- Source: perf book (section 2). Clippy has `vec_init_then_push` (perf, [V]) and `repeat_vec_with_capacity` (exists in the lint list [V], group not read).
- Check: lint only; no complexity change (amortized O(1) either way, F6), so this is a constant factor rule and belongs in performance.md as advice backed by the allocation count (PERF-11), not as a design rule.

## 4. Rules only review can check, and why no measure exists

| Rule | Why no measure exists |
| --- | --- |
| Pick the right algorithm for the problem (for example a heap, not a sorted Vec re-sorted each step) | The right choice depends on the access pattern. Scaling tests (DES-02) catch a bad choice only when the benchmark input shows the pattern. No tool decides fitness. |
| The stated complexity is the correct, tight bound | Two-size ratio only rejects claims that are too low. A claim set too high (O(n^2) for an O(n) function) passes. A review reads the code. Fit tools (bigoish, F12) have the same limit. |
| The solution is complete, not a half design (all cases, failure paths, limits, cancellation handled) | Completeness has no oracle. Partial proxies exist: `wildcard_enum_match_arm` (CODE-07), `todo`/`unimplemented` deny, mutation score, input-space tests. The remainder is review. |
| Prefer std or a vetted crate over a hand-rolled version | Needs semantic matching of intent. Only weak syntax hints exist (DES-05). |
| A benchmark input is representative of real use | The input generator is a model of the world. Review plus the fixed worst-case input list. |
| Simplest correct algorithm first, optimize only with a measurement | A process rule. The `black_box` and benchmark presence rules (PERF-04) cover the measurement part; the sequence is review. |
| Space complexity of data layout choices (for example `Vec<Box<T>>` vs `Vec<T>`) | Partly covered by `vec_box` (complexity), `large_enum_variant` (perf), `box_collection` (perf). Fit for the access pattern is review. |

## 5. Ideas beyond the obvious, ranked by value per cost

1. Call-count tests with counting fakes (DES-04, check 2): deterministic, cheap, catch N+1 without a timer.
2. `disallowed-methods` as a typed "needs a reason" gate for O(n) calls (DES-03): uses clippy as is, and the reason string can be resolved against real consts (DES-03a).
3. Two-size Ir ratio (DES-02): uses the Gungraun setup the harness already plans. The own code is small: read two numbers, divide, compare.
4. Limit-plus-one test presence (DES-07, check 2): fills a documented hole in the mutation gate (F8).
5. Edge-biased strategy helper (DES-07, check 3): proptest's uniform integer draw makes boundary hits rare (F7).
6. Claim-to-measurement link (DES-01 with DES-02): doc says O(n), test proves the ratio. Neither check alone stops an agent that copies boilerplate.
7. Reference module may not import the module under test (DES-06): stops a copy used as its own oracle.
8. Slow-test termination as a cheap floor (DES-10, check 1).

## 6. Gaming summary for the measures above

| Measure | Cheapest way to fake it | Counter |
| --- | --- | --- |
| `# Complexity` present | copy a line | DES-02 for listed functions, review |
| Ir ratio | small N, big fixed setup in the function, easy input | N floor, sizes in a protected file, fixed worst-case inputs |
| Disallowed method count | `#[expect]` with a false reason | DES-03a resolves a const; report shows its value |
| Loop idiom check | helper function, macro | type-aware ban and scaling test |
| Call-count test | fake that batches silently | contract suite for the fake (TEST-07) |
| Limit test presence | mention in a comment | require the expression inside an assert or call |
| Reference test | copy of the real code | reference module may not import the unit under test |
| Kani proof | `assume(false)` | count and review every `kani::assume` |

## 7. Unverified list (spikes or checks needed)

1. Exact `clippy.toml` paths for `Vec::remove`, `Vec::insert`, `<[T]>::contains`, `Iterator::nth`, `HashMap::with_hasher` on the pinned toolchain. [U] Fold into SP-14.
2. Lint groups above come from master a7c663e. Re-check on the pinned toolchain.
3. `cast_precision_loss` group and the group of `repeat_vec_with_capacity`. [U]
4. Ir ratio limits (16 and 80 for an 8 times step) and N = 1024. Start values, no data. Needs a spike on real code. **Review: not confirmed.** Every start value, the QM-57 timeout and max length, and the edge weights.
5. Field name for Ir per case in Gungraun `summary.json`. Read `crates/gungraun-summary` before coding. [U]
6. Gungraun noise on the CI image (SQ-09 open). Macos arm64 has no Valgrind support, already marked open in performance.md.
7. bigoish licence, maintenance and results with Ir on CI. [U]
8. cargo-fuzz command syntax for libFuzzer flags and `-timeout` value. [U]
9. Kani install size, pinned-toolchain support and scheduled run time. [U]
10. proptest edge-value behaviour on the pinned version (read `main` only).
11. Effect on agent code of these rules, no Rust study found. Use a spike on the first merges.
12. The Accidentally Quadratic catalogue and the textbook sources were not read. [U]

## 8. Machine checks found (summary list)

1. clippy `perf` group (default warn, so denied by `-D warnings`), with named lints listed in DES-03.
2. clippy pedantic lints already on: `cast_possible_truncation`, `cast_possible_wrap`, `cast_sign_loss`, `cast_lossless`, `checked_conversions`, `manual_midpoint`, `stable_sort_primitive`, `linkedlist`, `inefficient_to_string`, `format_push_string`, `string_add_assign`, `implicit_clone`, `naive_bytecount`, `large_stack_arrays`.
3. clippy restriction lints: `string_add`, `integer_division` (report), plus existing QM-109.
4. clippy nursery lints, only after SP-14: `needless_collect`, `iter_with_drain`, `or_fun_call`, `collection_is_never_read`.
5. clippy `disallowed-methods` and `disallowed-types` as a typed reason gate (O(n) calls, hasher constructors).
6. clippy config limits: `cognitive-complexity-threshold`, `array-size-threshold`, `enum-variant-size-threshold` (defaults verified).
7. own `syn` check `complexity-docs` (DES-01).
8. own xtask step `perf-scaling`: Gungraun parameterised benchmark at two sizes, Ir ratio by class, plus allocator ratio (DES-02, PERF-11).
9. own `syn` check `quadratic-idioms` (DES-03) and `expect`-reason resolver (DES-03a).
10. own `syn` check `call-in-loop` plus counting-fake call-count tests (DES-04).
11. `algorithms` list in `architecture.toml` with reference-model property tests, import ban for the reference module, proptest-state-machine for stateful code (DES-05, DES-06).
12. own `syn` check `limit-tests` (limit minus 1, limit, limit plus 1) and edge-strategy helper check (DES-07).
13. cargo-mutants (existing QM-50) with the known gap for `<` vs `<=` (F8).
14. Kani proofs for arithmetic kernels, scheduled, spike only (DES-07).
15. cargo-fuzz with a short `-timeout` and explicit `-max_len`, plus corpus replay (DES-10).
16. cargo-nextest `slow-timeout` with `terminate-after` (DES-10).
17. self-recursion report check (DES-09).
18. `deps-allowlist` extension with a `purpose` field (DES-05) and ban list for hashers or regex engines (DES-08).
19. `bigoish` as an optional alternative to the ratio check (not recommended before licence check).

## Sources

The tables in [section 1](#1-key-verified-facts-that-shape-the-rules) and [section 2](#2-studies-and-books-evidence-for-why) give each source with its URL and label. The research read them on 2026-11-28. A source marked as a search summary, not fetched or not read was not read in full.
