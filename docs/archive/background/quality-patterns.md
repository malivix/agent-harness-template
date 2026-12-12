# Research notes: design patterns and paradigms (design.md, prefix DES)

Background research from the nexo project, dated 2026-11-28; kept unchanged. Links to nexo files may not resolve.

Date: 2026-11-28
Recheck: 2027-05-28
Scope: which Rust design pattern fits which use case, and which pattern smells a clippy lint or an own syn pass can count. It feeds the Design patterns section of [design.md](../../../template/docs/standards/design.md).
Status: research notes, **Proposed**. Every recommendation is Proposed. Only the owner accepts a rule.

1. Question: which pattern fits each common use case in a Rust workspace, and which misuse can a machine check find?
2. Class: New layer. It feeds a new standards section. Section 5 holds 25 tool fact rows, and section 3 cites more.
3. Criteria: a primary source read this session; a pros and cons line per pattern; a check that names its start value, false positives and gaming; no repeat of a rule code.md or api-design.md holds.
4. Decision: the rules and QM rows of the Design patterns section of design.md.
5. Out of scope: the rules section 1 lists, which nexo already holds.

Review marks. A second agent reviewed the draft built on this note on 2026-11-28, not this note. Its verification log gives two marks here. **Review: contradicted** means the review found the claim wrong at its source. Read the claim as [U], whatever label it shows. The review's corrected fact follows the mark. **Review: not confirmed** means the review left the claim open.

Rule IDs, QM numbers and spike names inside this note are its own working labels. They are not standards IDs. The standards assign their own IDs.

Author: research agent. Nothing in the repository was edited.
Labels follow README: [V] confirmed at a primary source this session, [A] seen in an abstract or secondary page, [U] unverified.

## 0. How to read this

- Section 1 lists what nexo already has, so DES does not repeat it.
- Section 2 gives the decision table (use case to pattern, with pros and cons).
- Section 3 gives candidate rules. Each has a source, a machine check, a start threshold, false positives and gaming.
- Section 4 lists rules that only review can check, and why.
- Section 5 lists the tool facts, with URLs.
- Section 6 lists open spikes and unverified items.
- Section 7 gives the proposed QM rows and step ID.

Thresholds below are start values with no evidence behind them unless a source says otherwise. They need a baseline run (as QM does for QM-10 to QM-13).

## 1. What nexo already covers (do not repeat)

| Existing | Where | Gap this note fills |
| --- | --- | --- |
| State is one enum | CODE-06 (review only) | No decision rule typestate versus enum; no machine proxy |
| Meaning in types, parse at the edge | CODE-05 (`fn_params_excessive_bools`, review) | Newtype rules are review only |
| Newtype hides its field, no `Deref` | API-07 (review only) | Mechanical check missing |
| Builders take required values up front | API-08 (`return_self_not_must_use`, review) | Required-field typestate option, builder smells |
| Ports live with their user; real I/O only in adapters; generic or dyn | CODE-20 to CODE-24, QM-31, QM-32 | Single-impl trait check; clock and random in core |
| Decide in core, act in shell | CODE-03 (`no-io`) | Only I/O paths are checked (clock and random unclear) |
| Match every case | CODE-07 (`wildcard_enum_match_arm`) | Visitor versus enum guidance |
| Typed errors, no `Box<dyn Error>`, no panics | CODE-15 to CODE-19 | `result_large_err`, `map_err_ignore`, `Result<_, String>` |
| Locks across `.await`, channels bounded | ASYNC-01 to ASYNC-08 (await_holding_*, disallowed unbounded channels) | Actor versus shared state choice; guard-returning APIs |
| Blanket impls, type params, where predicates reported | QM-20 (report, never gates) | Gate or ratchet them |
| Macro allow list | CODE-45, QM-19 | None. Reused as the counter for hiding |
| Size, args, bools, nesting, type complexity | QM-10 to QM-13 | None |

Existing lint table already holds `redundant_clone` (conditional on SP-14). `rust-quality.md` lists `clone_on_ref_ptr` and `rc_buffer` as warn candidates but `code.md` does not list them as decided.

## 2. Decision table: use case to pattern

Source for the whole table: the books named per row, plus the tool facts in section 5. Pros and cons marked [V] come from the page named. **Review: not confirmed.** The table as evidence. It is this note's synthesis.

| Use case | Pick | Pros | Cons | Pick something else when |
| --- | --- | --- | --- | --- |
| Two values of the same primitive type can be confused (ids, units) | Newtype with private field and checked constructor | Compile-time distinction, zero runtime cost, change the inner type later [V: patterns book newtype; API Guidelines C-NEWTYPE] | Boilerplate: forwarding and derives [V: patterns book newtype; Effective Rust Item 6]. Temptation to add `Deref` (see DES-01) | A `type` alias is not a newtype. It gives no distinction [V: patterns book newtype] |
| Input arrives untrusted | Parse once into a precise type (newtype or enum) | State learned at the edge stays in the type [V: Alexis King, 2019] | Needs an error path at every edge | Value is already checked by a type |
| Operations must run in a fixed order and misuse is costly; the caller knows the state at compile time | Typestate (generic state parameter or one type per state; transitions consume `self`) | Misuse fails to compile; consuming `self` stops reuse of the old state [V: Embedded Rust book; cliffle] | Generic proliferation; docs spread over many types; `self` by value is awkward in loops; public state traits need sealing [V: cliffle]. One 2026 case study (3 components) found better faultlessness and testability but more boilerplate [A: Heuer, arXiv 2607.02744] | State is chosen at run time, comes from storage or the network, has many states, or transitions can go back. Use a state enum (CODE-06) |
| State chosen at run time, persisted, serialized or stored in a collection | State enum, one variant per state, data inside the variant | One type; exhaustive `match` finds every site (CODE-07) | Invalid transitions are a run-time error, not a compile error | Linear, statically known flow: typestate |
| Many optional settings | Builder; required values in the builder's constructor | One-liners and growth without breaking callers [V: patterns book builder] | More code than a struct literal [V: patterns book builder]. Consuming builder cannot be reused; `&mut self` builder has chaining lifetime traps [V: Effective Rust Item 7] | Few fields: constructor or struct literal with `Default` |
| Required fields must be compile-time checked | Builder generated with typestate by a derive crate | `bon` generates typestate builders, so a missing required field fails to compile [V: bon-rs.com; **Review: not confirmed.**] | New dependency (needs a CODE-40 row); macro-generated code hides from syn checks | Hand-written builder with required values in `new` (API-08) |
| One swappable operation, one call site type | Closure or `Fn` parameter | No new type; cheap | No name or docs; poor for state | Several methods, state, or two or more impls: trait |
| Several interchangeable algorithms | Strategy as trait | Separation of concerns [V: patterns book strategy] | One module per strategy; users must learn the differences [V: patterns book strategy] | One algorithm: no trait (DES-06) |
| Closed set of cases inside the workspace | Enum plus `match` | Compiler lists every site (CODE-07) | A new variant touches every `match` | Open set of plug-ins: trait object |
| Walk a tree with several independent passes | Visitor with `walk_*` helpers | Traversal shared across passes; no-op defaults [V: patterns book visitor] | More code than a `match` for one pass | One pass or a closed enum: `match` |
| A resource must be released or undone on every exit path | RAII guard (`Drop`) | Prevents leak and use-after-release [V: patterns book RAII] | `Drop` cannot fail or block [V: C-DTOR-FAIL, C-DTOR-BLOCK]; no async drop | Async cleanup: explicit `close().await` plus guard that logs if skipped |
| Many tasks touch one piece of state | Shared state: `Arc<Mutex<T>>` | Simple for short non-async sections | Deadlock risk, lock scope care; keep related data under one lock; do not return guards [V: Effective Rust Item 17] | State is held across `.await` or ordering matters: actor |
| One owner must serialize operations, with async I/O inside them | Actor: task plus handle plus bounded channel | One task owns the state; no lock across `.await` [V: Ryhl] | Cycles of bounded channels deadlock; shutdown stalls on handle cycles [V: Ryhl] | Tiny plain data: mutex or atomic |
| Logic must be testable without a machine | Functional core, imperative shell | Core test needs no files, network or clock [A: Bernhardt screencast; secondary summaries only] | Shell has few branches but many dependencies [A] | Code that is only glue |
| Swap I/O technology, test without it | Ports and adapters | Core built and checked apart from outside technology [V: Cockburn, 2005] | Indirection; a trait with one impl is pure cost (DES-06) | Pure logic needs no port |
| Hot loop bound by cache, proven by a benchmark | Data-oriented layout (struct of arrays, arena, flat vectors) | Fewer cache misses [A: Acton CppCon 2014, C++ talk, not Rust] | Harder to read; no evidence it pays off without a profile | Anything without a benchmark: ordinary types |
| Any failure the caller can act on | Error as value (`Result` with a typed enum) | Caller matches the cause (CODE-15) | Boilerplate for `?` chains | Invariant broken by a bug: panic only in tests (CODE-17) |

## 3. Candidate rules

IDs here are working labels. The author assigns final DES numbers.

### DES-01 No `Deref` for inheritance

- Rule: Only a smart pointer or a guard implements `Deref` or `DerefMut`. A domain type never does, to reuse the methods of an inner type.
- Sources: patterns book anti-pattern "Deref Polymorphism" [V] https://github.com/rust-unofficial/patterns (file `src/anti_patterns/deref.md`, read from a clone dated 2026-09-21). It names three harms: surprising, no subtyping so traits do not carry over, single inheritance only. API Guidelines C-DEREF [V] https://rust-lang.github.io/api-guidelines/predictability.html#c-deref. Rust for Rustaceans site erratum says `Deref` is for smart pointers, not newtypes [V] https://rust-for-rustaceans.com/.
- Conflict with the existing text: API-07 says newtypes never get `Deref`, which matches. But guards and smart pointers (a `MutexGuard`-like type nexo writes) need `Deref`. DES-01 must name that exception.
- Machine check: own syn pass. Count `impl Deref for` and `impl DerefMut for` items outside the allow list in `harness/architecture.toml`. Match the last path segment, and resolve `use ... as` renames. Start: 0 outside the allow list.
- Clippy: no lint flags a `Deref` impl used for inheritance. I checked lint declarations in rust-clippy at commit a7c663e (2026-11-28): 830 declared lints (**Review: contradicted.** the review counted 842 entries in `declared_lints.rs`), none about implementing `Deref`. `borrow_deref_ref`, `explicit_deref_methods`, `deref_by_slicing` and `deref_addrof` cover uses of deref only. [V, by name search of the source; a lint under a name I did not search is possible]
- False positives: real guard and smart pointer types. Counter: allow list with a reason per entry.
- Gaming: generate the impl in a macro (QM-19 gates new macros; **Review: contradicted.** the review reports QM-19 counts only `macro_rules!`, so a `Deref` derive such as `derive_more::Deref` escapes it); implement `AsRef` or `Borrow` and call it implicitly (harmless); a `Deref` impl in a test module. Counter: scan test modules too.

### DES-02 Clone is a decision, not a borrow-checker fix

- Rule: Do not add `.clone()` only to silence the borrow checker. First restructure: borrow, split the struct (compose-structs pattern), take with `mem::take`, or pass ownership. A deep clone that stays needs a reason.
- Sources: patterns book anti-pattern "Clone to satisfy the borrow checker" [V] (`src/anti_patterns/borrow_clone.md`). Compose Structs pattern [V] (`src/patterns/structural/compose-structs.md`). Effective Rust Item 15: cloning is a quick fix for small immutable data, but copies drift when data changes [V] https://www.lurklurk.org/effective-rust/borrows.html. Empirical: in a mining study of the 18 most-starred Rust projects (87,726 code changes, 57,214 commits), removing a `clone()` call is the most common borrow-checker fix pattern [V] Shirzad and Lam, Empirical Software Engineering, https://www.patricklam.ca/papers/23.emse.rust-bug-patterns.pdf (the PDF text states the counts; venue is from the manuscript header "Empirical Software Engineering manuscript", journal name otherwise [A]). **Review: not confirmed.** The inference that adding clones caused defects. The paper shows only that clones are often removed. It calls this a borrow-checker-related bug fix pattern.
- Machine check, three layers:
  1. Clippy, all verified in source at a7c663e. `clone_on_copy` (complexity, on by default). `unnecessary_to_owned` (perf). `redundant_clone` (nursery, so name-only per SP-14). `implicit_clone` (pedantic). `assigning_clones` (pedantic). `needless_pass_by_value` (pedantic). `clone_on_ref_ptr` (restriction).
  2. Deny `clone_on_ref_ptr`. It forces `Arc::clone(&x)` for reference-counted pointers. After that, a remaining `.clone()` method call is not on a known `Rc` or `Arc`. This lets layer 3 count deep clones.
  3. Own syn count of `.clone()`, `.to_owned()`, `.to_vec()` and `Clone::clone(..)` calls per crate. Report first, then a per-crate ratchet in `ratchets/` (never a gate, because many clones are right). Measure: calls per crate, and per 1,000 code lines.
- Unverified: whether clippy `disallowed_methods` can ban `core::clone::Clone::clone` in a marked set of hot crates. The config lists fully qualified method paths [V: lint_configuration.md], but trait method paths and per-crate scoping were not tested. Per-crate `clippy.toml` loading is [U] (the search order is in the book's configuration page, not read in full).
- False positives: legitimate clones in config, tests, `Arc` handles in fixtures. Counter: ratchet counts non-test code only.
- Gaming: replace `.clone()` with `.to_owned()`, `.into()`, `Rc::new(x.clone())`, `.cloned()`; or wrap in `Rc<RefCell>` (DES-04). Counter: count the larger method set; DES-04 counts the wrapper.

### DES-03 No stringly typed APIs

- Rule: A closed set of values is an enum. A checked value is a newtype. A public function or field does not take `String` or `&str` for a kind, mode, status, level, format or action.
- Sources: C-CUSTOM-TYPE [V] https://rust-lang.github.io/api-guidelines/type-safety.html#c-custom-type. Parse, don't validate [V] https://lexi-lambda.github.io/blog/2019/11/05/parse-don-t-validate/. Existing CODE-05.
- Clippy: no lint for this. No lint with "stringly" in its source; `str_to_string` and `ptr_arg` are unrelated. [V, name search]
- Machine check: own syn pass with three measures.
  - (a) Public `fn` parameters and `pub` struct fields typed `String`, `&str`, `Cow<str>` whose name is in a word list (kind, mode, status, state, level, format, method, action, op, type, phase). Start: 0 outside the allow list.
  - (b) `match` on a string scrutinee with 3 or more string-literal arms. Start: report. **Review: not confirmed.** The start value of three arms.
  - (c) Chains of 3 or more `== "literal"` on one value in one function. Start: report.
- False positives (**Review: not confirmed.** the false-hit rate on normal Rust code): nexo speaks MCP and JSON-RPC, so protocol method and tool names arrive as strings. Wire crates and parsers need the allow list. This is the main reason (b) and (c) start as report. SQ needed: count hits on the M1 baseline.
- Gaming: rename the parameter to `s` or `value`; use `&'static str` constants; hide the match behind a lookup table. Counter: (b) and (c) are name-free; table lookups stay a review item.

### DES-04 No `Rc<RefCell<T>>` as a default

- Rule: `Rc<RefCell<_>>` needs an allow-list entry with a reason. Prefer ownership, a split struct, an arena with indexes, or message passing. In multi-threaded or async crates `Rc` cannot cross `spawn` anyway.
- Sources: Effective Rust Item 15 (RefCell moves borrow checks to run time, so a conflict panics) [V]; Item 17 (prefer message passing, keep related data under one lock) [V]. Rust Book chapter on reference cycles (leak risk) [A, appeared in search results, not opened].
- Clippy: there is no lint against `Rc<RefCell<_>>`. The lint `rc_mutex` (restriction) even recommends `Rc<RefCell<_>>` as the replacement for `Rc<Mutex<_>>`. [V: clippy_lints/src/types/mod.rs and rc_mutex.rs at a7c663e]. Related and verified: `rc_buffer` (restriction), `redundant_allocation` (perf), `arc_with_non_send_sync` (suspicious), `rc_clone_in_vec_init` (suspicious), `await_holding_refcell_ref` (already in nexo).
- Machine check (the review dropped `Rc<Cell<` from this list: the cited reason is a run-time panic, and a `Cell` cannot panic): own syn pass counting type paths `Rc<RefCell<`, `Rc<Cell<`, `Arc<Mutex<`, `Arc<RwLock<` and bare `RefCell<`, per crate. Start: `Rc<RefCell<` = 0 outside the allow list; the `Arc<Mutex<` family is a per-crate ratchet (report first).
- False positives: single-threaded UI or interpreter state that needs shared mutation; test doubles. Counter: allow list.
- Gaming: a `type Shared<T> = Rc<RefCell<T>>` alias; `use std::rc::Rc as R`; a newtype around it. Counter: flag any alias or newtype definition containing the pair (counted once at the definition); resolve `use ... as` renames (**Review: not confirmed.** that a syn pass can resolve renames and aliases across crates). syn does not see through macros, so QM-19 still matters.

### DES-05 Keep generics few and earn each one

- Rule: A generic parameter exists because two or more concrete types use it today (CODE-09). Bounds stay short. A helper trait that only hides bounds counts as generic load.
- Sources: Effective Rust Item 12: default to generics, but trait objects fit mixed collections, smaller code and run-time types [V] https://www.lurklurk.org/effective-rust/generics.html. Patterns book "Avoid complex type bounds with custom traits" lists this as a pattern, with the cost of one more item to learn [V]. This is the loophole to close: it is the gaming route for any bounds count.
- Clippy, verified at a7c663e: `type_complexity` (complexity; default threshold 250, nexo uses 200), `trait_duplication_in_bounds` and `type_repetition_in_bounds` (both nursery), `multiple_bound_locations` (style), `implied_bounds_in_impls` (complexity), `extra_unused_type_parameters` (complexity), `impl_trait_in_params` (restriction), `too_many_arguments` (complexity; default 7). Config `max-trait-bounds` default 3 [V: lint_configuration.md]. I do not recommend `impl_trait_in_params`: C-GENERIC encourages `impl Trait` arguments, so the lint fights the API Guidelines.
- Machine check: own syn pass, already reported as QM-20 (type, lifetime and const parameters; where predicates; blanket impls). Proposal: move QM-20 to a per-crate ratchet after the M1 baseline; add start gate values only after SQ-01 style evidence. Measures: type parameters per item (start 3), predicates per item (start 4), blanket impls per crate (ratchet).
- False positives: serialization and builder crates with honest generic needs. Counter: per-crate ratchet, not one global number.
- Gaming: helper trait with a blanket impl. Counter: blanket impls are counted (QM-20).

### DES-06 A trait needs two implementors or a listed port

- Rule: A workspace trait has at least two `impl` blocks in the workspace (a real adapter and a fake count), or it is a listed port, or it is a marker, extension or sealed trait with a reason. No trait for a future need.
- Sources: CODE-09, CODE-23, patterns book strategy cons (one module per strategy) [V]. Cockburn: a port exists for a technology boundary [V]. No source measures "premature abstraction" in Rust. No Rust lint detects a single-impl trait [V, name search at a7c663e found none].
- Machine check: own syn pass across the workspace. For each `trait` item, count `impl Trait for` blocks over all crates, including `#[cfg(test)]` modules. Report traits with 0 or 1 impl. **Review: not confirmed.** The false-hit rate on normal Rust code. Start: report, then gate on new traits only after the baseline.
- Rustdoc JSON would give the same graph, but its output format is documented as experimental [V: https://doc.rust-lang.org/rustdoc/unstable-features.html], so syn is the safer base.
- False positives: traits implemented only by derive macros or `async_trait`-style expansions (syn does not see generated impls); published traits that outside crates implement; blanket impls (count as 1 but cover many). Counter: allow list; count blanket impls as 2. The review found that a blanket impl counted as two lets one blanket impl pass, so it counts a blanket impl as one.
- Gaming: add a dummy impl. Counter: require a fake to appear in at least one test by name (approximate), and review.

### DES-07 Typestate and state enum: pick by who knows the state

- Rule (decision, review-owned): Typestate when the caller knows the state at compile time, the flow is linear, and misuse is costly. State enum when the state is chosen at run time, stored, serialized, or has many states or back edges. Never both flags and states (CODE-06).
- Sources: Embedded Rust book typestate page [V] https://docs.rust-embedded.org/book/static-guarantees/typestate-programming.html (benefits only; it states no costs). cliffle "The Typestate Pattern in Rust" [V] https://cliffle.com/blog/rust-typestate/ (costs: generic proliferation, `self` by value in loops, wrapper boxes, sealing). Heuer 2026 [A] https://arxiv.org/abs/2607.02744 (case study, 3 components, no sample size for interviews). No controlled study of typestate usability in Rust was found [V by search, one search]. The patterns book has no typestate chapter [V by grep of the clone]. Effective Rust Item 7 does not mention typestate [V].
- Machine checks (proxies only):
  - Struct with 2 or more `bool` fields: already QM-11 (`struct_excessive_bools`, pedantic [V]; nexo limit 2).
  - A struct with a field typed by a status enum plus 2 or more `Option<_>` fields: syn report (**Review: not confirmed.** the start value of two). Start: report. This finds "state with data that is valid only in some states".
  - A type with `PhantomData<S>` whose state trait is public: require a sealed supertrait (API-06, C-SEALED [V anchor exists]). Start: gate for crates marked `published`.
  - State types and builders carry `#[must_use]`. The reference says `#[must_use]` works on struct, enum, union, function and trait, and an unused value triggers the `unused_must_use` lint [V: https://doc.rust-lang.org/reference/attributes/diagnostics.html]. Clippy `must_use_candidate` and `return_self_not_must_use` are pedantic [V]. code.md lists both as warn; whether the allow list drops `must_use_candidate` is [U].
  - Typestate parameters per type at most 1 (start value, no evidence): generic proliferation is the stated cost.
- False positives: the status-plus-`Option` heuristic hits ordinary records. Report only.
- Gaming: hold the state in a `u8` or string. Counter: DES-03.

### DES-08 Newtype and checked values: make API-07 mechanical

- Rule: Domain ids and units are newtypes with a private field; a type alias is not a newtype; a checked newtype cannot be built by deserialization without the check.
- Sources: C-NEWTYPE, C-NEWTYPE-HIDE [V: type-safety.md and future-proofing.md anchors exist in api-guidelines clone dated 2025-07-07]. Patterns book newtype ("as opposed to using `type`") [V]. serde container attribute `try_from` deserializes the source type, then converts through `TryFrom` [V] https://serde.rs/container-attrs.html. Parse, don't validate [V]. Heuer 2026 [A]: newtype plus parse-don't-validate gives high quality at low cost.
- Machine check: own syn pass with four measures. All are start 0 outside the allow list.
  1. `pub struct X(pub T)` and single-field `pub struct X { pub f: T }` where T is a primitive, `String` or `Vec`. Clippy `partial_pub_fields` (restriction [V]) covers only partly public structs, so it does not find this.
  2. `pub type FooId = <primitive or String>` and similar aliases. Alias is not a distinct type.
  3. A struct with a fallible constructor (`fn new(..) -> Result<Self, _>` or `impl TryFrom`) that also derives `Deserialize` without `#[serde(try_from = ..)]` or `from`. This is a bypass of the check.
  4. Public function with 2 or more parameters of the same primitive type named `*_id` (report): swapped-argument risk.
- False positives: public wrapper types for FFI or wire formats; `Result<T>` style aliases (restrict measure 2 to a primitive right-hand side). The review adds that measure 1 hits generic wrappers and one-field config structs, and measure 3 hits any fallible type that derives `Deserialize`. Counter: allow list.
- Gaming: private field plus a `pub fn inner_mut()`; hand-written `Deserialize`; naming a param `x`. Counter: grep for getters returning `&mut T` of the inner field (report); review.

### DES-09 Builders: required values in the constructor; flag the smells

- Rule: See API-08. Add: a builder, its setters, and a type returned by a consuming method carry `#[must_use]`. A struct with many optional public fields has a builder.
- Sources: C-BUILDER [V anchor exists], patterns book builder [V], Effective Rust Item 7 [V] (consuming versus `&mut self`; no typestate).
- Clippy: `return_self_not_must_use` (pedantic), `must_use_candidate` (pedantic), `new_without_default` (style), `too_many_arguments` (complexity), `new_ret_no_self` (style). All [V] at a7c663e.
- Machine check (**Review: not confirmed.** the start value of four): own syn report of `pub struct` with 4 or more `Option<_>` public fields and no `Builder` type or `#[non_exhaustive]` (start: report; the number 4 is a start value tied to API-08's review aim of three). Gate on `build()` returning `Result` when the builder validates: not checkable, since syn cannot see "validates".
- Unverified: `typed-builder` compile-time required fields; `bon` is verified (see section 5; **Review: not confirmed.**). Adding either needs a CODE-40 dependency row and a check that generated code does not hide from DES checks.

### DES-10 RAII guards: Drop is small, cannot fail, cannot block

- Rule: A guard type has `#[must_use]`. `fn drop` does not panic, does not call `unwrap`, `expect`, `panic!` or `assert!`, and does not block (no `block_on`, `.join()`, `thread::sleep`, file or socket I/O). Teardown that can fail goes in `close()` returning `Result`; `Drop` calls the same code and logs any error.
- Sources: patterns book RAII [V]; C-DTOR-FAIL and C-DTOR-BLOCK [V: dependability.md]; Effective Rust Item 11 (title only [V]).
- Clippy [V at a7c663e]: `let_underscore_lock` (correctness, on by default; catches `let _ = mutex.lock()` that drops the guard at once; **Review: contradicted.** the review reports the clippy lint covers only `parking_lot` locks, while the rustc lint of the same name covers `std` locks and is deny-by-default); `let_underscore_must_use` (restriction); `mem_forget` (restriction; `forget` skips `Drop`); `significant_drop_tightening` and `significant_drop_in_scrutinee` (both nursery, so not stable gates); `await_holding_lock` (suspicious).
- Machine check: own syn pass.
  1. For each `impl Drop for T`: T has `#[must_use]` (start 0 misses). **Review: contradicted.** The review found no source for this, and it flags plain resource types. It narrowed the rule to guard types.
  2. Inside `fn drop`, plus functions of the same file that `drop` calls directly (one level): no `unwrap`, `expect`, `panic!`, `assert*!`, `todo!`, and none of the blocking calls in a deny list in `harness/architecture.toml` (start 0).
- False positives: a guard that must flush a file in `drop` (sync I/O is the point); non-blocking `try_send`. Counter: allow list with reason.
- Gaming: put the work in a helper two calls deep. Counter: one level is checked, deeper is review; `disallowed_methods` for `block_on` and `thread::sleep` crate-wide stays on regardless.

### DES-11 Shared state or actor: choose by what the lock would span

- Rule (decision, review-owned): A mutex for short sections on plain data with no `.await` inside. An actor (one task, a handle holding a bounded `mpsc` sender, `oneshot` for replies) when operations need async I/O, ordering or serialization. Never return a lock guard from a public function. Keep data that must stay consistent under one lock.
- Sources: Effective Rust Item 17 [V]. Ryhl, "Actors with Tokio" [V] https://ryhl.io/blog/actors-with-tokio/ (the page gives the structure and the pitfalls: bounded channels, shutdown cycles, bounded-channel deadlock cycles; it does not compare actors with mutexes, so the choice rule above is this note's own synthesis, [U] as evidence).
- Clippy [V]: `await_holding_lock` (suspicious), `await_holding_refcell_ref` (suspicious, already in nexo), `mutex_atomic` and `mutex_integer` (restriction; a `Mutex<bool>` or `Mutex<u64>` should be an atomic). The review adds the known `Condvar` false positive from the clippy docs, and the docs' caveat that an atomic does not behave like the mutex it replaces.
- Machine check: own syn pass.
  1. `pub fn` return types naming `MutexGuard`, `RwLockReadGuard`, `RwLockWriteGuard`: start 0. **Review: contradicted.** The review reports these three names miss owned and mapped guards. It matches a `Guard` suffix under `std::sync`, `tokio::sync` or `parking_lot`.
  2. Structs with 2 or more lock fields: report (lock-order risk).
  3. `Arc<Mutex<` count per crate: ratchet (shared with DES-04).
- Already covered, do not repeat: unbounded channels are banned in ASYNC-06; locks across `.await` in ASYNC-07.
- False positives: a type that wraps a lock and hands out a guard on purpose. Counter: allow list.
- Gaming: return `impl Deref<Target = T>`. Counter: also flag `pub fn` returning `impl Deref`.

### DES-12 Functional core: the core takes time and randomness as arguments

- Rule: See CODE-03 and CODE-21. Add: core crates do not read the clock, random sources or the environment; they receive them through a port or an argument.
- Sources: Bernhardt screencast [A]; Cockburn [V]; existing CODE-03.
- Machine check: extend `check:no-io` (QM-32) or add `clippy.toml` `disallowed_methods` entries for `std::time::Instant::now`, `std::time::SystemTime::now`, `std::env::var` and the random crate entry points. Start: 0 in pure crates.
- Unverified: whether QM-32 already covers clock and random (its row says "file, network or process paths" only); whether `clippy.toml` can differ per crate (so a workspace-wide ban would also hit adapters, which would then need `#[expect]`); the lint name for `Instant::now` through `disallowed_methods` works by path [V that the config takes full paths; not tested].
- Gaming: call the clock through a helper in another crate. Counter: QM-31 blocks edges from pure crates to I/O crates.

### DES-13 Data-oriented layout only with a benchmark

- Rule: A change to struct-of-arrays, arena or flat-vector layout needs a benchmark ID from `harness/perf.toml` showing the win. Otherwise use plain types.
- Sources: Acton CppCon 2014 [A; C++ talk, not Rust] https://isocpp.org/blog/2015/01/cppcon-2014-data-oriented-design-and-c-mike-acton. No Rust study found.
- Clippy [V]: `large_enum_variant` (perf; `enum-variant-size-threshold` default 200), `large_types_passed_by_value` (pedantic; `pass-by-value-size-limit` default 256), `trivially_copy_pass_by_ref` (pedantic), `vec_box` (complexity), `box_collection` (perf), `linkedlist` (pedantic), `result_large_err` (perf; `large-error-threshold` default 128). `clippy::all` includes the perf group [V: clippy README], so the perf ones run already. The pedantic ones run if nexo keeps pedantic on (code.md says it does).
- Machine check: the clippy lints above are the gate. The benchmark-ID requirement is [U] as a mechanism: no tool checks "this change needs a benchmark". A commit trailer check in the `commit-msg` hook could require `Bench: <id>` for diffs that touch listed hot modules. Proposal only.
- Gaming: raise the threshold in `clippy.toml` (protected file, see HAR); `Box` the variant.

### DES-14 Errors as values: add three lints and one syn check

- Rule: See CODE-15 to CODE-19. Add: no `Result<_, String>` or `Result<_, &str>` in public signatures; no `map_err(|_| ...)` that drops the cause; error types stay small.
- Sources: CODE-15; C-GOOD-ERR [V anchor exists in interoperability.md]; Effective Rust Item 4 (title only [V]).
- Clippy [V]: `map_err_ignore` (restriction), `result_large_err` (perf), `result_unit_err` (style), `panic_in_result_fn` (restriction; already in nexo), `infallible_try_from` (suspicious), `fallible_impl_from` (nursery).
- Machine check: deny `map_err_ignore`; own syn pass for `Result<_, String|&str|Box<dyn ..>>` in `pub fn` return types (start 0). `Box<dyn Error>` is already banned by `disallowed_types`.
- Gaming: `type R<T> = Result<T, String>` alias. Counter: flag the alias definition.

### DES-15 Lint levels live in Cargo.toml, not in source

- Rule: No crate-level `#![deny(warnings)]`, `#![warn(..)]`, `#![allow(..)]` in source. The workspace lint table sets levels. The gate sets `-D warnings` on the command line.
- Sources: patterns book anti-pattern `#![deny(warnings)]` [V] (`src/anti_patterns/deny-warnings.md`): a new compiler can add a warning and break the build; its alternative is `-D warnings` from the command line or naming the lints. nexo already uses the command line form (code.md: "Every clippy run uses -D warnings") and pins the toolchain, which limits the book's stated risk.
- Machine check: syn or grep over `#![...]` inner attributes naming `warnings`, plus `allow_attributes` and `allow_attributes_without_reason` (already deny in nexo). Start: 0.
- Gaming: `#[cfg_attr(..., deny(warnings))]`. Counter: scan `cfg_attr` payloads.

## 4. Rules only review can check, and why no measure exists

| Rule | Why no measure | Best proxy already listed |
| --- | --- | --- |
| Picking typestate versus state enum (DES-07) | Needs to know who knows the state, and how costly misuse is. Heuer's study is n=3 [A]. | DES-07 proxies, QM-11 |
| Whether a trait is the right seam (DES-06) | A count of impls says nothing about intent. A fake can be a dummy. | Impl count report |
| Strategy as closure or trait | Depends on future growth. | Single-method trait with at most 1 impl (inside DES-06) |
| Visitor or `match` | Depends on whether the variant set is open. | `wildcard_enum_match_arm` (CODE-07) |
| Actor or mutex (DES-11) | Depends on what the lock spans and on ordering needs. | `await_holding_lock`, guard-return check |
| Functional core stays pure of logic, shell stays thin | "Thin" has no agreed measure; Bernhardt reports the shell has few conditions [A], but no number. | `no-io` (QM-32), QM-31 layers |
| Data-oriented design pays off | Needs a profile on real data. | Benchmark gates (PERF), clippy size lints |
| A clone that remains is justified (DES-02) | A deep clone can be right; type information is needed to count only deep clones, which syn lacks. | Ratchet on count |
| Splitting a struct to avoid a borrow conflict (compose structs) | No detector for "borrow conflict avoided". | None |
| A pattern was chosen for the use case, not for fashion | Intent. | PR template line naming the use case (review) |
| Names of newtypes and states say something | Names are language. | CODE-25 review |

Per STD-03, any of these that review misses twice must become a check.

## 5. Tool facts (verified this session)

| Fact | Evidence | Label |
| --- | --- | --- |
| clippy `redundant_clone` is nursery; `clone_on_ref_ptr`, `rc_mutex`, `rc_buffer`, `mem_forget`, `let_underscore_must_use`, `wildcard_enum_match_arm`, `exhaustive_enums`, `partial_pub_fields`, `map_err_ignore`, `mutex_atomic`, `mutex_integer`, `impl_trait_in_params`, `same_name_method`, `panic_in_result_fn`, `pub_use` are restriction | `clippy_lints/src/**` declarations, rust-clippy commit a7c663e (2026-11-28), shallow clone read locally | [V]; **Review: not confirmed.** each name and group on the pinned toolchain (SP-14) |
| pedantic: `implicit_clone`, `assigning_clones`, `needless_pass_by_value`, `must_use_candidate`, `return_self_not_must_use`, `struct_excessive_bools`, `fn_params_excessive_bools`, `match_wildcard_for_single_variants`, `match_same_arms`, `enum_glob_use`, `large_types_passed_by_value`, `trivially_copy_pass_by_ref`, `linkedlist`, `ref_option`, `option_option`, `unused_self`, `struct_field_names`, `unnecessary_wraps`, `unused_async`, `too_many_lines` | same | [V] |
| complexity: `clone_on_copy`, `type_complexity`, `too_many_arguments`, `vec_box`, `extra_unused_type_parameters`, `implied_bounds_in_impls`, `borrow_deref_ref`; perf: `unnecessary_to_owned`, `redundant_allocation`, `large_enum_variant`, `box_collection`, `result_large_err`, `boxed_local`; style: `new_without_default`, `new_ret_no_self`, `result_unit_err`, `multiple_bound_locations`, `self_named_constructors`; suspicious: `await_holding_lock`, `arc_with_non_send_sync`, `rc_clone_in_vec_init`, `infallible_try_from`; correctness: `let_underscore_lock` (see the DES-10 mark on its scope); nursery: `trait_duplication_in_bounds`, `type_repetition_in_bounds`, `significant_drop_tightening`, `significant_drop_in_scrutinee`, `needless_pass_by_ref_mut`, `fallible_impl_from`, `redundant_pub_crate` | same | [V] |
| `string_to_string` is deprecated; `implicit_clone` replaces it | `clippy_lints/src/deprecated_lints.rs` line 39 | [V] |
| Config defaults: `max-trait-bounds` 3, `type-complexity-threshold` 250, `enum-variant-size-threshold` 200, `large-error-threshold` 128, `pass-by-value-size-limit` 256, `too-many-arguments-threshold` 7, `max-fn-params-bools` 3, `max-struct-bools` 3, `vec-box-size-threshold` 4096 | `book/src/lint_configuration.md` in the same clone | [V] |
| `clippy::all` is every lint on by default: correctness, suspicious, style, complexity, perf | rust-clippy README table | [V] |
| `disallowed-methods` takes fully qualified paths with optional `reason` | `book/src/lint_configuration.md` | [V] |
| No clippy lint exists for: `Deref` used as inheritance, `.clone()` to satisfy the borrow checker, `Rc<RefCell<_>>`, single-impl traits, stringly typed APIs | name search over 830 lint declarations (the review counted 842) | [V for the names searched]; a lint missing from my word lists is possible |
| `syn::visit` needs crate feature `visit`; the docs example uses `full` and `visit`; docs.rs showed syn 3.0.10 as latest | https://docs.rs/syn/latest/syn/visit/index.html | [V] (that `full` is required for function bodies is inferred from the example, not stated) |
| `proc_macro2::Span` line and column outside a proc macro needs feature `span-locations` | https://docs.rs/proc-macro2/latest/proc_macro2/struct.Span.html | [V] |
| rustdoc JSON (`--output-format json`) is experimental, tracking issue 76578 | https://doc.rust-lang.org/rustdoc/unstable-features.html | [V] |
| dylint runs custom lints from dynamic libraries through the `LateLintPass` trait; install is `cargo install cargo-dylint dylint-link`; the page does not say whether nightly is required | https://github.com/trailofbits/dylint | [V] for the description; nightly need [U] (nexo defers dylint for this reason) |
| ast-grep rules are YAML with `id`, `language`, `rule`; `pattern`, `kind`, `has`, `inside`, `not`; Rust listed in its catalog; CI exit code behaviour not confirmed | https://ast-grep.github.io/guide/rule-config.html | [V] for rule format; CI exit [U] |
| `bon` generates typestate builders so a missing required field fails to compile; supports `#[builder]` on functions | https://bon-rs.com/guide/overview | [V]; **Review: not confirmed.** |
| `#[must_use]` applies to struct, enum, union, function, trait; unused value triggers `unused_must_use` (warn by default) | https://doc.rust-lang.org/reference/attributes/diagnostics.html | [V] |
| serde `try_from`, `from`, `into` container attributes | https://serde.rs/container-attrs.html | [V] |
| Patterns book sections: Idioms, Design Patterns (Behavioural: Command, Interpreter, Newtype, RAII, Strategy, Visitor; Creational: Builder, Fold; Structural: Compose Structs, Prefer Small Crates, Contain unsafety in small modules, Avoid complex type bounds with custom traits), Anti-patterns (exactly three: Clone to satisfy the borrow checker, `#[deny(warnings)]`, Deref Polymorphism) | `src/SUMMARY.md`, clone dated 2026-09-21 of https://github.com/rust-unofficial/patterns | [V] |
| API Guidelines anchors C-NEWTYPE, C-CUSTOM-TYPE, C-BUILDER, C-DEREF, C-SMART-PTR, C-SEALED, C-STRUCT-PRIVATE, C-NEWTYPE-HIDE, C-GENERIC, C-OBJECT, C-VALIDATE, C-DTOR-FAIL, C-DTOR-BLOCK, C-GOOD-ERR exist | clone dated 2025-07-07 of https://github.com/rust-lang/api-guidelines (`src/*.md`) | [V] |
| Effective Rust items: 1 types, 2 behaviour, 4 errors, 6 newtype, 7 builders, 8 reference and pointer types, 11 Drop and RAII, 12 generics versus trait objects, 15 borrow checker, 17 shared-state parallelism, 18 don't panic, 29 Clippy | https://www.lurklurk.org/effective-rust/ (item pages named by topic slug, for example `generics.html`) | [V] |
| Rust for Rustaceans: its site lists no chapter titles; it names traits and bounds (Ch. 2), wrapper types and borrowed versus owned (Ch. 3), propagating errors (Ch. 4); typestate is not mentioned; erratum says `Deref` is for smart pointers only | https://rust-for-rustaceans.com/ | [V] for what the page says; the book itself was not read, so claims about its chapters are [U] |
| Typestate and newtype case study (3 backend components) | https://arxiv.org/abs/2607.02744 | [A] |
| Mining study of 18 projects, 87,726 changes, removing `clone()` is the most common borrow-checker fix | Shirzad and Lam PDF text, read locally | [V] |
| Functional core, imperative shell: only secondary summaries read | https://www.destroyallsoftware.com/screencasts/catalog/functional-core-imperative-shell | [A] |
| Ports and adapters: published 2005-09-04, intent statement | https://alistair.cockburn.us/hexagonal-architecture/ | [V] |
| Data-oriented design talk | https://isocpp.org/blog/2015/01/cppcon-2014-data-oriented-design-and-c-mike-acton | [A] (talk not watched) |

Two sources I looked at and rejected as evidence: Ferdowsi's "Usability of Advanced Type Systems" (https://arxiv.org/abs/2301.02308) covers ownership and lifetimes, not these patterns. Qin et al. PLDI 2020 and Zhu et al. ICSE 2022 are about memory and thread bugs and learning challenges; I read only search-result summaries, and nothing in them ranks the patterns here. Do not cite them for DES.

## 6. Open spikes and unverified items

1. DES-01 to DES-08, DES-10, DES-11, DES-14: false-positive counts are unknown until the checks run on the M1 code. Each needs a baseline report and an allow list before it gates. Propose one spike, "SQ-DES1: run the syn pass on two Rust workspaces and count hits per rule".
2. Whether syn can resolve renamed imports well enough for DES-01 and DES-04. Test: write the planted-fault cases (QM-101 style) with `use ... as`, alias and macro forms, and see which escape.
3. Whether `disallowed_methods` can ban `Clone::clone` or `Instant::now` per crate (DES-02, DES-12). Needs a throwaway workspace test.
4. Whether `check:no-io` already denies clock and random calls (DES-12).
5. Whether `typed-builder` gives compile-time required fields (DES-09). Only `bon` was verified (**Review: not confirmed.**).
6. Whether a commit trailer or hook can require a benchmark ID for layout changes (DES-13).
7. Heuer 2026 is a preprint with three components. Treat its claims as [A] only.
8. The `Rc<RefCell>` rate in real crates: no measuring study was found in one search.
9. No source ranks these patterns by defect or cost in Rust. All thresholds are start values with no evidence. **Review: not confirmed.** Every start value.

## 7. Proposed structure for the author

- New file `design.md`, prefix `DES`, one rule per block in README format.
- New step `patterns` (syn xtask), tier full, one pass over the workspace producing the measures above. Proposed new QM rows, to follow QM-141:

| Proposed QM | Measure | Start | Threshold |
| --- | --- | --- | --- |
| QM-142 | `impl Deref` or `DerefMut` outside the allow list (DES-01) | gate | 0 |
| QM-143 | Clone-family calls per crate (DES-02) | report, then ratchet | none, ratchet down |
| QM-144 | Stringly public parameters and fields (DES-03a); string `match` arms (DES-03b) | report then gate on (a) | 0; 3 arms |
| QM-145 | `Rc<RefCell<` and aliases (DES-04); `Arc<Mutex<` family per crate | gate; ratchet | 0; ratchet |
| QM-146 | Traits with 0 or 1 impl, outside the port list (DES-06) | report, then gate on new traits | none |
| QM-147 | Newtype checks 1 to 3 (DES-08) | gate after baseline | 0 |
| QM-148 | `Drop` checks (DES-10) | gate | 0 |
| QM-149 | Guard-returning public functions; multi-lock structs (DES-11) | gate; report | 0 |
| QM-150 | `Result<_, String>` in public signatures (DES-14) | gate | 0 |
| QM-151 | Crate-level lint attributes in source (DES-15) | gate | 0 |

- Clippy additions for the lint table, each to confirm by name on the pinned toolchain under SP-14: `clone_on_ref_ptr`, `map_err_ignore`, `mutex_atomic`, `mutex_integer`, `rc_buffer`, `let_underscore_lock` (already default; **Review: contradicted.** the clippy lint covers only `parking_lot` locks), `large_enum_variant` and `result_large_err` (already in `all`). Keep `significant_drop_tightening`, `trait_duplication_in_bounds` and `type_repetition_in_bounds` as report only: they are nursery.
- Counter-gaming pattern shared by all syn rules: scan aliases, `use ... as` renames, `cfg_attr` and test modules; keep the allow list in a protected file; require a planted-fault test in a second form (QM-101).
- Conflict to settle: API-07 bans `Deref` on newtypes. DES-01 allows guards and smart pointers. Write both so they agree.
- The patterns book anti-pattern `#![deny(warnings)]` agrees with nexo's current practice, so DES-15 only needs to make the source-level ban mechanical.

## Sources

The table in [section 5](#5-tool-facts-verified-this-session) and the source lines of each rule in section 3 give each source with its URL and label. The research read them on 2026-11-28. A source marked as a search summary, not fetched or not read was not read in full.
