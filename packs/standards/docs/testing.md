# Testing

Status: **Decided**
Owner: the owner
Date: 2026-12-05

This file defines the test rules. See [CODE-28](code.md#code-28-a-new-test-fails-first) for the requirement to see a new test fail first. Only the owner changes a rule. A rule marked **Proposed** is not in force. See [quality-measures.md](quality-measures.md) for limits and the research index (`docs/research/README.md`, docs pack) for sources. Each pack supplement lists its test tools.

## 1. Scope and words used here

| Word | Meaning here |
| --- | --- |
| oracle | The expected value and the assertion that compares the result with it. |
| surviving mutant | A small code change, such as a reversed comparison, that no test detects. |
| quarantine | A listed flaky test still runs and reports its result. It cannot block a merge before the quarantine expires. |
| snapshot | Expected output in a snapshot file or a CLI case. |
| listed parser, listed module | An entry under `parsers` or `property_required` in `harness/architecture.toml`. |

## 2. Layers and kinds

See the layer table in the testing section of `docs/architecture/architecture.md` (docs pack). Select the first row that can show the behavior (TEST-06).

| Kind | Use it when | Tool in the Rust pack |
| --- | --- | --- |
| unit test next to the code | pure logic in one module | nextest |
| property test | large input space: codecs, parsers, builders, name rules | `proptest` |
| integration test | a unit's public API | nextest |
| contract suite | a fake stands in for an adapter (TEST-07) | nextest |
| CLI case | output of a subcommand (TEST-14) | trycmd |
| snapshot | other structured output a person or agent reads (TEST-08) | `insta` |
| fuzz target | a listed parser reads outside bytes (TEST-09) | `cargo-fuzz` |
| model check | a hand-written lock or atomic structure (the pack's model-check rule) | loom or shuttle |

## 3. Rules

## 3.1 Oracles

### TEST-01 Expected values come from the spec

- Rule: Use the specification or issue to calculate each expected value by hand. Write the value as a literal. Never call the code under test to calculate it.
- Checked by: `review`.

For a value too large to calculate by hand, use a snapshot that a person reads once. If the literal needs an explanation, name the specification section in a comment.

### TEST-02 Every test asserts a real value

- Rule: Assert a value that the code under test produces. Never omit assertions, compare a value with itself, or use a constant assertion. A check for success or presence alone is insufficient.
- Checked by: `review`.

A named expected failure, an error propagated from the code under test or a helper with assertions in the same file also qualifies.

## 3.2 Integrity

### TEST-03 Never weaken a test to get green

- Rule: If a change shows any [QM-40](quality-measures.md#35-tests-pass-integrity-and-hygiene) signal, explain why in a `Test-change:` trailer. List the change in the Test weakening section of the pull request.
- Checked by: `check:test-integrity` (report), `check:commits` (report), `review`.

Examples include a removed test, a removed or changed assertion, a changed snapshot or a new skip.

If a test contradicts the specification and nothing newer in the project supports the test, correct the test and explain it in `Test-change:`. If the specification looks wrong, stop and run `harness blocked "<reason>"`. Never edit a test only to make it pass.

The `test-integrity` check detects removed tests, fewer assertions, new skips and a `return` before the first assertion. It also detects manifest settings that disable tests. The independent reviewer decides whether to block the change.

### TEST-04 Production code never knows it is under test

- Rule: Keep [QM-41](quality-measures.md#35-tests-pass-integrity-and-hygiene) patterns out of production code. Keep test-only logic in test modules.
- Checked by: `review`.

In production code, never use test names as literals or read CI variables. Never use an equality check that returns a constant in production code. Vary behavior through a port, a clock or a seed.

## 3.3 Hygiene

### TEST-05 Each test owns its data

- Rule: Write only in the temporary directory of the test. Read fixtures only from the same unit. Never write environment variables or share mutable state between tests.
- Checked by: `review`.

The Rust pack can use `tempfile` or `assert_fs`.

### TEST-06 One behavior per test, at the lowest layer that shows it

- Rule: Test one behavior. Name the test for that behavior, as in `rejects_invalid_config`.
- Checked by: `review`.

Test pure logic next to the code with unit tests. Test the public API of a unit with integration tests. Move a test down if a lower layer can show the behavior.

### TEST-07 A fake passes the real adapter's contract suite

- Rule: Use a small fake that implements the port interface. Never mock project code.
- Checked by: `review`.

Give each port one contract suite, generic over the interface. The fake and the real adapter must both pass that suite.

### TEST-08 Snapshots are small, redacted and reviewed

- Rule: Keep one named output per snapshot. Use the filters of the snapshot tool to redact times, paths and IDs. Never redact the field under test.
- Checked by: `review`.

The check clears the update variables of the snapshot tool and rejects unreferenced snapshots. It requires `Test-change:` for each changed snapshot. Explain the output change in the pull request.

## 3.4 Flakiness and time

### TEST-10 A flaky test is a defect

- Rule: Never use sleeps, fixed waits, retries or an external network in a test. Supply the clock and random seed as inputs. Stress each new or changed test before merge.
- Checked by: `pack:test`, `review`.

Fix a flaky test or quarantine it with an issue, an owner and an expiry. Never quarantine a test for a fixed bug or a security test.

Pull request tiers never retry tests. Only the scheduled `flaky-hunt` profile retries them.

### TEST-11 Tests stay inside their time limits

- Rule: Keep every test within the time limits for termination in [QM-46](quality-measures.md#35-tests-pass-integrity-and-hygiene). To move a slow test to another profile, change the test runner configuration in the pack. This configuration is a [protected file](harness.md#8-protected-files).
- Checked by: `pack:test`.

## 3.5 Strength

### TEST-12 A surviving mutant gets a test or a reasoned skip

- Rule: Leave no surviving mutant on changed lines in a unit with `core = true`. Detect each mutant with a behavior test. A detection by a property test without a seed does not count.
- Checked by: `review`.

For an equivalent mutant, add a skip to the mutation tool configuration (`.cargo/mutants.toml` in the Rust pack). Give a reason that identifies the exact mutant. An agent must never decide equivalence alone.

Gate and score: [QM-49 to QM-51](quality-measures.md#36-test-strength-and-input-space).

### TEST-13 Coverage points at gaps and is never the goal

- Rule: Use coverage to find untested lines. The only coverage checks are diff coverage and the per-unit drop limit of [QM-52 and QM-53](quality-measures.md#36-test-strength-and-input-space). No absolute floor exists.
- Checked by: `pack:diff-coverage` (report).

## 3.6 Input space

### TEST-09 Listed parsers have property and fuzz tests

- Rule: Give each listed parser a fuzz target and a corpus replay test ([QM-56](quality-measures.md#36-test-strength-and-input-space)). Give each listed module a property test ([QM-55](quality-measures.md#36-test-strength-and-input-space)). Add a fuzz target for each parser of external bytes.
- Checked by: `review`.

Only append to property test regression files and fuzz corpora.

### TEST-14 Each subcommand has CLI cases

- Rule: For each subcommand of a command-line project, test help, one error, machine-readable output, `NO_COLOR` and a run without a terminal. In error cases, assert the exit code in the `exit-codes` surface ([COMPAT-01](compatibility.md#compat-01-each-public-contract-is-listed-with-its-snapshot)).
- Checked by: `review`.

## 4. Keep or delete a test

Keep tests for invariants, fixed bugs, API contracts and protocol rules until a replacement merges. Write the replacement so it can fail. Then delete the weak test. Apply TEST-03 to each deletion or rewrite.

| Question | If yes |
| --- | --- |
| Passes with its behavior broken? | Rewrite or delete. |
| Mocks project code or a wrapped package? | Use a port fake that passes the contract suite (TEST-07). |
| Only asserts "is ok", "is present", a mock call or an unread snapshot? | Assert a value (TEST-02). |
| Repeats the implementation for its expected value? | Use a literal via the public API (TEST-01). |
| Sleeps, depends on order or shares data? | Fix, or quarantine (TEST-10). |
| A stronger test at the same layer covers it? | Delete the weaker. |
| High layer for low layer logic? | Move it down (TEST-06). |

## Rules in language packs

| ID | Pack |
| --- | --- |
| TEST-15 | rust (`packs/rust/standards/testing.md`) |

## Retired IDs

IDs are never reused ([STD-01](README.md#std-01-one-prefix-per-file-ids-never-reused)).

| ID | Title | Why |
| --- | --- | --- |
| TEST-16 | Every test fails on some mutant | Proposed, never approved, and no plan or ADR named it. |
| TEST-17 | Each error variant that reaches the binary has a test | Proposed, never approved, and no plan or ADR named it. |
