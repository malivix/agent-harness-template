# Research notes: data structures (new file design.md, prefix DES, plus performance.md)

Background research from the nexo project, dated 2026-11-28; kept unchanged. Links to nexo files may not resolve.

Date: 2026-11-28
Recheck: 2027-05-28
Scope: collection choice, double indirection, type size, hasher choice and HashDoS, hash order in output, key consistency and capacity, with the clippy and cargo-deny checks for each. It feeds the Data structures section of [design.md](../../../template/docs/standards/design.md) and [performance.md](../../../template/docs/standards/performance.md).
Status: research notes, **Proposed**. Every recommendation is Proposed. Only the owner accepts a rule.

1. Question: which data structure rules can a lint, a cargo-deny ban or an own check enforce in a Rust workspace that reads outside input?
2. Class: New layer. It feeds a new standards section. The table in section 2 lists 28 sources.
3. Criteria: a primary source read this session; a lint whose group and config key the clippy source shows; a check that names its start value, false positives and gaming.
4. Decision: the rules and QM rows of the Data structures section of design.md, and one performance.md rule.
5. Out of scope: picking a collection for one access pattern, which only a benchmark shows (section 4).

Review marks. A second agent reviewed the draft built on this note on 2026-11-28, not this note. Its verification log gives two marks here. **Review: contradicted** means the review found the claim wrong at its source. Read the claim as [U], whatever label it shows. The review's corrected fact follows the mark. **Review: not confirmed** means the review left the claim open.

Rule IDs, QM numbers and spike names inside this note are its own working labels. They are not standards IDs. The standards assign their own IDs.

## How to read this

Evidence labels follow README: [V] primary source read, [A] abstract or secondary page, [U] unverified.

How sources were read. Clippy facts come from the raw clippy source and docs on the `master` branch (`clippy_lints/src/declared_lints.rs`, each lint file, `book/src/lint_configuration.md`, `CHANGELOG.md`, which names Rust 1.100 as current stable on 2026-11-12). The nexo pinned toolchain may differ. Every lint name needs the SP-14 check on the pin. **Review: not confirmed.** Every lint name and group on the pin. A page summarizer read the doc pages (std, docs.rs, perf book). Their numbers are [A] unless the source file was read.

## 0. What exists already, so we do not repeat it

- code.md already sets `clippy::all` to deny and `pedantic` to warn. Warnings fail through `-D warnings` (QM-05). So the pedantic lints below already fail a build. They include (**Review: not confirmed.** that the code.md noise allow list keeps `linkedlist` and `option_option` on) `linkedlist`, `implicit_hasher`, `large_types_passed_by_value`, `large_stack_arrays`, `option_option`, `borrowed_box`, `unnecessary_box_returns`, `format_collect`, `implicit_clone`. code.md also lists `disallowed_types` and `disallowed_methods`. Its `clippy.toml` table has no `disallowed-types` rows. But CODE-16 (`Box<dyn Error>`) and QM-60 (`serde_json::Value` in protocol crates) already rely on that key. New rows must merge with those.
- code.md notes `redundant_clone` is nursery. Confirmed [V]: it is nursery on master.
- performance.md has PERF-04 (hot-path benchmarks), PERF-06 (heap bounds from `harness/perf.toml`, dhat-style counting allocator) and PERF-08 (blocking calls). It has no rule on data structure choice, hashers, sizes or capacity.
- HAR-04 requires `#[expect(lint, reason = "...")]`. `allow_attributes_without_reason` is denied. This is the hook for a "recorded reason" rule.
- Thresholds must live in quality-measures.md (STD-04). Every number below is a proposal for a new QM row.

## 1. Clippy lint facts (all [V] from source on master unless noted)

| Lint | Group | Config key and default | Notes |
| --- | --- | --- | --- |
| `linkedlist` | pedantic (not perf) | none | Doc text cites Gankra: pointer-heavy, poor cache locality. Doc lists false positives as rare but possible. |
| `box_collection` | perf | none | Doc example is `Box<Vec<Foo>>`. Which other collection types it covers was not read [U]. |
| `vec_box` | complexity | `vec-box-size-threshold` = 4096 bytes | `Vec<Box<T>>` where `T` is sized and smaller than the threshold. |
| `rc_buffer` | restriction | none | Doc: a buffer type inside `Rc` cannot be mutated once shared; suggests `Rc<str>`. Known problem: the pattern can be fine when mutation happens only before sharing. Exact buffer type list [U]. |
| `rc_mutex` | restriction | none | Doc example `Rc<Mutex<i32>>`. Rationale text not read [U]. |
| `redundant_allocation` | perf | none | Doc lists `Rc`, `Arc` and `Box` wrapping `&T`, `Rc`, `Arc` or `Box`: an extra level of indirection. |
| `borrowed_box` | complexity | none | `&Box<T>` parameter; use `&T`. |
| `option_option` | pedantic | none | Prefer an enum. |
| `owned_cow` | style | none | Checks `Cow` over `String`, `Vec<_>`, `CString`, `OsString`, `PathBuf` only. |
| `large_enum_variant` | perf | `enum-variant-size-threshold` = 200 bytes | Doc: it cannot see how often each variant occurs, so always measure; it assumes generic parameters are zero-sized. How it measures the gap is [U]. |
| `result_large_err` | perf | `large-error-threshold` = 128 bytes | Large `Err` type in a `Result` return. |
| `large_types_passed_by_value` | pedantic | `pass-by-value-size-limit` = 256 bytes | |
| `trivially_copy_pass_by_ref` | pedantic | `trivial-copy-size-limit` = target pointer width | |
| `large_stack_arrays`, `large_const_arrays` | pedantic, perf | `array-size-threshold` = 16384 | |
| `large_unopt_stack_frames` | suspicious | `stack-size-threshold` = 512000 | On master the config key lists `large_unopt_stack_frames`. The declared lint list has no `large_stack_frames`. The old name appears only in the changelog. Name on the pinned toolchain is [U]. Group is suspicious [V]. |
| `mutable_key_type` | suspicious | `ignore-interior-mutability` = `["bytes::Bytes"]` | Map or set key with interior mutability. Version 1.42.0. |
| `iter_over_hash_type` | restriction | none | See section 1.1. Version 1.76.0. |
| `implicit_hasher` | pedantic | none | Doc: public `impl` or `fn` that implicitly defaults to the default hasher (SipHash) should be generic over the hasher. |
| `map_entry` | perf | none | `contains_key` then `insert` on `HashMap` or `BTreeMap`; use `entry`. |
| `vec_init_then_push` | perf | none | |
| `reserve_after_initialization` | complexity | none | `Vec::new()` then `reserve`; suggests `with_capacity`. |
| `repeat_vec_with_capacity` | suspicious | none | `vec![Vec::with_capacity(n); m]` loses the capacity on clone. |
| `with_capacity_zero` | pedantic | none | |
| `useless_vec`, `extend_with_drain`, `drain_collect`, `unnecessary_to_owned` | perf | none | |
| `manual_retain` | perf | none | |
| `needless_collect`, `collection_is_never_read`, `redundant_clone` | nursery | none | Not stable-safe as deny. |
| `format_collect`, `implicit_clone` | pedantic | none | |
| `clone_on_ref_ptr` | restriction | none | Doc example: `x.clone()` on an `Rc` becomes `Rc::clone(&x)`. Makes shared clones greppable. |
| `impl_hash_borrow_with_str_and_bytes` | correctness | none | Hash and `Borrow` consistency. |
| `derived_hash_with_manual_eq` | correctness | none | Derived `Hash` with a manual `PartialEq`. |
| `disallowed_types` | style | `disallowed-types` list with `path`, `reason`, `replacement`, `allow-invalid` | See section 1.2. |

URL for all: `https://clippy.rust-lang.org/master/index.html#<lint_name>`, source `https://github.com/rust-lang/rust-clippy/tree/master/clippy_lints/src`, config `https://github.com/rust-lang/rust-clippy/blob/master/book/src/lint_configuration.md`.

Absence finding [A]: a web search found no clippy lint that asks for `with_capacity` before a `push` loop. Only the immediate patterns above exist. Treat the absence as [U] until a search of the issue tracker.

### 1.1 `iter_over_hash_type` covers less than its name suggests [V]

The source checks only `for` loops. The iterated expression must be a std `HashMap`, `HashSet`, or their `keys`, `values`, `values_mut`, `iter`, `iter_mut`, `drain` iterator types. The review adds that it skips macro output. It does not fire on `map.iter().map(..).collect()`, `map.into_iter()` in an adapter chain, `extend`, or `retain`. A type alias with a non-default hasher, such as `FxHashMap`, is still std `HashMap`, so it is covered. `IndexMap` is not covered, and should not be, because its order is defined.

Consequence: the lint alone does not give deterministic output. A second check must cover iterator chains.

### 1.2 `disallowed_types` behaviour [V from the bodies of `disallowed_items.rs` on master]

- The lint resolves each type path in the HIR to a definition id, and looks that id up in the config table. Listed kinds are struct, enum, union, trait, `TyAlias`, foreign and assoc types. A type written as the alias `rustc_hash::FxHashMap` resolves to the alias id, not to `std::collections::HashMap`. Banning the std path therefore leaves alias uses alone. List the alias by its own path. **Review: not confirmed.** That a use through a local alias is never flagged. This is a reading of the lint source, not a test run.
- It also flags a single-item `use` import of a listed type (the `check_item` hook). So each `use std::collections::HashMap;` needs its own expect, or one blessed module owns the import. Count this in the DES-07 expect budget. The review found that an expect on every use floods, and that one crate-level expect also silences every other banned type, including the CODE-16 and QM-60 bans.
- Methods are matched by definition id too, for path calls and for method calls (`type_dependent_def_id`). `map.iter()` resolves to the inherent method, so it can be listed. `for x in map` resolves to a trait impl method, which has no nameable path [U].
- Whether `HashMap::new()` as an expression trips the type table was not read [U]. Add it to SQ-DS-1.
- A blessed alias in one module is one way around the lint: define the alias once with one `#[expect]`, then use it everywhere unflagged. This is both a design option (one `collections` module) and a gaming route (hide a banned type behind an alias).
- **Review: not confirmed.** Materialize's `mz_ore` wraps `HashMap` and `HashSet` in newtypes that expose no iteration. The module carries `#![allow(clippy::disallowed_types)]`, so the project config bans the std types elsewhere. The doc offers a local lint disable when a third-party API demands a raw map, and puts the proof burden on the author. Source: `https://dev.materialize.com/api/rust/src/mz_ore/collections/hash.rs.html` [A: Materialize's own `clippy.toml` entries not seen].
- The Rust perf book says clippy `disallowed_types` can keep std types out when you switch hashers. [A] `https://nnethercote.github.io/perf-book/hashing.html`.

## 2. Primary and standard sources

| Source | URL | Use | Label |
| --- | --- | --- | --- |
| std::collections module doc | https://doc.rust-lang.org/std/collections/index.html | "when to use which" list, big-O table, capacity guidance. Vec is generally faster than VecDeque, VecDeque than LinkedList, where costs tie. | [A] |
| LinkedList doc | https://doc.rust-lang.org/std/collections/struct.LinkedList.html | Says `Vec` or `VecDeque` is almost always better: faster, leaner, cache friendly. | [A] |
| HashMap doc | https://doc.rust-lang.org/std/collections/struct.HashMap.html | Default hasher is SipHash 1-3 "currently", may change. Random seed per map (**Review: not confirmed.** on the pinned version; read on master). Iteration order arbitrary. A manual hasher can expose a DoS vector. Equal keys must hash equal; a key that changes while stored is a logic error, not UB. `with_hasher` is const from 1.85. | [A] |
| BTreeMap doc | https://doc.rust-lang.org/std/collections/struct.BTreeMap.html | Sorted iteration, `Ord` required, B-tree node arrays cut allocations and cache misses. | [A] |
| Rust Performance Book: hashing | https://nnethercote.github.io/perf-book/hashing.html | SipHash is slow for short keys. Alternatives `rustc-hash`, `fnv`, `ahash`, `nohash_hasher`. In rustc, fnv to fxhash gave up to 6% speedup and fxhash to ahash gave 1 to 4% slowdowns. Use only if profiling shows hashing is hot, and only if HashDoS is not a concern. Try more than one. | [A] |
| Perf book: heap allocations | https://nnethercote.github.io/perf-book/heap-allocations.html | `with_capacity` (20 elements: one allocation instead of four), SmallVec, ArrayVec, Cow, `clone_from`, reuse of a workhorse collection with `clear()`. Cutting about 10 allocations per million instructions gave about 1% in rustc. Heap tests with dhat-rs. | [A] |
| Perf book: type sizes | https://nnethercote.github.io/perf-book/type-sizes.html | Types over 128 bytes are copied with `memcpy`. `Vec` is 3 words, `Box<[T]>` 2, `ThinVec` 1. Box a rare large enum variant. Add a size assertion with `assert_eq_size!`, gated to x86_64. `-Zprint-type-sizes` needs nightly. | [A] |
| Perf book: standard library types | https://nnethercote.github.io/perf-book/standard-library-types.html | `vec![0; n]` is the simplest zero fill. `remove` is O(n), `swap_remove` O(1). `ok_or` evaluates its argument eagerly. Does not cover Box, Cow, LinkedList, VecDeque, `Arc<str>`. | [A] |
| `std::mem::size_of` | https://doc.rust-lang.org/std/mem/fn.size_of.html | It is a `const fn`. Size of a default-repr type is not stable across compilations. So a size assertion is valid only for a pinned toolchain and target. | [A] |
| Crosby and Wallach, "Denial of Service via Algorithmic Complexity Attacks", USENIX Security 2003 | https://www.usenix.org/conference/12th-usenix-security-symposium/denial-service-algorithmic-complexity-attacks | Hash tables fed colliding keys degrade to O(n^2) insertion. Attack on Bro dropped up to 71% of traffic using low bandwidth (**Review: contradicted.** the review dropped "low bandwidth", which the abstract did not confirm). Fix proposed: universal (keyed) hashing. | [A] (abstract) |
| Shacham, Vechev, Yahav, "Chameleon: adaptive selection of collections", PLDI 2009 | https://csaws.cs.technion.ac.il/~yahave/papers/pldi09.pdf | Tool suggests collection swaps from runtime metrics. Reports memory footprint cuts for some programs. Idea: choose from measured size and operation mix, not taste. Java, not Rust. | [A] |
| Costa and Andrzejak, "CollectionSwitch", CGO 2018 | https://aip.ifi.uni-heidelberg.de/fileadmin/papers/2018/Collectionswitch_-_CGO2018.pdf | Picks implementation by collection size. Slides cite about 10% lower peak memory on Avrora. Java. | [A] |
| Reproducible Builds, stable outputs | https://reproducible-builds.org/docs/stable-outputs | Rust HashMap iteration is undefined and seed dependent, so it breaks stable output. | [A] |
| rustc compiler-team issue 465 | https://github.com/rust-lang/compiler-team/issues/465 | Accepted 2021-10-21: an internal lint on unstable HashMap and HashSet methods in queries. About 70 sites flagged locally, a few real bugs. Prior art for "ban the unordered iteration method, allow with a marker". Internal to rustc, not usable by us. | [A] |
| RUSTSEC-2021-0003 (**Review: not confirmed.** every crate version and RUSTSEC advisory in this table) | https://rustsec.org/advisories/RUSTSEC-2021-0003 | `SmallVec::insert_many` heap buffer overflow, critical (CVSS 9.8), fixed in 1.6.1 and 0.6.14. Shows the unsafe cost of inline vector crates. | [A] |
| RUSTSEC-2025-0057 | https://rustsec.org/advisories/RUSTSEC-2025-0057 | `fxhash` unmaintained, points to `rustc-hash`. | [A] |
| rustc-hash 2.1.3 | https://docs.rs/rustc-hash/latest/rustc_hash/ | "Speedy, non-cryptographic", used by rustc, which says it is not worried about DoS. Types `FxHashMap`, `FxHashSet`, `FxBuildHasher`, `FxSeededState`. | [A] |
| foldhash 0.2.0 | https://docs.rs/foldhash/latest/foldhash/ | "Minimally DoS-resistant", per-hasher random seed in `RandomState`. `FixedState` makes you "trivially vulnerable". `fast` module has known statistical flaws. Whether hashbrown uses it by default was not confirmed on that page. | [A] |
| indexmap 2.14.2 | https://docs.rs/indexmap/latest/indexmap/map/struct.IndexMap.html | Iteration is insertion order, independent of keys and hash. `remove` is deprecated and aliases `swap_remove` (O(1), changes order). `shift_remove` is O(n), keeps order. Default hasher `RandomState`. | [A] |
| serde_json `Map` | https://docs.rs/serde_json/latest/serde_json/map/struct.Map.html | Without `preserve_order`, JSON maps stay sorted like a `BTreeMap`. With it, `indexmap` backs them. A cargo feature flips this crate-wide through feature unification (the unification point is [U]; the review cites the cargo features page for it). **Review: not confirmed.** The serde facts on the pinned version. | [A] |
| smallvec 1.16.6 | https://docs.rs/smallvec/latest/smallvec/ | Inline buffer, heap spill. `union` feature saves a word. A large inline buffer makes it larger than `Vec`. | [A] |
| arrayvec 0.7.9 | https://docs.rs/arrayvec/latest/arrayvec/ | Fixed capacity, no heap. Overflow behaviour not shown on the page. | [A] |
| compact_str 0.10.0 | https://docs.rs/compact_str/latest/compact_str/ | 24 bytes inline on 64-bit, same size as `String`. Uses unsafe with SAFETY comments. | [A] |
| lasso 0.7.3 | https://docs.rs/lasso/latest/lasso/ | `Rodeo`, `ThreadedRodeo`, reader and resolver views, 32-bit `Spur` key. Whether strings are ever freed is not stated. | [A] |
| string-interner 0.20.0 | https://docs.rs/string-interner/latest/string_interner/ | Three backends trade fill speed, resolve speed and footprint. Freeing not stated. | [A] |
| static_assertions 1.1.0 | https://docs.rs/static_assertions/latest/static_assertions/ | `assert_eq_size!`, `const_assert!` and others. Supports MSRV 1.37. | [A] |
| dhat 0.3.3 | https://docs.rs/dhat/latest/dhat/ | Heap testing with `Profiler::builder().testing()`, `HeapStats`, `dhat::assert!`. One profiler per process, one test per file. Crate marked experimental. | [A] |
| cargo-deny bans config | https://embarkstudios.github.io/cargo-deny/checks/bans/cfg.html | `[[bans.deny]]` with `wrappers`, `reason`; `[[bans.features]]` with `deny`, `allow`, `exact`. | [A] |

Not found: an empirical study of HashMap misuse across Rust crates. A search returned none. State this as a gap, not as proof of absence.

## 3. Candidate rules with machine checks

Proposed IDs run DES-01 to DES-12 in `design.md`, except where a rule belongs in `performance.md` (marked PERF). IDs are drafts. "Gaming" means how an agent could pass the check without meeting the intent.

### DES-01 Use the default collection unless a measure says otherwise (design.md)

Rule: Default to `Vec` for sequences, `VecDeque` for queues, `HashMap` and `HashSet` for lookup only, `BTreeMap` and `BTreeSet` when order matters. Source: std collections doc [A].

Machine check: none can prove a choice is right. What a machine can check is the absence of the known-bad choices (DES-02, DES-03) and the recorded reason for any non-default type (DES-07). Say so in the rule, so nobody claims more.

### DES-02 No LinkedList (design.md)

- Check: `clippy::linkedlist` at deny (it is pedantic, so name it explicitly) plus a `disallowed-types` row for `std::collections::LinkedList` with `reason = "DES-02"`.
- Threshold: zero uses. Exception only by `#[expect(clippy::linkedlist, reason = "...")]`.
- False positives: a real need for O(1) `append`/`split` of big lists. Rare.
- Gaming: hand-rolled list in a `Vec<Node>` with index links, or `Option<Box<Node>>` chains. Lint `box_collection` does not catch it. Review only.
- Source: [V] lint source, [A] LinkedList doc.

### DES-03 No double indirection (design.md)

Rule: No `Box<Vec<_>>`, `Box<String>`, `Vec<Box<T>>` for small `T`, `Rc<String>`, `Arc<Vec<T>>`, `Rc<Box<T>>`, `&Box<T>`, `Option<Option<T>>`, `Cow<String>`.
- Check: `box_collection`, `vec_box`, `redundant_allocation`, `borrowed_box`, `option_option`, `owned_cow` at deny. `rc_buffer` and `rc_mutex` are restriction lints: enable by name, expect list stays short.
- Threshold: 0 hits. `vec-box-size-threshold` stays at default 4096 [V].
- False positives: `Vec<Box<dyn Trait>>` is not flagged (not sized). `rc_buffer` fires on a buffer built once then shared; then use `Arc<str>` or `Arc<[T]>` which is the fix anyway.
- Gaming: wrap in a newtype struct (`struct Names(Vec<String>)` inside `Arc`). The lint no longer sees the buffer. Low harm.

### DES-04 Shared immutable data uses the exact type (design.md)

Rule: A value built once and then only read uses `Box<str>`, `Box<[T]>`, `Arc<str>` or `Arc<[T]>`, not `String` or `Vec`. `Box<[T]>` is 2 words against 3 for `Vec`. [A perf book]
- Check: `rc_buffer` covers the `Arc<String>` and `Arc<Vec>` case. No lint covers a `String` field that is never mutated. Own syn check "never-mutated String field" is a guess: needs data flow, high false positive rate. Review only for the field case. Report a size effect through DES-05.
- Gaming: none useful.
- Unverified: whether `Arc<str>` clone cost (atomic increment) beats `String` clone in nexo's paths. A benchmark answers it.

### DES-05 Size budget for hot and enum types (design.md, with a number row in quality-measures.md; mirror in performance.md)

Rule: A type on a hot path or in a large collection has a recorded maximum size. A rare large enum variant is boxed.
- Checks, from cheap to strict:
  1. `large_enum_variant` (perf group, default 200 bytes) and `result_large_err` (default 128). Deny. Lower `enum-variant-size-threshold` only after a baseline run. [V] defaults.
  2. `large_types_passed_by_value` (256), `large_stack_arrays` and `large_const_arrays` (16384). Default values are a fine start.
  3. A size test: `assert!(size_of::<T>() <= N)` in a test, or `const _: () = assert!(size_of::<T>() <= N);`, with N read from `harness/perf.toml` by type name (same pattern as PERF-06). Bounds only fall. Gate with the pinned toolchain and 64-bit pointer width, because size is not stable across compilations [A std doc].
  4. Own xtask check `type-sizes`: every type listed in `perf.toml` has a test, found by a syn walk or by a naming rule. Fails on a listed type with no test.
- Start threshold: the 128 byte memcpy line from the perf book [A] is a candidate default for listed hot types. Treat it as a proposal, not a rule, until measured on nexo types.
- False positives: a large variant that is common, where boxing costs more than it saves. Then `#[expect(clippy::large_enum_variant, reason = "...")]` with a benchmark ID.
- Gaming: raise N (protected file, owner review). Box every field (size down, allocations up; the PERF-06 heap bound catches it only if a test runs the path). Move the type out of the listed set (protected).
- Unverified: exact lint name for stack frames on the pinned toolchain. `-Zprint-type-sizes` is nightly only, so it can feed a report but not a stable gate.

### DES-06 Hasher choice and HashDoS (design.md; PERF cross reference)

Rule: Any map whose keys an outsider controls uses the std `RandomState` hasher. A faster non-default hasher is allowed only for keys the program makes itself, only after a benchmark shows a gain, and only with a recorded reason (DES-07). A fixed seed hasher (`foldhash::fast::FixedState`, `BuildHasherDefault<FxHasher>`) never holds outside keys.
- Why: SipHash is slow for short keys but resists HashDoS. Faster hashers say they do not [A hashing page, A foldhash, A rustc-hash]. Attack effect is O(n^2) insertion [A Crosby and Wallach]. nexo reads outside input (MCP messages, JSON, tool names), so key origin matters.
- Checks:
  1. `disallowed-types` rows for `rustc_hash::FxHashMap`, `rustc_hash::FxHashSet`, `rustc_hash::FxBuildHasher`, `ahash::AHashMap`, `foldhash::fast::FixedState`, `std::hash::BuildHasherDefault`, each with `reason = "DES-06, DES-07"`. Alias paths must be listed on their own (section 1.2). Whether each path resolves is [U] (SP-14 style check; use `allow-invalid = true` for crates not in the tree). **Review: contradicted.** The review read the clippy path lookup source: an unresolved path gives a plain warning, not an error, and no warning when the crate is not loaded. **Review: not confirmed.** Whether `-D warnings` turns that warning into a failure.
  2. `cargo-deny` `[bans]` deny list for `fxhash` (unmaintained, RUSTSEC-2025-0057 [A]) and an allow list that admits `rustc-hash` or `foldhash` only through `wrappers = ["<crate>"]` so one crate owns the hasher. `deny-multiple-versions` cannot be combined with `wrappers` [A].
  3. `implicit_hasher` (pedantic) keeps public APIs generic over the hasher.
  4. Gain proof: the hot path benchmark ID named in the reason must show an Ir drop of at least X percent against the std hasher. X is an own start value, say 5 percent, because rustc saw 1 to 6 percent gains between hashers [A]. This is a guess; run a spike (SQ) on a nexo path before it becomes a number.
- False positives: a key that looks outside-controlled but is a closed enum or a typed id. Reason text explains.
- Gaming: a type alias in one module hides the use (section 1.2). Counter: list the alias path in `disallowed-types` too, and run the syn check from DES-07 on alias definitions. Also gaming: claim "internal keys" for what is really user input. Review only; no machine can trace key origin.
- Unverified: whether hashbrown's own default is foldhash now (the docs.rs page did not say). Whether `ahash` has advisories now.

### DES-07 A non-default collection needs a recorded reason (design.md)

Rule: A type from the non-default set needs a reason that names a benchmark ID or an ADR. Non-default set (proposal): `LinkedList`, `IndexMap`, `IndexSet`, `SmallVec`, `ArrayVec`, `ThinVec`, `CompactString`, `smallstr`/`smartstring` types, any interner, any non-std hasher, `BinaryHeap` (not in nexo's default list, but no risk; review).
- Mechanism, three layers:
  1. Dependency gate: `cargo-deny` `[bans]` deny list with `wrappers`, or an allow list, so the crate cannot enter a member crate without a protected-file edit. [A cargo-deny docs]
  2. Use gate: each type in `clippy.toml` `disallowed-types` with `reason = "needs DES-07 reason"`. A use then needs `#[expect(clippy::disallowed_types, reason = "...")]`. HAR-04 already forces the `reason`. [V clippy conf: `reason` and `replacement` supported]
  3. Content gate: an own xtask check `data-structure-reasons`. It walks syn, finds each `#[expect(clippy::disallowed_types, reason = "...")]`, and requires the reason text to match `bench:<id>` (id exists in `perf.toml`) or `ADR-NNNN` (file exists). It fails on a missing id and on identical reason strings reused across more than N sites (start value is a guess; N = 3).
- Measure: count of expects without a resolvable ID. Start at zero, ratchet.
- False positives: derive macros or generated code that mention the type. Exclude generated paths via the existing generated-code list.
- Gaming: write a real benchmark ID that does not exercise the type (check only that the ID exists). Counter: require the benchmark source file to name the type by text search (cheap syn or grep check). Another route is the alias hiding trick. Another is a `pub use` re-export in a shared module with one expect. Counter: allow re-exports only in one named module (`architecture.toml` entry), check by path.
- Reviewers still decide whether the benchmark proves the claim. Say so.

### DES-08 Output order does not depend on a hash (design.md)

Rule: Data that reaches an output, snapshot, hash, signature, log order, protocol message or test expectation comes from an ordered source. That means `BTreeMap`, `IndexMap`, or a `Vec` sorted by a total key. It never comes from iterating a std `HashMap` or `HashSet`.
- Why: std doc says order is arbitrary and the seed is random per map [A]. Reproducible Builds lists it as a source of unstable output [A]. rustc accepted an internal lint for the same reason, finding about 70 sites and a few real bugs [A].
- Checks:
  1. `iter_over_hash_type` at deny, with the limit that it sees only `for` loops (section 1.1). [V]
  2. `disallowed-methods` for the inherent methods `std::collections::HashMap::{iter, iter_mut, keys, values, values_mut, drain, retain, into_keys, into_values}` and the same for `HashSet`. Whether each path resolves on the pin is [U]. The review found these rows flag every order-free use, and any reason text passes them, so they cannot gate. **Review: not confirmed.** Whether an `IntoIterator::into_iter` row matches every type. `IntoIterator::into_iter` is a trait method, so `for x in map` and `map.into_iter()` are not reachable this way [U]; the lint in item 1 covers `for`, and nothing covers `.into_iter()` chains.
  3. Own syn check for `.into_iter()` and `.iter()` chains on a binding whose declared type is a std hash type. Needs type info; a syn check only sees names. Expect false negatives and some false positives. A more exact route is a Dylint lint (marked unverified in performance.md already) [U].
  4. Wrapper route: a `nexo` newtype over `HashMap` that exposes no iteration, as in Materialize [A] (**Review: not confirmed.**). The strongest check, since the compiler enforces it. Cost: one small module and a ban on std hash types outside it. Needs an ADR.
  5. Run test: a `determinism` xtask step that runs the golden and snapshot tests K times in separate processes and compares the output bytes. The review counts tests with at least one failing run across stress runs, not a byte compare. So a leak that fails every run still counts. The review cites the std `RandomState` source and the nextest design for the seed per process and the process per test. Seeds differ per process, so order leaks show up as a diff. If two runs draw orders at random and uniformly, they differ with chance 1 - 1/n! for n keys. So test maps need at least 3 keys. Start K = 3. This is own reasoning [U], and real orders are not uniform. **Review: not confirmed.** The minimum key count and the run count of 3.
  6. `cargo-deny` `[[bans.features]]` entry for `serde_json` with `deny = ["preserve_order"]`, or `allow` with `exact` (**Review: contradicted.** the review read the cargo-deny source: the `allow` with `exact` form denies every other enabled `serde_json` feature, so use `deny` only). Reason: that feature switches `serde_json::Map` from sorted to insertion order for every crate in the build [A]. Pick one on purpose and pin it. Syntax verified [A]. The review adds that a `serde` `HashMap` field also leaks hash order, and the `preserve_order` pin does not cover it. **Review: not confirmed.** That cargo-deny checks resolved features, through forwarding and dev dependencies.
- Threshold: zero unexempted iterations of a hash type; the determinism diff count is zero.
- False positives: iteration where the result is folded with a commutative operation (sum, count, set insert into another hash set). Exempt with `#[expect(clippy::iter_over_hash_type, reason = "order free: <why>")]`.
- Gaming: collect into a `Vec` and sort by a key that is not total, so ties keep hash order. Sort at one site but iterate the map at another. Copy to a `BTreeMap` just to pass the lint (acceptable, it is correct). Use `IndexMap::swap_remove`, which breaks insertion order with no hash iteration. A `sort_by_key` on a non-unique key is a review point only.

### DES-09 Pre-size collections (performance.md)

Rule: When the final size is known or bounded before the loop, create the collection with `with_capacity` or call `reserve`. Reuse a workhorse collection in a loop with `clear()`.
- Why: growth steps 0, 4, 8, 16; reaching 20 takes four allocations instead of one [A perf book].
- Checks (partial):
  1. `reserve_after_initialization`, `vec_init_then_push`, `repeat_vec_with_capacity`, `useless_vec`, `extend_with_drain`, `drain_collect`, `manual_retain` at deny. [V names and groups]
  2. A heap test per hot path (PERF-06 pattern) with an allocation block bound. If a path pushes in a loop without capacity, its block count exceeds the bound. This is the real check. Needs the bound written from the first measured run.
  3. Own syn check, report only. Scope: functions named in the `perf.toml` hot paths. It finds `Vec::new()`, `String::new()` or `HashMap::new()` bound to a `let mut`, then `push` or `insert` inside a `for` loop. The loop must run over a source with a known length. The count of such sites is the measure. False positive rate is unknown [U].
- Gaming: `with_capacity(1_000_000)` everywhere to pass a count (memory up). Counter: the heap test's peak bytes bound (QM-75 style) and the `perf-heap` report.
- No lint for "push in loop without capacity" was found [A].

### DES-10 Small vector and small string types are earned (design.md)

Rule: `SmallVec`, `ArrayVec`, `CompactString` and `smallstr` types need a heap test. The test must show at least one fewer allocation per call on the measured path. The containing type must still meet its DES-05 size bound.
- Why: inline buffers cut allocations but make the container bigger and the operations slightly slower [A perf book]. `smallvec` had a critical heap overflow in `insert_many` (RUSTSEC-2021-0003) [A].
- Checks: DES-07 gates (dependency, use, reason). `cargo-deny` `advisories` already blocks a vulnerable version. Size test from DES-05 on the container's parent.
- Measure: allocation blocks per call before and after, from the same heap test. Start threshold: drop of at least 1 block per call on the benchmarked path, own number [U].
- Gaming: write a heap test that only calls the happy path with short inputs. Review the test inputs against the real size distribution (log lengths, as the perf book suggests [A]).

### DES-11 Interning is bounded and scoped (design.md)

Rule: An interner has a clear owner, a clear end of life, and a bound on distinct strings. Start with `Arc<str>` for repeated names; add an interner only after a benchmark shows string compare or clone cost on a hot path.
- Why: Interner pages did not state that strings are ever freed [A lasso, string-interner], so a long-lived interner fed by outside input can grow without end. Whether this holds is [U]; read the source before relying on it. **Review: not confirmed.**
- Checks: DES-07 gates. A heap test with a peak bytes bound that feeds many distinct strings. Review for the owner and the bound.
- Gaming: bound enforced only in the test, not in code. Review.

### DES-12 Map and set keys are stable and consistent (design.md)

Rule: A key type has no interior mutability. Its `Hash`, `Eq` and `Borrow` agree: equal keys hash equal. Use `entry` instead of `contains_key` then `insert`.
- Why: A key that changes while stored, or a `Hash` that disagrees with `Eq`, is a logic error. The result is unspecified: wrong answers, panics, or non-termination, but no UB [A std HashMap and BTreeMap docs].
- Checks, all [V] from source on master:
  1. `mutable_key_type` (suspicious) at deny. `ignore-interior-mutability` defaults to `["bytes::Bytes"]`. Any added entry is a recorded exception and needs a reason.
  2. `derived_hash_with_manual_eq` (correctness). It fires on derived `Hash` with a hand written `PartialEq`.
  3. `impl_hash_borrow_with_str_and_bytes` (correctness).
  4. `map_entry` (perf) for the two lookup pattern.
- Threshold: zero hits.
- False positives: `mutable_key_type` fires on a key whose interior mutable field does not feed `Hash` or `Eq` (a cache cell). Then expect with a reason, or add the type to `ignore-interior-mutability`.
- Gaming: add a type to `ignore-interior-mutability` to silence it. `clippy.toml` is a protected config, so it needs review. No check proves a manual `Hash` is consistent with `Eq`; a property test (`a == b` implies equal hashes) is the stronger proof and belongs to testing.md.

### PERF-xx Per-type allocation and clone budget (performance.md)

An addition for performance.md, not design.md: tie DES-05, DES-09 and DES-10 to `harness/perf.toml` by adding a `[type_sizes]` table (type path to max bytes) next to the heap bounds. Gate with the existing `check:perf-heap` plus a new `check:type-sizes` step. No new threshold in prose; the number goes in the QM row. Also add `clone_on_ref_ptr` (restriction) so `Arc::clone(&x)` is explicit and greppable: a report count of `.clone()` on `Arc` in hot functions.

## 4. Rules that only review can check

| Rule | Why no measure exists |
| --- | --- |
| Pick `Vec` or `VecDeque` or `BTreeMap` by the access pattern | The right choice depends on the operation mix and size. A machine can only measure after the fact with a benchmark. Chameleon and CollectionSwitch do this at runtime for Java [A], and no Rust equivalent was found. |
| A "never mutated" `String` field should be `Box<str>` or `Arc<str>` | Needs data flow across the crate. No lint found. |
| Key origin: is this map key attacker controlled | Taint tracking across modules. No tool in our stack does it. |
| The benchmark named in a reason really tests the claimed type | A machine can check that the ID exists and the source names the type. It cannot check that the benchmark measures the right thing. |
| Sort keys are total (no ties that keep hash order) | Needs a proof about the data. |
| Long-lived collections have a bound (caches, interners, queues) | The bound is a product decision. Heap peak tests cover only the exercised scenarios. |
| Use smaller integers (`u32` ids) to shrink types | Safe only when the value range is known. A type size test shows the gain, not that the range holds. |
| `Cow` use pays off | Gain depends on the borrowed to owned ratio of real inputs. Only a benchmark on real input shows it. |

## 5. Ideas beyond the obvious

1. Newtype wrapper with no iteration (Materialize; **Review: not confirmed.**) as a compile-time check of DES-08. Strongest and cheapest to run. [A]
2. Multi-process determinism run (DES-08 item 5): turns a review-only rule into a measure by using the random seed as a free fuzzer. Own idea, needs a spike. [U]
3. `cargo-deny` feature bans to pin `serde_json` order semantics (DES-08 item 6). [A]
4. Reason must carry a benchmark ID that the xtask resolves (DES-07). Stops free text excuses. Own design.
5. Type size table in `perf.toml` with bounds that only fall (DES-05). Same pattern nexo already uses for heap bounds.
6. Allocation count per call as the proxy for most capacity and container rules. One heap test catches missing `with_capacity`, accidental `clone`, `Rc<String>` churn and `format!` in a loop, without a lint for each. [A perf book on dhat-rs]

## 6. Open spikes proposed

| Id | Question | Needed for |
| --- | --- | --- |
| SQ-DS-1 | Does each `disallowed-types` and `disallowed-methods` path in DES-02, DES-06 and DES-08 resolve on the pinned clippy? Include `HashMap::iter`, the alias paths, and whether `HashMap::new()` as an expression trips the type table. | DES-02, DES-06, DES-08 |
| SQ-DS-2 | Name of the stack frame lint on the pin: `large_stack_frames` or `large_unopt_stack_frames`. | DES-05 |
| SQ-DS-3 | Does the determinism run (K = 3) catch a planted hash order leak in a 3 key map within K runs, over 100 trials? | DES-08 |
| SQ-DS-4 | On one real nexo hot path, how much does a non-std hasher change Ir? Sets the DES-06 gain threshold. | DES-06 |
| SQ-DS-5 | Search the rust-clippy issue tracker for a `with_capacity` in loop lint. | DES-09 |
| SQ-DS-6 | Read lasso and string-interner source: are interned strings ever freed? | DES-11 |
| SQ-DS-7 | Which std type sizes on the pin change between targets? Decides which targets the size test runs on. **Review: not confirmed.** | DES-05 |

## 7. Machine checks found

Source-verified on clippy master (names, groups, config keys; pinned toolchain still unchecked, see SP-14):

- Lints: `linkedlist` (pedantic), `box_collection`, `redundant_allocation`, `large_enum_variant`, `result_large_err`, `large_const_arrays`, `map_entry`, `vec_init_then_push`, `useless_vec`, `extend_with_drain`, `drain_collect`, `manual_retain`, `unnecessary_to_owned` (all perf), `vec_box`, `borrowed_box`, `reserve_after_initialization` (complexity), `rc_buffer`, `rc_mutex`, `iter_over_hash_type`, `clone_on_ref_ptr` (restriction), `option_option`, `implicit_hasher`, `large_types_passed_by_value`, `large_stack_arrays` (pedantic), `mutable_key_type`, `repeat_vec_with_capacity`, `large_unopt_stack_frames` (suspicious), `derived_hash_with_manual_eq`, `impl_hash_borrow_with_str_and_bytes` (correctness), `owned_cow`, `disallowed_types` (style), `disallowed_methods`.
- Config keys with defaults: `enum-variant-size-threshold` 200, `large-error-threshold` 128, `pass-by-value-size-limit` 256, `array-size-threshold` 16384, `stack-size-threshold` 512000, `vec-box-size-threshold` 4096, `ignore-interior-mutability` `["bytes::Bytes"]`, `disallowed-types` fields `path`, `reason`, `replacement`, `allow-invalid`.
- Doc-read only [A]: `cargo-deny` `[bans] deny` with `wrappers`, `[[bans.features]]`; `static_assertions` size macros; dhat-rs heap tests; const `size_of`.

Own proposals, not yet built or tested:

- xtask `type-sizes`: type size table in `perf.toml` plus a test per listed type.
- xtask `data-structure-reasons`: syn walk of `#[expect(clippy::disallowed_types, ...)]` reasons, requiring a resolvable benchmark ID or ADR.
- xtask `determinism`: run golden tests in K separate processes and diff the bytes.
- Report only `capacity-in-loops` syn check.
- `disallowed-methods` rows for std hash type iteration methods and the `disallowed-types` rows for non-default collections. Path resolution is [U] (SQ-DS-1).
- A newtype over `HashMap` with no iteration (Materialize pattern; **Review: not confirmed.**), needing an ADR.

## Sources

The table in [section 2](#2-primary-and-standard-sources) and the URL line under the lint table in [section 1](#1-clippy-lint-facts-all-v-from-source-on-master-unless-noted) give each source. The research read them on 2026-11-28. A source marked as a search summary, not fetched or not read was not read in full.
