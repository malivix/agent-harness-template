# Research notes: useful tests versus slop (topic key: tests)

Background research from the nexo project, dated 2026-11-28; kept unchanged. Links to nexo files may not resolve.

Date: 2026-11-28
Recheck: 2027-05-28
Scope: which machine checks tell a test that guards behavior from a slop test, with cargo-mutants, nextest, clippy and own syn checks. It feeds [testing.md](../../../template/docs/standards/testing.md) and its QM rows.
Status: research notes, **Proposed**. Every recommendation is Proposed. Only the owner accepts a rule.

1. Question: which measures show that a test can fail for a production reason, and which of them can gate?
2. Class: New layer. The source status table in section 10 lists 32 sources.
3. Criteria: a primary source read this session or a lab run; a measure with a start value, false positives and gaming; outcome measures before smell counts.
4. Decision: changed TEST rules, a new TEST rule and their QM rows and spikes.
5. Out of scope: the rules testing.md and quality-measures.md already hold (section 1 lists them).

Review marks. A second agent reviewed the draft built on this note on 2026-11-28, not this note. Its verification log gives two marks here. **Review: contradicted** means the review found the claim wrong at its source. Read the claim as [U], whatever label it shows. The review's corrected fact follows the mark. **Review: not confirmed** means the review left the claim open.

Rule IDs, QM numbers and spike names inside this note are its own working labels. They are not standards IDs. The standards assign their own IDs.

Blanket mark from the review: **Review: not confirmed.** every study count in this note. The figures in sections 3 to 6 keep their labels, and none of them is confirmed.

Lands in: testing.md (rules) and quality-measures.md (QM rows).
Date of work: 2026-11-28. Nothing in the repository was changed.

## 0. How to read this file

- "Verified (page)" means I read the page text in this session. "Unverified (search summary only)" means I saw only a search result summary, not the paper or its abstract page. A study number with that label is not a verified fact. "Verified (lab)" means I ran the tool in a scratch crate that the repository does not keep, with cargo-mutants 27.0.0, cargo-nextest 0.9.92, clippy 0.1.97. "Unverified" means I could not check it.
- Thresholds called "start value" are my proposals with no source. Treat them as spike inputs, not facts.
- Local lab versions differ from the newest docs. cargo-mutants news lists 27.1.0 released 2026-06-02 (verified page). Re-run the lab on the pinned toolchain before adopting any parsing step.

## 1. What testing.md and quality-measures.md already hold (not repeated)

TEST-01 to TEST-15 and QM-38 to QM-59 already cover: literal oracles (review). Assert counts and the zero-assert ratchet (QM-42). Test weakening and test-aware production code (QM-40, QM-41). Snapshots, flakiness, quarantine and time limits. Diff-only mutants (QM-49), mutation score as a report (QM-50) and the pseudo-tested report (QM-51). Coverage as a gap finder (QM-52, QM-53). Property and fuzz presence (QM-55 to QM-57). CLI cases, loom and the keep-or-delete table.

## 2. Gaps in the existing standard that I verified in the lab

| # | Gap | Evidence | Where it hurts |
| --- | --- | --- | --- |
| G1 | `clippy::eq_op` does not catch self-equal asserts inside tests. | Lab: `let x = add(1,1); assert_eq!(x, x);` and `assert!(x == x)` gave no warning inside a `#[test]` fn. The same two lines in a plain fn (control) gave "identical args used in this `assert_eq!` macro call" and "equal expressions as operands to `==`". So the lint skips test fns. The review adds that `eq_op` is in the `correctness` group, and that `is_in_test_function` matches only registered test functions, so `#[cfg(test)]` helpers are still linted. | TEST-02 lists `eq_op` as its check. It does not cover tests. Own syn check needed (C3). |
| G2 | `assertions_on_result_states` is a restriction lint, off by default. It fired on `assert!(r().is_ok())` and on a bound `res.is_ok()` when the error type was `String`. It did not fire when the error type was `()`. The review adds the `Debug` condition from `type_suitable_to_unwrap`. | Lab, clippy 0.1.97, two runs. Group and default level from the lint index (verified page, partial). | The rule bans bare `is_ok()`, but the lint must be enabled in the workspace lint table, and it misses some error types. Do not rely on it alone (C7). |
| G3 | CODE-29 "never mock the workspace's own code" is `review` only. | code.md line 349 area. | A machine check exists (C6). |
| G4 | CODE-28 "a new test fails first" is checked by a trailer only. | code.md CODE-28. A trailer states a claim. It proves nothing. | A replay check exists (C9). |
| G5 | A test-only diff selects no mutants. | Lab: `cargo mutants -D test_only.diff` printed "No mutants to filter". Docs say the same (https://mutants.rs/in-diff.html, verified page). | The weak-test PR is the one that most needs mutation. QM-49 already notes this and waits for SQ-04. Flags to use are confirmed to exist in help (C10). |
| G6 | cargo-mutants gives no per-test result. | Docs list only per-mutant outcomes (https://mutants.rs/mutants-out.html, verified page). Lab shows a workaround (C1). | "A test that no mutant can fail" has no tool today. We build it from logs. |

## 3. Candidate machine rules

Each entry: claim, source, machine check, measure, start value, false positives, gaming, unverified.

### C1 Never-killer tests (tests that no mutant can fail)

- Claim: a test that fails on no mutant of the code it should check is a test with no proven strength. This is the closest machine check for "assert only on values built in the test", "tautological", and "tests of getters and derives".
- Sources: cargo-mutants outputs https://mutants.rs/mutants-out.html and nextest fail-fast flags https://nexte.st/docs/running/ (both verified page). The idea of mutation as the strength measure: Petrovic et al. https://arxiv.org/abs/2103.07189 (verified page: almost 15 million mutants studied; developers who use mutation testing write more tests; mutants are coupled with real faults).
- Machine check (verified lab):
  1. Full run, not diff: `cargo mutants --test-tool nextest --cargo-test-arg=--no-fail-fast` (nextest stops at the first failure by default, so `--no-fail-fast` is needed to see every failing test per mutant). The review adds that nextest routes its arguments through the cargo options and prefers fail-fast, and that running tests finish. **Review: not confirmed.** The cost of `--no-fail-fast` mutant runs.
  2. **Review: contradicted.** The review reports that the docs say `logs/`, while the lab folder was `log/`. Each log in `mutants.out/log/*.log` then names every failing test in `FAIL [ time] <crate> <test>` lines. Each name appears twice, once in the run and once in the summary, so dedupe. In the lab, three of six tests never appeared in any FAIL line: a self-built value test, a no-assert test and an `is_ok()` test.
  3. Never-killers = (`cargo nextest list` test names) minus (union of FAIL names over mutants whose `outcomes.json` summary is `CaughtMutant`).
  4. `outcomes.json` summary values seen in lab: `CaughtMutant`, `MissedMutant`, `Success` (baseline).
- Measure: never-killer tests divided by all tests, per crate. Also the list.
- Start value: report on the weekly full run, per-crate ratchet downward. Gate later: zero never-killers among tests added since the merge base, judged at the weekly run, with a reasoned allow entry per test (same style as TEST-12 skips).
- False positives: tests of error paths that have no mutable operator; tests of code where all mutants are unviable; tests killed only by timeouts; doctests (nextest does not run them, verified page https://mutants.rs/nextest.html); tests of code outside `core` crates that are skipped by config.
- Gaming: write a change-detector test that fails on any change. It kills many mutants and is still slop. Pair with C6 and C7. Add `#[mutants::skip]` to hide code. Counter: QM-30 counts skips, config is protected.
- Unverified: the log line format is not documented as stable. **Review: not confirmed.** The stability of the `outcomes.json` fields and the `FAIL` line format, and `cargo nextest list --message-format libtest-json`. Cost with `--no-fail-fast` on async crates. Whether the same trick works with `cargo test` output. Parsing `--message-format libtest-json` is an option (flag exists, marked experimental on the nextest page) but I did not run it.
- Lands in: QM row (new, next to QM-51) and a TEST rule near TEST-12. Extends SQ-04.

### C2 Pseudo-tested functions with the exact recipe

- Claim: a function that tests execute but whose whole-body replacement no test notices is pseudo-tested. This was shown on real projects.
- Sources: Niedermayr, Juergens, Wagner, https://arxiv.org/abs/1611.07163 (verified page; the review labels it [A], abstract only): the pseudo-tested ratio to covered methods is acceptable for unit tests but not for system tests. The range of 6 to 53 percent comes from a search summary and is unverified. Vera-Perez et al., https://arxiv.org/abs/1807.05030 (verified page), is the study by the Descartes authors. Its abstract does not name Descartes, so the tool name is unverified. It reports pseudo-tested methods in all subjects, on 28K+ methods, and a manual study of 101 of them that developers would often not fix.
- Machine check (verified lab for the data path): in `outcomes.json`, group entries by `scenario.Mutant.function.function_name` and `file`. Pseudo-tested = the function has at least one `genre == "FnValue"` mutant, and every `FnValue` mutant has summary `MissedMutant`. In the lab, `label()` was run by a test and both its body mutants were missed.
- Needed addition: the function must be covered by some test, or the finding is only "untested". Join with cargo-llvm-cov function coverage (QM-53 data). Without the join, QM-51 mixes the two.
- Measure: pseudo-tested functions per crate; share of covered functions.
- Start value: report. Gate from M1 on new or changed pseudo-tested functions in core crates. QM-49 already gates missed mutants on changed lines, and a pseudo-tested function in the diff is a subset of that.
- False positives: functions whose result is logged only; hot-path wrappers where `Default` is valid; equivalent mutants.
- Gaming: skip attributes, or an assert on a field that the body-replacement keeps equal. Counter: QM-30.
- Unverified: whether the `outcomes.json` field names stay stable between versions. `cargo mutants --emit-schema` lists only a `config` value in v27.0.0 (lab), so it gives no schema for `outcomes.json`. Pin the cargo-mutants version and test the parser in CI instead.
- Lands in: QM-51 (sharpen the measure text).

### C3 Self-built oracle (own syn check)

- Claim: an assert whose operands come only from the test itself cannot fail for a production reason.
- Sources: Konstantinou et al. https://arxiv.org/abs/2410.21136 (verified page; the review labels it [A], abstract only, and adds that it covers 24 Java repositories): LLM test generation mostly captures actual program behavior. Mathews and Nagappan https://arxiv.org/abs/2412.14137 (verified page): generator oracles are designed to pass and can validate bugs. Lab for G1.
- Machine check, syn, no type resolution:
  1. For each `#[test]` fn, compute a "production-tainted" set of bindings.
     A binding is tainted when its initializer holds a call or path that starts with `crate`, `self`, `super` or a workspace member name from `cargo metadata`.
     A method call on a tainted receiver also taints it.
  2. Follow helpers defined in the same file one level.
  3. An assert is "self-built" when no operand holds a tainted binding or a direct production call. Also flag identical operands (`assert_eq!(x, x)`), which clippy misses (G1).
  4. A test is flagged when all its asserts are self-built or it has none.
- Measure: flagged tests, count and share.
- Start value: 0 new; zero-assert ratchet already exists in QM-42, so reuse that ratchet file.
- False positives: tests of std behavior wrapped in the crate; builder tests where the call path is a trait method from another crate that the workspace wraps; macros that expand to production calls; tests whose only call goes through a helper in `tests/common`. Allow list by reasoned entry.
- Gaming: pass the value through an identity helper defined in the test, or `clone()` it. Counter: step 2 treats a test-local helper as untainted unless it calls workspace code. Run C1 on the same test as a second line.
- Unverified: false positive rate. Needs SQ-03 style seeded cheats plus a real-code sample.
- Lands in: QM-42 (new smell rule) and TEST-02 (fix the Checked by line, since `eq_op` does not cover tests).

### C4 Computed oracle, the test mirrors the implementation

- Claim: if the expected side of an assert is computed with the same operator or function as the code, the test repeats the code. Example in lab: `assert_eq!(add(7, 8), 7 + 8)`.
- Sources: TEST-01 already states the rule. Google ch. 12 "Don't Put Logic in Tests" https://abseil.io/resources/swe-book/html/ch12.html (verified page).
- Machine check, syn: classify the expected operand (right side of `assert_eq!`, second arg) as: literal, const, struct or enum literal of literals, `vec!`, `json!`, or "computed" (any binary operator, any call that is not a constructor in the allow list, any method call). Follow one `let` level.
- Measure: share of `assert_eq!` expected operands that are computed, per crate.
- Start value: report; then gate new computed oracles except those with a `// oracle: <spec ref>` comment on the line above (the comment forces the author to name a source). **Review: not confirmed.** Whether `syn` drops plain comments, so a span lookup is needed.
- False positives: `Ok(5)`, `Some(x)`, `Duration::from_secs(3)`, `String::from("a")`, `PathBuf::from`, cases built from named constants, property tests (the oracle is computed by design; exempt `proptest!` bodies).
- Gaming: hide the computation in a `let` outside the one-level follow, or in a helper. Counter: follow lets to depth 3; the helper rule from C3. Mutation does not catch this: lab shows the mirror test and the literal test have the same kill set, so both look strong.
- Unverified: false positive rate on real nexo tests.
- Lands in: TEST-01 (adds a `check:test-integrity` partial check to a review-only rule) and QM-42.

### C5 Rotten asserts and logic in tests

- Claim: an assert that never runs makes a green test that checks nothing.
- Sources: Delplanque et al., Rotten Green Tests, ICSE 2019, https://pdxscholar.library.pdx.edu/compsci_fac/243 (unverified, search summary only): 294 rotten tests found in Pharo. Follow-up counts for LLVM unit tests (183 rotten assertions) and for Java (427 rotten tests in 26 projects) are also unverified. Google ch. 12 "Don't Put Logic in Tests" (verified page).
- Machine check, syn: flag a test fn when an assertion macro sits inside an `if`, a `match` arm, a loop body, or a closure given to `for_each`, `map` or `inspect`. Exempt loops over a literal array, a literal range or `vec![..]` of literals.
- Dynamic confirmation (unverified): coverage count zero on the assert's line. I did not check whether cargo-llvm-cov reports test code lines by default. Check the `--include-tests`-like option before use.
- Measure: flagged tests; control-flow nodes per test body.
- Start value: 0 new. Existing ones ratchet down.
- False positives: `if let Err(e) = r { assert!(...) }` written as the only assert (this one is a real rot case, since an Ok result passes silently); loops over a fixture directory (also a mystery guest).
- Gaming: move the assert into a helper called under `if`. Counter: one-level helper follow.
- Lands in: QM-42 smell rules and TEST-02.

### C6 Mock use, change-detector tests, tests of derives and getters

- Claim: tests that check call patterns, Debug strings, derived traits or trivial getters break on refactors and prove little.
- Sources: Google ch. 12 "Test State, Not Interactions" and "Strive for Unchanging Tests" (verified page); ch. 13 "Avoid Overusing Mocking Frameworks" and "Interaction Testing" (verified page, https://abseil.io/resources/swe-book/html/ch13.html). Beck desiderata "Structure-insensitive" https://testdesiderata.com/ (verified page). The Google blog post "Change-Detector Tests Considered Harmful" exists, dated 2015-01-27 (https://testing.googleblog.com/2015/01/testing-on-toilet-change-detector-tests.html); I read only the header and comments, not the body.
- Machine checks:
  1. Mock frameworks: ban by `cargo-deny` bans for `mockall`, `mockito` and similar. **Review: contradicted.** The review reports `mockito` is an HTTP fake that CODE-29 does not ban, and adds `mockall_double`, `faux` and `mry`. cargo-deny is already in QM-61. I did not read the bans syntax this session (unverified, but the tool is already adopted). The review reports that dev-dependencies stay in the crate graph unless `exclude-dev` is set. **Review: not confirmed.** That a renamed dependency resolves to its package name in cargo-deny bans. Backup syn scan for `#[automock]`, `mock!`, `.expect_<name>(`, `.times(`. mockall names `automock`, `mock!`, `expect_*`, `times`, `checkpoint` are verified (https://docs.rs/mockall/latest/mockall/, version 0.15.0 at read time).
  2. Debug-string asserts: an assert operand that is `format!("{:?}", ..)` or `{:#?}` compared with a string literal.
  3. Derive tests: a test whose only calls are `clone`, `eq`, `ne`, `default`, `cmp`, `fmt`, `hash` on a type that has the matching `#[derive]` in the same crate (syn sees the derive attribute).
  4. Getter tests: a test whose only production call is to a fn whose body is a single field access. syn can see that body shape.
- Measure: counts of each pattern. Mock count must be 0 in workspace crates.
- Start value: mocks 0 (gate, as CODE-29 already states); the other three report first, then 0 new.
- False positives: serde round trips of derived types with custom attributes are real tests (rename, flatten); Debug output that is a documented user-facing format; `Default` that is hand-written.
- Gaming: write the derive test through a helper. Counter: C1 flags it as a never-killer if cargo-mutants makes no mutant for derive-expanded code. That cargo-mutants behavior is unverified.
- Lands in: CODE-29 (add `check:` token), QM-42 smell rules, new TEST rule for derive and getter tests.

### C7 Weak assertion share

- Claim: assertion count and type predict suite strength better than suite size.
- Source: Zhang and Mesbah, FSE 2015, https://doi.org/10.1145/2786805.2786858 (unverified, search summary only; the PDF was unreadable): 6,700 suites, 24,000 assertions, five Java projects; assertion count and assertion coverage correlate with effectiveness. A later UCL paper reportedly found statement coverage correlates better than assertion coverage. I did not open it.
- Machine check, syn: classify each assertion as strong or weak.
  Strong: `assert_eq!`, `assert_ne!` or `insta` against a non-trivial expected value, or `matches!` with a bound pattern and a field check.
  Weak: (`is_ok`, `is_some`, `is_none`, `is_err`, `.len() > 0`, `!x.is_empty()`, `matches!(.., Ok(_))`, `unwrap()` as the only check, `assert_ne!(x, 0)`).
  A test is weak when all its assertions are weak.
- Measure: weak tests divided by all tests, per crate.
- Start value: 0 new weak tests; report share. Enable `clippy::assertions_on_result_states` in the workspace lint table as the cheap first layer (G2). **Review: not confirmed.** Whether the nexo `clippy` step lints test targets.
- False positives: `is_err()` for a documented "must reject" case with a typed error check elsewhere; `is_none()` for a lookup miss is a valid full check. Allow when the test name states the reject behavior and the enum variant is asserted.
- Gaming: add one strong trivial assert next to weak ones. Counter: C1 and C3.
- Lands in: QM-42 and TEST-02.

### C8 Fail-first replay (CODE-28 made checkable)

- Claim: "a test that cannot fail proves nothing". A trailer states it. A replay shows it.
- Source: the rule itself (CODE-28); LLM-generated tests built on buggy code inherit the bug: Konstantinou https://arxiv.org/abs/2410.21136 and Mathews https://arxiv.org/abs/2412.14137 (both verified page: generator oracles mostly capture actual behavior and are built to pass). The 25 to 14 percent fault-detection drop in one search summary is unverified.
- Machine check (all unverified, design only), for a bug-fix PR:
  1. Make a scratch worktree at the head.
  2. Restore non-test sources from the merge base with `git checkout <base> -- <non-test paths>`.
  3. Run only the tests added or changed in the PR, with `cargo nextest run --no-fail-fast`.
  4. Require at least one runtime failure. A compile failure counts as "new API" and does not satisfy a bug-fix PR. The review makes a compile error at the base read "inconclusive".
- Measure: boolean per bug-fix PR; record the failing test names in the evidence bundle.
- False positives: fixes that need a new type; fixes where tests and source are in one file (unit tests inline in `src/`, so restoring source also restores old tests; split by syn on `#[cfg(test)]` modules, which is hard).
- Gaming: write a test that fails on base for an unrelated reason (a missing import). Counter: the failure message must contain an assert failure, not a compiler error; and C1 on the head. **Review: contradicted.** The review reports that every Rust test failure is a panic, so an "assert or panic" filter filters nothing.
- Lands in: CODE-28 `Checked by`, a new `check:fail-first` step. Needs a spike (SQ-new).

### C9 Duplicate tests

- Claim: exact duplicate test bodies are slop. Near-duplicates are often fine (DAMP).
- Sources: Google ch. 12 "DAMP, Not DRY" (verified page). Tool facts: cargo-dupes, README at https://docs.rs/crate/cargo-dupes/latest/source/README.md (verified page, version shown 0.2.1), has `--min-nodes` (default 10), `--threshold` (default 0.8), `--exclude-tests`, `check` with `--max-exact` and `--max-exact-percent`, exit 1 on failure. Tests are included by default. jscpd v5 is a Rust binary with 220 plus formats (search snippets disagree on the exact count, so the count is unverified). `echoes` finds duplicated doctests and functions (search summary only, unverified).
- Machine check A (tool): run the chosen clone tool on test code only. cargo-dupes has `--exclude-tests` but I found no "only tests" flag. Use `--path` on `tests/` plus an inline-module scan. Unverified.
- Machine check B (own syn, simpler): hash each test body after removing the fn name and comments. Exact hash match across two tests = redundant copy.
- Machine check C (mutation, from C1 data): a test whose set of killed mutants is a subset of another test's set is "subsumed". Lab: `mirror_impl` and `add_sums` had identical kill sets.
- Measure: exact duplicate test groups (gate 0); near-duplicate groups at 0.8 (report); subsumed tests (report only, since a subset kill set can still be the better named test).
- False positives: table-like repeated tests with different literals (near, not exact); generated tests via macros; subsumed tests that document a distinct requirement.
- Gaming: change one literal. Counter: exact gate is meant to catch copies only; the near report asks for a table test.
- Lands in: QM-22 to QM-24 family (new row for test code) and the keep-or-delete table.

### C10 Test-only diffs: confirm the SQ-04 flags

- Verified: `cargo mutants --help` in v27.0.0 lists `-f/--file`, `-e/--exclude`, `-D/--in-diff`, `--test-package`, `--test-workspace`, `--shard`, `--sharding`, `-t/--timeout`, `--minimum-test-timeout`, `--iterate`, `--check`, `--list`, `--json`, `--baseline`, `--cargo-test-arg`, `--skip-calls`. Docs: `--in-diff` ignores test code (https://mutants.rs/in-diff.html, verified page). Exit codes: 0 all caught, 2 missed, 3 timeout, 4 baseline fails, 5 diff does not match tree, 6 invalid diff (print.html, verified page).
- Recipe for a test-only PR (unverified at scale): find production files that the changed tests cover (from per-test coverage or `use` paths), then `cargo mutants --package <crate> --file <those files>`. A shortcut is a package-wide run for each crate whose `tests/` or inline test modules changed. Report the cost in SQ-04.
- Google context: mutants are run on changed code during review with filters and per-line caps, as in Petrovic et al., https://arxiv.org/abs/2102.11378 (verified page: mutate only changed code, cap mutants per line and per review, choose operators by history, 24,000 developers on 1,000 projects). The "85 percent unproductive" figure came from a search summary and is unverified. `--skip-calls` is the nearest cargo-mutants feature to such an "arid node" filter. It is also a gaming path. Keep the list in a protected file.
- Lands in: QM-49 notes and SQ-04 text. No new rule.

### C11 Property test hygiene

- Claim: a property test with a constant strategy or a tiny case count tests one example.
- Sources: proptest defaults (verified page, https://docs.rs/proptest/latest/proptest/test_runner/struct.Config.html): `cases` 256, `max_global_rejects` 1024, `max_local_rejects` 65536, env vars `PROPTEST_CASES`, `PROPTEST_MAX_GLOBAL_REJECTS`, `PROPTEST_DISABLE_FAILURE_PERSISTENCE`, failure files in `proptest-regressions`. Goldstein et al., ICSE 2024, https://doi.org/10.1145/3597503.3639581 (unverified, search summary only): 30 interviews at one firm; main weakness is writing properties and generators and judging how effective the tests are.
- This closes an "unverified" in TEST-09: the default reject limit is 1024 global (verified page).
- Machine checks: (1) CI config and workflow files must not set `PROPTEST_CASES` below the QM-55 tier values, nor set `PROPTEST_MAX_GLOBAL_REJECTS` or `PROPTEST_DISABLE_FAILURE_PERSISTENCE`; (2) syn: reject `ProptestConfig { cases: N }` with N below the tier value; (3) each `proptest!` body must have at least one strategy that is not a single constant (`Just(..)`, a literal); (4) C1 covers property tests too, since they are tests.
- False positives: `Just` used inside `prop_oneof!` with other arms; deliberately small cases for an expensive property (allow with a reasoned entry).
- Gaming: set the case count through a macro. Counter: QM-19 gates new macros.
- Lands in: QM-55, TEST-09.

### C12 Requirement traceability

- Claim: a test with a named requirement is a requirement-based test. A requirement with no test is a gap. A dangling reference is a lie.
- Sources: tracey (https://github.com/bearcove/tracey, verified page): verbs `impl`, `verify`, `depends`, `related`; `tracey query` has `status`, `uncovered`, `untested`, `stale`, `unmapped`, `validate`; exit non-zero on validation errors; MIT or Apache-2.0. Its README lists no CI threshold flag and no release (search snippets claim version 1.0.0 and a threshold mode; they conflict, so unverified). AWS duvet https://awslabs.github.io/duvet/ (search summary only, unverified).
- Machine check, own syn (simplest, no new tool): a test carries `// verifies: <ID>` (or an attribute). IDs come from the standards and the spec files. Reports: requirements with no verifying test; dangling IDs; test count per ID.
- Measure: dangling IDs (gate 0); requirement coverage share (report, ratchet).
- Start value: dangling 0 from day one; coverage report only until the spec has stable IDs. I found no requirement IDs in `docs/product` or `docs/architecture` with the pattern `FR-nn` or `REQ-nn`; the standards' rule IDs are the only stable IDs I saw.
- Gaming: add the comment to a test that checks nothing. Counter: the cited test must not be a never-killer (C1) and must pass C3.
- Lands in: new TEST rule and QM row. Decide first whether product requirements get IDs.

### C13 Contract suite proof for fakes (TEST-07 is review only)

- Claim: a fake with no contract suite run is a canned value store.
- Source: Google ch. 13 "Fakes" (verified page): the team that owns the real implementation writes the fake, and contract tests run against both.
- Machine check, syn heuristic: each `impl <PortTrait> for <Fake..>` must have its type named as a type argument to a function that is also called with the real adapter type. Naming conventions needed (unverified).
- Lands in: TEST-07 `Checked by`.

### C14 Blast radius ("Specific" from Beck)

- Claim: when a mutant breaks code, a few tests should fail, not hundreds.
- Source: Beck desiderata "Specific: when a test fails, the cause is obvious" (verified page https://testdesiderata.com/).
- Machine check (lab data path verified): per caught mutant, count distinct FAIL names in its log (C1 data). Report p50 and p95 per crate. In lab, mutants in `add` failed 2 tests, mutants in `is_big` failed 1.
- Start value: report only. No target exists. A high p95 shows heavy integration tests.
- Lands in: QM-48 family (report).

## 4. Smell research: what to measure and what not to

**Review: not confirmed.** Every study count in this section.

- Names: Assertion Roulette, Eager Test, Mystery Guest and Obscure Test come from van Deursen and Meszaros. The definitions below come from search summaries and are unverified. Roulette is several asserts that hide which one failed. Eager is one test verifying too much. Mystery guest uses outside data such as a file.
- Spadini et al., ICSME 2018, https://research.tudelft.nl/en/publications/on-the-relation-of-test-smells-to-software-code-quality/ (unverified, search summary only): 221 releases of ten systems and over a million test cases. Smelly tests are more change- and defect-prone. Eager Test and Indirect Testing also tie to more defects in the production code. Assertion Roulette ties to change-proneness.
- Panichella et al., EMSE 2022, https://link.springer.com/article/10.1007/s10664-022-10207-5 (verified page at the TU Delft record, https://research.tudelft.nl/en/publications/test-smells-20-years-later-detectability-validity-and-reliability): the current smells are highly mismatched to real concerns, and the older detection tool got more than 70 percent of classifications wrong. Three more claims come from search summaries and are unverified. Flagged tests rarely hurt maintenance. A 2020 MSR study found developers do not see smells as quality signals. Assertion Roulette is disputed.
- LLM tests: Ouedraogo et al., https://arxiv.org/abs/2410.10628 (verified page): across 20,505 class-level suites from four LLMs, Assertion Roulette and Magic Number Test are common, and patterns follow prompt, context length and model size. Another study (https://arxiv.org/pdf/2305.00418, unverified, search summary only) gives Assertion Roulette at 23.8 to 61.3 percent of generated tests.
- Decision input: do not gate on smell counts. Use outcome measures (C1, C2, C3) as gates. Report assertion count per test (p95) and production-call count per test (an "eager" proxy) as report-only measures. The first reason is that detectors are unreliable. The second is that the strongest link to defects is in Eager Test, which has no cheap exact measure.
- Mystery guest is mostly covered by TEST-05 (fixtures from own crate only). Add to `test-integrity`: `include_str!`, `include_bytes!` and `fs::read*` inside a test must point under `tests/` or `testdata/` of the same crate. Start 0 new. False positive: golden files that a person reads once (TEST-08).

## 5. Coverage and mutation score: the evidence for how to use them

**Review: not confirmed.** Every study count in this section.

- Inozemtseva and Holmes, ICSE 2014, https://doi.org/10.1145/2568225.2568271 (unverified, search summary only): 31,000 suites over five systems; with suite size held fixed, coverage correlates only low to moderate; use coverage to find under-tested code, not as a target. This backs TEST-13.
- Schuler and Zeller, checked coverage, ICST 2011, https://www.st.cs.uni-saarland.de/publications/details/schuler-icst-2011 (unverified, search summary only): statements count only when their results feed an oracle, through dynamic slicing; on seven projects it was a sure indicator of oracle quality and more sensitive than mutation. No Rust tool found. Unverified whether one exists. A Rust substitute would be C3 plus C1.
- Replication on LLM tests: Zhao et al., ISSTA 2026, https://arxiv.org/abs/2607.22880 (verified page): for LLM-written suites, coverage and mutation score can compare models in a regression setting where the code is bug-free, but are not reliable where the code may hold bugs. For nexo this means mutation checks that tests guard current behavior. It does not show that agent tests find bugs. Spec-sourced literals (TEST-01) remain the only guard there.
- Meta, mutation-guided LLM test generation, https://arxiv.org/abs/2501.12862 (verified page): 9,095 mutants and 571 privacy-hardening tests on 10,795 classes; engineers accepted 73 percent of generated tests in test-a-thons. The claim that 277 of the 571 would have been dropped under line coverage alone is from a search summary and is unverified. MUTGEN (https://arxiv.org/pdf/2506.02954) reportedly shows a case with full line and branch coverage and a 4 percent mutation score. That is unverified.
- Google ch. 11 (verified page, https://abseil.io/resources/swe-book/html/ch11.html): coverage says what ran, not what was checked; teams treat a target as a ceiling; measure coverage from small tests only. The chapter text I read does not mention mutation testing. Idea (unverified): collect QM-53 from the fast unit profile only, so end-to-end tests cannot inflate it.

## 6. Ratio and size limits (all start values, no evidence unless stated)

| Measure | Start value | Basis |
| --- | --- | --- |
| Asserts per test, minimum | 1 (exists as QM-42) | Zhang and Mesbah (unverified) |
| Asserts per test, p95 | report only | roulette disputed (unverified) |
| Production calls per test, p95 | report only | eager proxy, no source |
| Test body length | report p95; propose 60 lines as a start value | none |
| Control-flow nodes in a test body | 0 new `if`, `match`, loop around an assert | Google ch. 12, Delplanque |
| Never-killer share per crate | ratchet down; new tests 0 | C1, none for a number |
| Weak-test share per crate | 0 new; ratchet | C7 |
| Computed-oracle share | report, then 0 new without a spec comment | C4 |
| Exact duplicate test groups | 0 | C9 |
| Test lines to source lines | no limit; report only | no source found for any number |
| Mock macros | 0 | CODE-29, Google ch. 13 |

## 7. Rules only review can check, and why no measure exists

| Rule | Why no machine measure |
| --- | --- |
| The expected value is the right one for the spec (TEST-01 core) | A machine cannot know the spec. C4 only flags computed values. A literal can still be wrong, and an agent can copy a wrong literal from the code. |
| The test states a requirement worth keeping | Value is a judgment. C12 checks that a reference exists, not that the requirement matters. |
| One behavior per test, a clear name (TEST-06) | Behavior is not a syntactic unit. The `redundant_test_prefix` lint (verified lab) and the name pattern check only form. |
| Readable, Inspiring, Writable, Composable, Predictive (Beck desiderata) | No agreed measure. Predictive would need defect history per test. |
| Structure-insensitive (refactor invariance) | Idea only: apply behavior-preserving rewrites and rerun tests. I found no verified Rust tool for it. |
| The right layer for the test (CODE-31, TEST-06) | A layer is a design choice. QM-48 reports shape only. |
| Fake fidelity beyond the contract suite | The suite defines fidelity. C13 proves only that it is run. |
| A mutant is truly equivalent | Undecidable in general (**Review: not confirmed.** no source was opened for this claim). A person must judge, and the owner approves skips (TEST-12). |
| Hand-written oracle equals spec for large outputs (snapshot read once) | A person reads the snapshot. TEST-08 already routes it to review. |
| Whether a test exposes a bug in buggy code, versus only locking behavior | Needs an independent oracle. C8 narrows it for bug fixes only. Zhao et al. (verified page) show metrics fail in bug-exposure settings. |

## 8. Ideas that look good but I would not adopt

- Gate on Assertion Roulette or Eager Test counts: unreliable detectors, disputed value (Panichella, verified page for the mismatch finding).
- Absolute mutation score gate for the whole workspace: already rejected in QM-50; Google uses diff-based, filtered mutants (verified page).
- Test-to-source line ratio gate: no evidence found, easy to game with padding.
- Absolute coverage floor: Inozemtseva and Holmes, Google ch. 11.
- Branch the standard on "tests written before code": cannot be told from git history alone. C8 replay is the stronger check.

## 9. Open questions for spikes

1. C1 cost and log parsing at scale on an async crate (extend SQ-04). Also try `--message-format libtest-json`.
2. C3 and C4 false positive rate on real tests (extend SQ-03 with seeded self-built and mirror cheats).
3. Per-test coverage through a nextest wrapper script. The feature is experimental (verified page https://nexte.st/docs/configuration/wrapper-scripts/). Nextest sets `NEXTEST_TEST_NAME` and runs each test in its own process (verified pages https://nexte.st/docs/configuration/env-vars/ and https://nexte.st/docs/design/why-process-per-test/). The Rust docs say `LLVM_PROFILE_FILE` supports `%p` and `%m` (verified page https://doc.rust-lang.org/rustc/instrument-coverage.html) and describe no per-test mode. An approach with a wrapper that sets a profile file name from the test name is **unverified**. It would give "tests covering zero production lines" and the join for C2.
4. Whether cargo-mutants mutates derive-expanded code (affects C6).
5. Whether `cargo-dupes` can be scoped to test code only (C9).
6. Check that the workspace lint table enables `assertions_on_result_states`, and read the cargo-deny bans syntax for C6.

## 10. Source status table

| Source | URL | Status |
| --- | --- | --- |
| cargo-mutants book: in-diff | https://mutants.rs/in-diff.html | page read; lab confirmed |
| cargo-mutants book: mutants.out | https://mutants.rs/mutants-out.html | page read; lab confirmed |
| cargo-mutants book: nextest | https://mutants.rs/nextest.html | page read |
| cargo-mutants book: print (options, exit codes, operators) | https://mutants.rs/print.html | first 100,000 of 154,514 characters read |
| cargo-mutants NEWS | https://github.com/sourcefrog/cargo-mutants/blob/main/NEWS.md | page read |
| nextest run flags | https://nexte.st/docs/running/ | page read |
| nextest env vars | https://nexte.st/docs/configuration/env-vars/ | page read |
| nextest wrapper scripts | https://nexte.st/docs/configuration/wrapper-scripts/ | page read, experimental |
| rustc coverage | https://doc.rust-lang.org/rustc/instrument-coverage.html | page read |
| clippy lint index | https://clippy.rust-lang.org/master/index.html | partial read; rest confirmed by lab |
| proptest Config | https://docs.rs/proptest/latest/proptest/test_runner/struct.Config.html | page read |
| mockall | https://docs.rs/mockall/latest/mockall/ | page read |
| cargo-dupes README | https://docs.rs/crate/cargo-dupes/latest/source/README.md | page read |
| tracey | https://github.com/bearcove/tracey | page read; maturity unverified |
| Test desiderata | https://testdesiderata.com/ | page read |
| SWE at Google ch. 11, 12, 13 | https://abseil.io/resources/swe-book/html/ch11.html (and ch12, ch13) | pages read |
| Niedermayr et al. | https://arxiv.org/abs/1611.07163 | abstract page read |
| Vera-Perez et al. | https://arxiv.org/abs/1807.05030 | abstract page read |
| Schuler and Zeller | https://www.st.cs.uni-saarland.de/publications/details/schuler-icst-2011 | unverified (search summary only) |
| Inozemtseva and Holmes | https://doi.org/10.1145/2568225.2568271 | unverified (search summary only) |
| Zhang and Mesbah | https://doi.org/10.1145/2786805.2786858 | unverified (search summary only; PDF unreadable) |
| Delplanque et al. | https://pdxscholar.library.pdx.edu/compsci_fac/243 | unverified (search summary only) |
| Petrovic et al. (two papers) | https://arxiv.org/abs/2102.11378 and https://arxiv.org/abs/2103.07189 | abstract pages read |
| Spadini et al. | https://research.tudelft.nl/en/publications/on-the-relation-of-test-smells-to-software-code-quality/ | unverified (search summary only) |
| Panichella et al. | https://research.tudelft.nl/en/publications/test-smells-20-years-later-detectability-validity-and-reliability | abstract page read |
| Ouedraogo et al. | https://arxiv.org/abs/2410.10628 | abstract page read |
| Konstantinou et al. | https://arxiv.org/abs/2410.21136 | abstract page read |
| Mathews and Nagappan | https://arxiv.org/abs/2412.14137 | abstract page read |
| Zhao et al. | https://arxiv.org/abs/2607.22880 | abstract page read |
| Foster et al. (Meta) | https://arxiv.org/abs/2501.12862 | abstract page read |
| Goldstein et al. | https://doi.org/10.1145/3597503.3639581 | unverified (search summary only) |
| Google blog, change-detector tests | https://testing.googleblog.com/2015/01/testing-on-toilet-change-detector-tests.html | header and comments only; body not read |

## 11. Lab record

Files: a scratch crate that the repository does not keep. Run 1 (six tests, three production functions, `cargo mutants --test-tool nextest --cargo-test-arg=--no-fail-fast`): 12 mutants, 9 caught, 3 missed (one `>` to `>=` boundary, two body mutants of `label`). Never-failing tests: the self-built value test, the no-assert test, the `is_ok()` test. Run 2 (clippy lint probes): see G1 and G2. Run 3 (test-only diff): "No mutants to filter".

## Sources

The table in [section 10](#10-source-status-table) lists each source with its URL and read status. The research read them on 2026-11-28. A source marked as a search summary, not fetched or not read was not read in full.
