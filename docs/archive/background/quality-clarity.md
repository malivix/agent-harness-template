# Clarity research for code.md

Background research from the nexo project, dated 2026-11-28; kept unchanged. Links to nexo files may not resolve.

Date: 2026-11-28
Recheck: 2027-05-28
Scope: names, bool shapes, negation, flat flow, parse at the edge, total functions, handled failures and exhaustive matches, with the clippy lints and own syn checks that measure them. It feeds [code.md](../../../template/docs/standards/code.md).
Status: research notes, **Proposed**. Every recommendation is Proposed. Only the owner accepts a rule.

1. Question: which clarity rules for Rust code can a clippy lint or an own syn check measure, and at what start value?
2. Class: Small choice. Section 7 lists 16 sources.
3. Criteria: a lint whose name, group and meaning the clippy master index lists; an own check that `syn` can run without name resolution; no repeat of a rule code.md holds.
4. Decision: changed CODE rules, a new CODE rule, lint table rows and their QM rows.
5. Out of scope: accuracy of a name, the level of abstraction and other review-only points (section 4).

Review marks. A second agent reviewed the draft built on this note on 2026-11-28, not this note. Its verification log gives two marks here. **Review: contradicted** means the review found the claim wrong at its source. Read the claim as [U], whatever label it shows. The review's corrected fact follows the mark. **Review: not confirmed** means the review left the claim open.

Rule IDs, QM numbers and spike names inside this note are its own working labels. They are not standards IDs. The standards assign their own IDs.

The review read the lint code at commit `a7c663e5` for several lints, and the group and doc for the rest. It did not open this note. It fetched none of the identifier studies, the negation studies, the Google guides or NASA Power of Ten.

## How to read this

Topic key: clarity. Target file: code.md (new section "Clarity", new CODE-xx IDs, numbers in quality-measures.md).
Date of research: 2026-11-28. All lint facts below come from the clippy master lint index, fetched 2026-11-28: https://rust-lang.github.io/rust-clippy/master/index.html and the config page https://raw.githubusercontent.com/rust-lang/rust-clippy/master/book/src/lint_configuration.md . "Verified" means the master index lists the name, group and meaning. It does not mean the pinned toolchain has it. SP-14 and SQ-30 still confirm names on the pinned toolchain.

## 1. What code.md already covers (not repeated)

- CODE-01/04 one job, QM-111 to QM-114 `_and_`, `_or_`, one public type per file.
- CODE-02/46 size, nesting, complexity (QM-10 to QM-16). QM-11 already sets bool params to 1 and bool struct fields to 2.
- CODE-05 meaning in types, CODE-06 state is one enum, CODE-07 wildcard_enum_match_arm.
- CODE-15/17/19 typed errors, no panic, handle once. Lint table has `unwrap_used`, `expect_used`, `panic`, `todo`, `unimplemented`, `panic_in_result_fn`, `let_underscore_must_use`, `missing_errors_doc`, `missing_panics_doc`, `pedantic`.
- CODE-25 names are words and CODE-26 one name per thing: both `review` only.
- CODE-35 public docs state what is returned on error: `check:rustdoc` planned.

## 2. Gaps and candidate rules

Each rule: source, machine check, start threshold, false positives, gaming, unverified items. IDs are proposals (CL-n), the author assigns CODE numbers.

### CL-1 Bool parameters: zero, not one

- Gap: CODE-05 says "never a bool", but QM-11 allows one bool parameter.
- Sources: Rust API Guidelines C-CUSTOM-TYPE, https://rust-lang.github.io/api-guidelines/type-safety.html . Google Rust guide, "Prefer enum over bool in APIs", https://google.github.io/styleguide/rustguide.html . Google C++ guide, function argument comments, https://google.github.io/styleguide/cppguide.html . **Review: not confirmed.** The Google guides.
- Check A (tool): `fn_params_excessive_bools` (pedantic, verified) with `max-fn-params-bools = 0`. The config page says 0 lints any function with a bool parameter (verified).
- Check B (own syn, new): bool or `Option<bool>` in any `fn` signature, including private and closure-typed `Fn(bool)`; plus a `true` or `false` literal as an argument of a call or method call to a workspace function. Syn has no name resolution, so match by name against workspace `fn` items. Start as report, then gate.
- Start threshold: 0 for A. B: 0 in signatures, report for call-site literals.
- False positives: trait impls that must match a std signature, builder setters named `with_*`. Allow list in `harness/architecture.toml`, each entry with a reason. Call-site literal check hits std methods that take bool: exclude calls not matching a workspace fn.
- Gaming: replace `bool` with a type alias or a one-field newtype that is really a bool. Counter: B also flags `type X = bool` and `struct X(bool)` outside an allow list. Review judges the rest.
- Also verified: `struct_excessive_bools` (pedantic) with `max-struct-bools` exists (QM-11 uses it).

### CL-2 Identifier length and word checks

- Gap: CODE-25 is `review` only.
- Sources: **Review: not confirmed.** The identifier studies. Hofmeister, Siegmund, Holt, SANER 2017: defect finding was about 20 percent faster with word names than with letters or abbreviations (search summary of https://www.se.cs.uni-saarland.de/publications/docs/HoSeHo17.pdf , abstract only, effect size unverified from the paper body). Schankin et al., ICPC 2018: about 14 percent faster with descriptive compound names, only for experienced developers, https://conf.researchr.org/details/icpc-2018/icpc-2018-Technical-Research/14/Descriptive-Compound-Identifier-Names-Improve-Source-Code-Comprehension . Hofmeister paper says length alone does not explain the effect, semantics matters. So a length rule is only a floor. TigerStyle, "Naming Things": no abbreviations (**Review: contradicted.** the review reports one exception, a primitive integer argument to a sort or matrix function), units last, https://github.com/tigerbeetle/tigerbeetle/blob/main/docs/TIGER_STYLE.md . Google C++ guide: descriptiveness scales with scope, https://google.github.io/styleguide/cppguide.html .
- Check A (tool): `min_ident_chars` (restriction, verified, "can be very noisy"). The review read the source: it checks every binding pattern, so closure parameters count. Config keys verified: `min-ident-chars-threshold` (default 1, names at or below it are linted), `allowed-idents-below-min-chars` (default list i, j, x, y, z, w, n, per the config page), `min-ident-chars-lint-trait-impl` (default false). Start: threshold 1, allow list `i` only (CODE-25 allows `i` as index and the short forms `id`, `io`, `url` and so on which are longer than 1). Threshold 2 would flag `id`, `io`, `ms`: do not use it.
- Check A2 (tool): `many_single_char_names` (pedantic, verified), key `single-char-binding-names-threshold` (default 4). Redundant once A is on.
- Check B (own syn): split every `fn`, `let`, field and parameter name on `_`. Each word must be in (English word list) union (the glossary of writing.md) union (allowed short forms of CODE-25). Measure: count of unknown words. Start: report. The English list is the open choice. `typos` (https://github.com/crate-ci/typos) has `_typos.toml` with `extend-words` and `extend-identifiers` (verified), but it finds misspellings, not abbreviations (page does not say; treat as unverified). So `typos` catches `recieve`, a custom word list catches `cfg`, `mgr`, `tmp`. Whether `typos` runs offline is unverified.
- Check C (own syn): banned vague words as whole names or last word: `data`, `info`, `tmp`, `temp`, `val`, `value`, `obj`, `item`, `thing`, `stuff`, `util`, `helper`, `manager`, `handler`, `process`, `handle`, `do`, `run` (verb alone). Start: report. List lives in quality-measures.md.
- False positives: `data` in a parser crate, `handle` as an OS handle, `item` in iterator code. Allow list per name with a reason.
- Gaming: rename `tmp` to `tmp_value`, or to a long meaningless word. Counter: C also flags names that end in a vague word. Whether a name is accurate stays review (see R-1).
- Unverified: threshold values. No evidence gives a number. Source says semantics matter more than length.

### CL-3 Names mark types: bool returns, units, getters

- Gap: CODE-25 says bool starts with `is_`, `has_` or `can_`, and the unit goes last. No check.
- Sources: Rust API Guidelines naming, C-GETTER (omit `get_`) and C-WORD-ORDER, https://rust-lang.github.io/api-guidelines/naming.html . TigerStyle units last.
- Check (own syn):
  1. A `fn` that returns `bool` has a name starting `is_`, `has_`, `can_`, `should_`, `contains`, `starts_with`, `ends_with`, `eq`, or listed std names. A `bool` field starts with the same set. Start: gate on new code, report on old.
  2. A `fn` whose name starts with `get_` and takes only `&self`: flag (C-GETTER).
  3. A parameter or field of a plain integer or float type whose name has a unit-bearing stem (`timeout`, `delay`, `interval`, `duration`, `ttl`, `size`, `len`, `age`, `deadline`) and no unit suffix (`_ms`, `_secs`, `_bytes`, `_count`): flag, and say "use `Duration` or add the unit". Better fix is a type (`Duration`, a byte-count newtype). Start: report.
- False positives: `len` of a collection, `size` as a count of items, a field that mirrors an external schema. Allow list.
- Gaming: add a wrong suffix, such as `timeout_ms` that holds seconds. Review only. Counter: types, not suffixes (CL-6).
- Unverified: none of this has a clippy lint. `disallowed_names` (style, verified) only bans a list of names, default `foo`, `baz`, `quux`.

### CL-4 Positive conditions

- Gap: no rule. TigerStyle has "state invariants positively".
- Sources: TigerStyle ("Negations are not easy!"). Evidence (**Review: not confirmed.** the negation studies): Baron et al., EASE 2024, 205 professionals, https://www.cse.huji.ac.il/~feit/papers/Negation24EASE.pdf . Springer EMSE 2026, 362 participants, AND with fewer negations reads better, https://link.springer.com/article/10.1007/s10664-026-10818-2 . Both seen as search summaries only. The EASE result is mixed: a negated OR was slightly slower, a negated AND showed no difference. Treat the evidence as weak and say so in the rule.
- Check A (tool): `if_not_else` (pedantic, verified: `!` or `!=` in an `if` with an `else`; **Review: contradicted.** the review read the code: it fires only when the whole condition is `!x` or `a != b`, and skips `!= 0`, `else if` and compound conditions), `nonminimal_bool` (pedantic, verified), `bool_comparison` (complexity, verified). All are in `pedantic` or `all` already, so the cost is zero. Confirm `if_not_else` is not in the table's allow list.
- Check B (own syn): count of `!` operators plus `!=` per condition expression (`if`, `while`, `match` guard). Start: report, limit 1 per condition. Also flag names whose words include `not`, `no`, `non`, `disable`, `without`, `never` for bool items (`is_not_ready`, `disable_cache`). Start: report.
- False positives: `!x.is_empty()`, `!matches!(..)`, guard clauses like `if !ok { return Err }` (this is the intended guard form). Exempt the condition of an `if` with no `else` whose body is `return`, `continue`, `break` or `?`-like exit.
- Gaming: wrap the negation in a helper `is_not_x()`. Counter: the name check in B.
- Unverified: whether a limit of 1 gives few false positives. Needs a run on two workspaces (new spike, same style as SQ-28).

### CL-5 Guard clauses and flat flow

- Gap: CODE-46 names early returns as the fix but nothing detects the opposite shape.
- Sources: **Review: not confirmed.** NASA Power of Ten and the Google guide. NASA Power of Ten, rule 1 note: the rule does not require a single point of return, since an early error return is often simpler, https://spinroot.com/gerard/pdf/P10.pdf (read from the PDF, page 2). Google Rust guide, "Prefer pattern matching over check-then-unwrap", https://google.github.io/styleguide/rustguide.html .
- Check A (tool, all verified on master): `redundant_else` (pedantic), `manual_let_else` (pedantic), `question_mark` (style), `needless_continue` (pedantic), `collapsible_if` (style), `collapsible_else_if` (pedantic), `single_match_else` (pedantic), `needless_return` (style), `let_and_return` (style). They are in `pedantic` or `all`. List them in the lint table so a later allow needs a reason.
- Check B (tool): `excessive_nesting` already in the table (QM-12).
- Check C (own syn): "arrow shape": a function whose body is one `if` or `match` that wraps more than 60 percent of its statements, with an `else` that returns or errors. Measure: share of statements inside the first-level block. Start: report. This is the usual agent pattern (CODE-46 mentions pyramids). Unverified: threshold, no data.
- Do not enable `option_if_let_else` (nursery, verified). It pushes `if let` into `map_or` chains. That conflicts with the Google guide ("Don't use iterator combinator chains when direct iteration is clearer") and with CODE-46, which bans moving branches into combinators. Also keep `needless_for_each` (pedantic, verified) on.
- False positives for C: a real two-way branch of equal weight.
- Gaming: split the arrow into a helper. That is fine if the helper hides work (CODE-04). Counter exists.

### CL-6 Parse, do not validate: shape checks

- Gap: CODE-05 says parse once at the edge, with `review` and one lint about bools.
- Sources: Alexis King, "Parse, don't validate", https://lexi-lambda.github.io/blog/2019/11/05/parse-don-t-validate/ (validation drops what it learned, parsing returns a more precise type, shotgun parsing is an antipattern). Rust API Guidelines C-NEWTYPE, https://rust-lang.github.io/api-guidelines/type-safety.html .
- Check A (own syn): a `fn` named `validate*`, `check*`, `verify*`, `ensure*` or `is_valid*`, that returns `bool` or `Result<(), E>`, outside an allow list. The fix text says "return the parsed type, for example `Result<Port, PortError>`". Start: gate on new code. Measure: count. This is exact and cheap. Syn only sees the written return type, so a type alias hiding `()` slips through (unverified, tests will show).
- Check B (own syn): a `pub` struct field, or `pub fn` parameter, whose name ends in `_id`, `_ms`, `_secs`, `_bytes`, `_path`, `_url`, `_email`, `_port`, `_count`, `_ratio`, `_percent` and whose type is a bare `String`, `&str`, `u8` to `u128`, `i8` to `i128`, `usize`, `f32` or `f64`. Flag: "give it its own type (C-NEWTYPE)". Start: report, ratchet per crate. Count goes in the scorecard.
- Check C (tool): `partial_pub_fields` (restriction, verified): all fields public or none. A validated type needs private fields so no one builds it without the check. Enable as deny for crates that define newtypes. Unverified: noise level.
- Check D (own syn): a type with a validating `TryFrom` or `new` that returns `Result` but with public fields, or that derives `Deserialize` with no `#[serde(try_from = "...")]`. Serde has `try_from` and `from` container attributes (verified, https://serde.rs/container-attrs.html). Without it, deserialization skips the check. Start: report. Detection by syn: type has `impl TryFrom<..> for T` or `fn new(..) -> Result<Self, ..>`, derives `Deserialize`, and has no `try_from` or `from` attribute.
- False positives for B: a field that mirrors an external schema inside an adapter. Allow list.
- Gaming: `pub struct Port(pub u16)`. Counter: D and C flag the public inner field. Review for the rest.

### CL-7 Illegal states unrepresentable

- Gap: CODE-06 is `review` only. `struct_excessive_bools` limits bool fields to 2 (QM-11).
- Sources: King (above), TigerStyle, Rust API Guidelines C-CUSTOM-TYPE.
- Check A (tool): `struct_excessive_bools`, already used. `option_option` (pedantic, verified): bans `Option<Option<_>>`, in `pedantic` already.
- Check B (own syn): a struct with two or more fields of type `bool` or `Option<_>` whose names share a stem or one name contains the other (`is_open`, `open_since`, `closed_at`). Measure: pairs per struct. Start: report. Also: a struct with one `bool` field and one `Option<_>` field. This catches "two flags that disagree" in the shapes agents write.
- Check C (own syn): `enum` with variants whose names are `None`, `Unknown`, `Other`, `Invalid`, `Default` alongside real variants. These often mean an illegal state was made legal. Start: report.
- False positives: real independent flags.
- Gaming: put the flags in a nested struct. Counter: the nested struct is a type the reader sees, and QM-11 counts the bools there.
- Review-only part: see R-2.

### CL-8 Total functions: close the panic gaps

- Gap: CODE-17 lists `unwrap`, `expect`, `panic!`, `todo!`, `unimplemented!`, `exit`. It leaves out `unreachable!`, array indexing outside marked crates, `.get(..).unwrap()`, integer division, and `assert!` outside tests.
- Sources: King (total functions). NASA Power of Ten rule 1 and rule 5: an assertion that fails must lead to an explicit recovery such as returning an error (PDF page 3). TigerStyle wants two assertions per function, which conflicts with CODE-17. **Review: contradicted.** The review reports that TigerStyle asks for an average of at least two assertions per function, not two in every function. See section 4, owner question.
- Check (tool, all verified on master, group restriction): `unreachable` (checks `unreachable!`), `get_unwrap`, `unwrap_in_result` (a `Result` function that contains `expect` or `unwrap`), `infinite_loop` (infinite loop in a function whose return type is not `!`; supports CODE-08 bounded loops), `missing_asserts_for_indexing`. Add `unreachable`, `get_unwrap`, `unwrap_in_result`, `infinite_loop` to the deny list outside tests. `unwrap_in_result` overlaps `panic_in_result_fn`, which is already there: add both only if SP-14 shows different hits (unverified).
- Also from pedantic (already on): `unnecessary_wraps` (private function that only returns `Ok` or `Some`, so it should be total). `result_unit_err` (style) and `missing_errors_doc`.
- Start threshold: 0 outside tests. `allow-unreachable-in-tests` style config: unverified whether such a key exists. The review read the source: only `panic!` reads `allow-panic-in-tests`, and `todo!` and `unimplemented!` have the same test cost as `unreachable!`. Check the config page before use.
- False positives: `unreachable!` after an exhaustive `loop` or a proven invariant. Use `#[expect(clippy::unreachable, reason = "...")]` per HAR-04.
- Gaming: replace `unreachable!()` with `std::process::abort()` or an infinite loop. Counter: `exit` is already denied; add `std::process::abort` to `disallowed_methods` (path unverified until SP-14). **Review: not confirmed.** The path. The clarity review said an unresolved path is an error unless `allow-invalid` is set. The data-structures review read the clippy source and found a plain warning, silent when the path's crate is not loaded.

### CL-9 Explicit handling of every failure path

- Gap: CODE-19 and CODE-17 are partial. No rule bans swallowing an error.
- Sources: TigerStyle "All errors must be handled", NASA Power of Ten rule 7 (check return values; from general knowledge of the paper, the PDF pages read here stop at rule 5, so rule 7 wording is unverified). Google C++ guide and Rust guide, "Reporting errors".
- Check A (tool, verified, restriction): `unused_result_ok` (calls to `Result::ok()` whose Option is unused; the review reports it suggests `let _ =`), `map_err_ignore` (`map_err(|_| ...)` drops the cause; **Review: contradicted.** the review reports it matches only a by-reference closure, so a `move |_|` closure escapes it), `let_underscore_untyped`, `let_underscore_must_use` (already in table). Add the first three as deny. `let_underscore_untyped` is noisy: start warn.
- Check B (own syn):
  1. Pattern `Err(_)` anywhere outside tests. The cause is dropped.
  2. `if let Ok(..) = expr { .. }` or `if let Some(..)` on a `Result` with no `else`. Syn cannot see the type, so match `Ok(` patterns only, which are always `Result`. **Review: contradicted.** The review reports that such a pattern never binds the error, so the condition matches every use, and it flags `while let Ok(msg) = rx.recv()`.
  3. `.ok()`, `.unwrap_or_default()`, `.unwrap_or(..)` on a `Result` chain statement. Syn cannot see types: report with a `disallowed_methods` entry for `Result::ok`, `Result::unwrap_or_default`, `Result::unwrap_or` on the clippy side, which resolves types. The paths are unverified until SP-14. **Review: not confirmed.**
- Start: 0 for A. 0 for B1 and B2. B3 report.
- False positives: a deliberate best-effort action, such as removing a temp file in cleanup. Use `#[expect(.., reason = "...")]`.
- Gaming: `let _unused = f();` binds the error. The review adds `.ok()?`, `drop(result)` and `_ = result;`, and reports that `let_underscore_must_use` checks only a plain `let _ =` on a `#[must_use]` type or call. Syn cannot see a `Result<T, ()>`. Counter: `let_underscore_untyped`, and flag any `let _`-prefixed binding of a `Result` (syn: names starting `_` that are never used: rustc `unused_variables` ignores them; unverified).

### CL-10 Every enum case handled: close the wildcard gaps

- Gap: CODE-07 uses `wildcard_enum_match_arm` only.
- Sources: Google Rust guide, "Don't omit patterns on `non_exhaustive` enums when matching" (list every variant; a wildcard only for variants you do not care about), https://google.github.io/styleguide/rustguide.html . Clippy index (verified).
- Check A (tool, verified): `wildcard_enum_match_arm` (restriction, "using `_`"), `match_wildcard_for_single_variants` (pedantic), `wildcard_in_or_patterns` (complexity), `rest_pat_in_fully_bound_structs` (restriction: needless `..` when all fields are written; **Review: contradicted.** the review reports it checks structs and unions only, not enum variants), `enum_glob_use` and `wildcard_imports` (pedantic), `ignored_unit_patterns` (pedantic), `unneeded_field_pattern` (restriction). The last two are not in the table. Add `rest_pat_in_fully_bound_structs`.
- The review adds that a wildcard covering one variant fires `match_wildcard_for_single_variants`, not `wildcard_enum_match_arm`.
- Check B (own syn): a catch-all binding arm (`other => ..`, `_other =>`, `_ if cond =>`) in a `match` whose other arms are paths of an enum. Whether `wildcard_enum_match_arm` also catches the binding form is not stated on the index page: unverified. Test on a fixture in SP-14. If clippy misses it, own syn closes the gap.
- Check C (own syn): in a `match` on a workspace enum, `..` inside a struct-like variant pattern (`Event::Moved { .. }`) hides new fields. Start: report. Many are fine. Evidence for harm: none, rule is TigerStyle-style judgment.
- Interaction (verified on https://mutants.rs/mutants.html ): cargo-mutants deletes match arms only in matches that have a wildcard pattern, and replaces guards by `true` and `false`. A workspace with no wildcard gets fewer arm mutants. QM-49/QM-50 therefore do not test arms of exhaustive matches by deletion. Operator and return-value mutants still apply. Note this in the mutant rule so nobody reads a pass as "arms are tested".
- False positives: a match on `Option`, `Result`, or a foreign enum where `_` is right (CODE-07 says workspace enum). Clippy lint fires on any enum, so the allow list or `#[expect]` is needed for std and foreign enums.
- Gaming: write each of 40 variants with the same body. Fine, that is the intent. Or add `Unknown` variant plus wildcard (see CL-7 C).

### CL-11 `# Errors` section content (missing_errors_doc follow-up)

- Gap: `missing_errors_doc` is in the table (pedantic, verified: public function returning `Result` with no `# Errors` section). Gaps: it checks presence only, private items are skipped, empty or copy-paste text passes.
- Source: clippy index for `missing_errors_doc` (verified: results whose error type is never or an empty enum are ignored). Config `check-private-items` (verified: default false, also affects `missing_panics_doc`).
- Check A (tool): make `missing_errors_doc` and `missing_panics_doc` deny, not warn, so the `-D warnings` run fails on both already. Set `check-private-items = true` for crates marked `core = true` (the core carries decisions, so internal docs help). Unverified: noise level on private items. Start warn-as-fail only for pub, report for private.
- Check B (own syn): the `# Errors` section of a `pub fn` returning `Result<_, E>` where `E` is a workspace enum must (1) hold at least one line with a backticked name, (2) every backticked name that looks like a variant (`E::Name` or bare `Name`) exists in `E`, (3) the section is not identical to the section of another function in the same module. Start: gate on (1) and (2), report on (3). Syn can read doc attributes (`#[doc = ".."]`) as plain text.
- Gaming: list every variant in every function. Counter: (3) plus review. A stricter rule (every variant the function can return) needs control flow analysis: no measure, see R-3.
- Unverified: whether syn gives a stable view of `///` blocks across rustfmt styles. It does: doc comments parse as `#[doc]` attributes (general syn knowledge, not checked here).

### CL-12 Error-path test per error variant

- Gap: TEST rules and CODE-33 cover mutants, not per variant tests.
- Idea: every variant of a workspace error enum has a test that produces it.
- Check A (own syn, cheap): collect enums with `#[derive(thiserror::Error)]` or `Error` in the derive list. For each variant `E::V`, scan `#[test]` functions and `tests/` for a path expression `E::V` or `matches!(.., E::V ..)` or an `assert_matches`. Measure: variants with no mention in any test over all variants. Start: report. Then gate on new variants in core crates.
- Check B (tool): cargo-mutants with `error_values` (verified, https://mutants.rs/error-values.html; **Review: not confirmed.** the exact key, see below): it makes a `Result` function return a configured `Err` and shows when no test fails. This detects untested error paths at function level, not variant level. Config key `error_values` in `.cargo/mutants.toml`. **Review: not confirmed.** The review found that the key spelling differs between the page's prose and its example, so the exact key is open. The value is a Rust expression without the `Err` wrapper. With several error types the tool tries each value (page text). By default no error mutants are made (verified).
- Check C (tool, unverified): line coverage of the construct sites of each variant. Take the line of each `E::V { .. }` expression in non-test code, and require that coverage data (cargo-llvm-cov JSON) shows it executed. Not verified here: JSON field names, region versus line granularity. rustc docs list region coverage (verified, https://doc.rust-lang.org/rustc/instrument-coverage.html ); branch coverage is not stated there. A spike is needed.
- False positives for A: the variant is built in a helper that tests call. The scan finds only direct paths. Allow `Covered-by: path::to::test` listed in a manifest? No: simpler to accept A as a floor.
- Gaming for A: mention `E::V` in a test with no assertion. Counter: QM-42 flags a test with no assert (already exists per QM-110 text), and B and C do the real check. Review the rest.

### CL-13 Hidden control flow

- Sources: Rust API Guidelines C-DEREF ("only smart pointers implement Deref"), C-OVERLOAD (unsurprising operators), https://rust-lang.github.io/api-guidelines/predictability.html (seen via fetch). NASA Power of Ten rule 1 and rule 8 (simple control flow, limited preprocessor). TigerStyle "very simple, explicit control flow". CODE-45 already limits macros.
- Check A (own syn): `impl Deref` or `DerefMut` for a type that is not on a smart-pointer allow list. `impl` of an operator trait (`Add`, `Sub`, `Mul`, `Div`, `Neg`, `Index`, `IndexMut`, `Not`, `Shl`, ...) for a type that is not a numeric newtype on the allow list. `impl Drop` whose body contains a call: report, since cleanup that can fail hides control flow. Start: gate for `Deref` and report for the rest. Allow list in `harness/architecture.toml`.
- Check B (tool, verified): `empty_drop`, `mem_forget` (not fetched here, name unverified), `multiple_inherent_impl` (restriction, verified: splits behavior across impl blocks), `same_name_method` (restriction, verified: a type with an inherent method and a trait method of the same name). Add `same_name_method` as deny: it is exactly a hidden dispatch surprise. `multiple_inherent_impl` as warn: useful but conflicts with `cfg` splitting.
- Check C (own syn): closure-valued parameters called inside loops with captured `&mut` state, callbacks stored in structs: no sound syntactic check. Review.
- False positives: A: wrapper newtypes for ports. `Drop` used for guards. Allow list.
- Gaming: put behavior in `Index` under a different trait. Allow list is protected; review the entries.

### CL-14 Shadowing and scope

- Sources: NASA Power of Ten rule 6 (smallest scope, listed in my fetch from general knowledge: unverified wording), TigerStyle "smallest possible scope". **Review: not confirmed.**
- Check (tool, verified, restriction): `shadow_unrelated` (a new binding that shadows an unrelated one): enable as deny. Idiomatic `let x = x.parse()?` is `shadow_reuse`, which the index says is idiomatic: leave it off. `shadow_same` off. The review adds that a `match` arm binding counts, with the scrutinee as its value.
- Start threshold: 0 for `shadow_unrelated`. False positives: low by design (the index says it can hide mistakes). Gaming: rename. Fine.
- Also verified: `items_after_statements` (pedantic), already on via pedantic.

### CL-15 Abstraction level and function shape proxies (report only)

- Source: Ousterhout, "A Philosophy of Software Design": deep modules, small interface and much hidden work. Disagreement with Clean Code on very short methods, https://github.com/johnousterhout/aposd-vs-clean-code (fetched, only the first 100,000 characters were read). Ousterhout argues tiny methods cause shallow, entangled code. This matches CODE-04.
- Check (own syn, report only): per function, count of statements that call a workspace function over count of statements that use raw operators, indexing, bit ops or `as` casts, in the same body. A function that mixes high count of both is mixing levels. Unverified: no study, no threshold. Do not gate. See R-1.
- Another proxy, already in QM: Halstead-style token count (QM-18, as named in the code.md macro text). Not repeated.

### CL-16 Magic numbers

- Sources: Rust has no standard rule. Clippy: `default_numeric_fallback` (restriction, verified) is about type inference, not magic numbers. Whether clippy has a magic number lint: not found in the index search done here, so "none known".
- Check (own syn): a numeric literal other than 0, 1, 2, -1 outside `const`, `static`, enum discriminants, test code and attribute arguments. Measure: count per crate. Start: report, then ratchet. This supports CODE-08 "bounded everything" (named limits).
- False positives: formatting widths, array sizes in types, `1000` for ms to s. Allow `const`-free literals inside a `const fn` that is itself a named conversion.
- Gaming: `const N: usize = 7;` with a bad name. Counter: CL-2 name checks, review.

## 3. What to add to the lint table (all verified on clippy master; SP-14 still confirms on the pinned toolchain)

| Lint | Group (master) | Level proposed | Rule |
| --- | --- | --- | --- |
| `fn_params_excessive_bools` with `max-fn-params-bools = 0` | pedantic | deny | CL-1 |
| `min_ident_chars` | restriction | deny, allow list `i` | CL-2 |
| `if_not_else` | pedantic | deny (in pedantic already). See the CL-4 mark on its scope. | CL-4 |
| `redundant_else`, `manual_let_else`, `needless_continue`, `collapsible_else_if`, `single_match_else` | pedantic | warn (in pedantic already) | CL-5 |
| `partial_pub_fields` | restriction | deny in newtype crates | CL-6 |
| `unreachable`, `get_unwrap`, `unwrap_in_result`, `infinite_loop` | restriction | deny outside tests | CL-8 |
| `unused_result_ok`, `map_err_ignore` | restriction | deny. See the CL-9 mark on the `move` closure gap. | CL-9 |
| `let_underscore_untyped` | restriction | warn | CL-9 |
| `rest_pat_in_fully_bound_structs`, `unneeded_field_pattern` | restriction | deny. See the CL-10 mark: structs and unions only. | CL-10 |
| `same_name_method` | restriction | deny | CL-13 |
| `shadow_unrelated` | restriction | deny | CL-14 |
| `needless_for_each` | pedantic | warn (in pedantic already) | CL-5 |

Names I looked up and rejected or did not verify:
- `cognitive_complexity` is restriction on master and its doc says it does not measure what its name says. The table already keeps it off.
- `option_if_let_else` (nursery): do not enable, see CL-5.
- `exhaustive_enums` and `exhaustive_structs` (restriction, verified): do not enable, they force `#[non_exhaustive]` on all exported enums and conflict with CODE-07 and CODE-15.
- `module_name_repetitions` is restriction on master, not pedantic. Leave off.
- `pub_enum_variant_names` is deprecated (verified): never list it. `match_on_vec_items` is deprecated (verified): never list it.
- rustc `non_exhaustive_omitted_patterns` is still behind a feature gate (unstable book, tracking issue rust-lang/rust 89554, search result only, status after March 2026 unverified). Do not use on stable.
- `mem_forget`, `large_stack_frames`, `unreachable_pub` as clippy lints: `unreachable_pub` is a rustc lint (it was not found in the clippy index, consistent with the table, which lists it as rust hygiene).

## 4. Rules only review can check (and why no measure exists)

- R-1 One level of abstraction per function. No syntactic definition of "level". The proxy CL-15 has no study behind it. Evidence for the value is Clean Code (Martin) versus Ousterhout, who disagree on method length (https://github.com/johnousterhout/aposd-vs-clean-code ). Review reads the function against its name.
- R-2 Names say what a thing means (accurate, not just long). Hofmeister: semantics matter, not length. A machine can check shape and vocabulary (CL-2, CL-3), not truth.
- R-3 Docs that list the errors a function can return are complete. Needs flow analysis over callees. CL-11 checks form only.
- R-4 A boolean is not hiding a mode. A bool field can be a real independent flag. CL-7 flags pairs only.
- R-5 Whether a type is a real new meaning or a cosmetic wrapper (CL-6 gaming).
- R-6 A comment or name that says "why" (CODE-34 exists, review only).
- R-7 Whether a split hides real work (CODE-04). QM-111 to QM-114 are proxies.
- R-8 Hidden control flow in closures and callbacks (CL-13 C).

## 5. Owner questions this research raises

1. TigerStyle and NASA rule 5 want about two assertions per function (TigerStyle asks for an average). CODE-17 bans panics. The two conflict. Rust option: assertions return a typed error, and `debug_assert!` stays allowed. **Review: not confirmed.** That `debug_assert!` passes every listed lint. No listed lint flags `assert!` outside a `Result` function. NASA says a failed assertion needs an explicit recovery (PDF page 3). Decide whether to adopt an assertion density measure. This note does not propose one.
2. Is `unreachable!()` a banned crash path like `panic!()`?
3. Does the bool parameter limit drop from 1 to 0 (CL-1)?

## 6. Machine checks found (summary list)

Tool checks (clippy, names verified on master): `fn_params_excessive_bools` (max 0), `struct_excessive_bools`, `min_ident_chars`, `many_single_char_names`, `if_not_else`, `nonminimal_bool`, `bool_comparison`, `redundant_else`, `manual_let_else`, `needless_continue`, `collapsible_if`, `collapsible_else_if`, `single_match_else`, `question_mark`, `needless_for_each`, `partial_pub_fields`, `option_option`, `unnecessary_wraps`, `unreachable`, `get_unwrap`, `unwrap_in_result`, `infinite_loop`, `unused_result_ok`, `map_err_ignore`, `let_underscore_untyped`, `rest_pat_in_fully_bound_structs`, `unneeded_field_pattern`, `match_wildcard_for_single_variants`, `wildcard_in_or_patterns`, `same_name_method`, `multiple_inherent_impl`, `shadow_unrelated`, `missing_errors_doc` and `missing_panics_doc` with `check-private-items`. Config keys verified: `max-fn-params-bools`, `max-struct-bools`, `min-ident-chars-threshold`, `allowed-idents-below-min-chars`, `single-char-binding-names-threshold`, `check-private-items`. Other tools: cargo-mutants `error_values` (verified; **Review: not confirmed.** the exact key), `typos` (misspellings only, offline use unverified), cargo-llvm-cov for variant coverage (unverified).

Own syn checks (new, one `clarity` xtask step, sharing the `single-purpose` walker): bool in signatures and bool literal call arguments (CL-1); word dictionary, vague-name list (CL-2); bool-return names, `get_` prefix, unit stems (CL-3); negation count per condition and negated names (CL-4); arrow-shape ratio (CL-5); `validate`/`check` returning bool or `Result<(), _>`, primitive-typed `_id`/`_ms`/`_url` fields, validating type with public fields or `Deserialize` without `try_from` (CL-6); correlated bool/Option fields, `Unknown`/`Other` variants (CL-7); `Err(_)`, `if let Ok` with no `else`, catch-all binding arms, `..` in variant patterns (CL-9, CL-10); `# Errors` section form (CL-11); error variant with no test mention (CL-12); `Deref`, operator, `Drop` impls outside allow list (CL-13); magic number count (CL-15, CL-16 above).

Verified syn facts: `syn::visit` needs the `visit` feature, and item visitors need `full` (docs.rs page for syn::visit, which showed version 3.0.10 on fetch: that version number looks odd and is unverified).

## 6a. Unverified list

Effect sizes of the identifier and negation studies (abstract level only). **Review: not confirmed.** Every item in this list, and the false-hit rate of every own check. NASA rules 6 and 7 wording (PDF pages read stopped at rule 5). Whether clippy `wildcard_enum_match_arm` flags binding catch-alls. Whether `disallowed_methods` paths for `Result::ok` and similar resolve. Noise of `min_ident_chars`, `partial_pub_fields`, `shadow_unrelated`, `let_underscore_untyped` on a real workspace. Line versus region coverage JSON for CL-12 C. Whether `typos` runs offline. Existence of an `allow-unreachable-in-tests` key. All proposed thresholds, since no study gives numbers. A spike like SQ-28 should measure false positives per 1,000 functions for every own syn check before any gate.

## 7. Sources used

- Clippy lint index: https://rust-lang.github.io/rust-clippy/master/index.html
- Clippy config: https://raw.githubusercontent.com/rust-lang/rust-clippy/master/book/src/lint_configuration.md
- TigerStyle: https://github.com/tigerbeetle/tigerbeetle/blob/main/docs/TIGER_STYLE.md
- Rust API Guidelines: https://rust-lang.github.io/api-guidelines/type-safety.html , /naming.html , /predictability.html
- Google Rust guide: https://google.github.io/styleguide/rustguide.html ; Google C++ guide: https://google.github.io/styleguide/cppguide.html
- NASA Power of Ten (Holzmann): https://spinroot.com/gerard/pdf/P10.pdf
- Parse, don't validate: https://lexi-lambda.github.io/blog/2019/11/05/parse-don-t-validate/
- Ousterhout vs Martin: https://github.com/johnousterhout/aposd-vs-clean-code
- Identifier studies: https://www.se.cs.uni-saarland.de/publications/docs/HoSeHo17.pdf , https://conf.researchr.org/details/icpc-2018/icpc-2018-Technical-Research/14/Descriptive-Compound-Identifier-Names-Improve-Source-Code-Comprehension
- Cognitive complexity validation (Muñoz Barón, Wyrich, Wagner, ESEM 2020): https://arxiv.org/abs/2007.12520 (correlates with comprehension time and ratings, mixed on correctness)
- Negation studies: https://www.cse.huji.ac.il/~feit/papers/Negation24EASE.pdf , https://link.springer.com/article/10.1007/s10664-026-10818-2
- cargo-mutants: https://mutants.rs/mutants.html , https://mutants.rs/error-values.html
- rustc coverage: https://doc.rust-lang.org/rustc/instrument-coverage.html
- serde container attributes: https://serde.rs/container-attrs.html
- syn visit: https://docs.rs/syn/latest/syn/visit/index.html
- typos: https://github.com/crate-ci/typos
- Not fetched, cited from the task list only: "A Philosophy of Software Design", "Clean Code", "The Art of Readable Code". No claim above depends on their text except through the Ousterhout and Martin debate page.

## Sources

The list in [section 7](#7-sources-used) gives each source with its URL. The research read them on 2026-11-28. A source marked as a search summary, not fetched or not read was not read in full.
