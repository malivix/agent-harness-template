# Testing

Status: **Decided**
Owner: the owner
Date: 2026-12-05

This file owns the test rules; [CODE-28](code.md#code-28-a-new-test-fails-first) (a new test fails first) stays in code.md. Only the owner changes a rule. A rule marked **Proposed** is not in force. Numbers: [quality-measures.md](quality-measures.md). Background research: [quality-testing.md](../research/background/quality-testing.md). Each pack supplement names its test tools.

## 1. Scope and words used here

| Word | Meaning here |
| --- | --- |
| oracle | The expected value plus the assertion that compares it. |
| surviving mutant | A small code change, such as a flipped operator, that every test passed. |
| quarantine | A listed flaky test that runs and reports but blocks no merge until its expiry. |
| snapshot | Stored expected output: a snapshot file or a CLI case. |
| listed parser, listed module | An entry under `parsers` or `property_required` in `harness/architecture.toml`. |

## 2. Layers and kinds

The testing section of [architecture.md](../architecture/architecture.md) owns the layer table. Pick the first row that can show the behavior (TEST-06).

| Kind | Use it when | Tool in the rust pack |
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

- Rule: Write each expected value as a hand-computed literal taken from the spec or the issue. Never compute it by calling the code under test. A value too large to compute by hand goes in a snapshot that a person reads once. Name the spec section in a comment when the literal is not obvious.
- Checked by: `review`.

### TEST-02 Every test asserts a real value

- Rule: Each test asserts a value the code under test produced. No assert-free tests, no bare "is ok" or "is present" checks, no constant or self-equal asserts. An expected-failure test that names the failure, error propagation from the code under test and a same-file asserting helper also count.
- Checked by: `review`.

## 3.2 Integrity

### TEST-03 Never weaken a test to get green

- Rule: A change that shows any [QM-40](quality-measures.md#35-tests-pass-integrity-and-hygiene) signal, such as a removed test, a removed or changed assertion, a changed snapshot or a new skip, carries a `Test-change:` trailer that says why and is listed in the pull request's Test weakening section. When a test or the spec looks wrong, stop and run `harness blocked "<reason>"`; never edit the test to pass.
- Checked by: `check:test-integrity` (report), `check:commits` (report), `review`.

The `test-integrity` check finds a gone test, fewer assertions, a new skip, an early `return` before the first assertion, and a manifest switch that turns tests off. The independent review is the stop.

### TEST-04 Production code never knows it is under test

- Rule: Production code never contains the [QM-41](quality-measures.md#35-tests-pass-integrity-and-hygiene) patterns: test-only logic outside test modules, test-name literals, CI variable reads, or an equality that returns a constant. Vary behavior through a port, a clock or a seed.
- Checked by: `review`.

## 3.3 Hygiene

### TEST-05 Each test owns its data

- Rule: A test writes only under its own temp directory (such as `tempfile` or `assert_fs` in the rust pack), reads fixtures only from its own unit, never writes environment variables, and shares no mutable state with another test.
- Checked by: `review`.

### TEST-06 One behavior per test, at the lowest layer that shows it

- Rule: Each test checks one behavior, named for it, as in `rejects_invalid_config`. Test pure logic with unit tests next to the code and a unit's public API with integration tests. A higher layer test of logic a lower layer can show moves down.
- Checked by: `review`.

### TEST-07 A fake passes the real adapter's contract suite

- Rule: Replace a port with a small fake that implements the interface; never mock the project's own code. Each port has one shared contract suite, generic over the interface, that the fake and the real adapter both pass.
- Checked by: `review`.

### TEST-08 Snapshots are small, redacted and reviewed

- Rule: A snapshot holds one named output. Redact time, paths and IDs with the snapshot tool's filters, never the field under test. The check clears the snapshot tool's update variables, rejects unreferenced snapshots, and requires `Test-change:` for a changed snapshot; the pull request says why the output changed.
- Checked by: `review`.

## 3.4 Flakiness and time

### TEST-10 A flaky test is a defect

- Rule: No sleeps, fixed waits, retries or outside network in a test; pass the clock and random seed in. Stress each new and changed test before it merges. A flaky test is fixed, or quarantined with an issue, an owner and an expiry. Pull request tiers use no retries; retries run only in the scheduled `flaky-hunt` profile. A fixed bug or security test is never quarantined.
- Checked by: `pack:test`, `review`.

### TEST-11 Tests stay inside their time limits

- Rule: Every test finishes inside the kill limits of [QM-46](quality-measures.md#35-tests-pass-integrity-and-hygiene). A slow test moves to another profile only through a change to the pack's test runner config, a [protected file](harness.md#8-protected-files).
- Checked by: `pack:test`.

## 3.5 Strength

### TEST-12 A surviving mutant gets a test or a reasoned skip

- Rule: Changed lines in a unit with `core = true` leave no surviving mutant. Kill each one with a behavior test. If it is equivalent, skip it in the mutation tool's config (`.cargo/mutants.toml` in the rust pack) with a reason that names the exact mutant; an agent never marks a mutant equivalent alone. An unseeded property test kill does not count.
- Checked by: `review`.

Gate and score: [QM-49 to QM-51](quality-measures.md#36-test-strength-and-input-space).

### TEST-13 Coverage points at gaps and is never the goal

- Rule: Use coverage to find untested lines. The only coverage checks are diff coverage and the per-unit drop limit of [QM-52 and QM-53](quality-measures.md#36-test-strength-and-input-space). No absolute floor exists.
- Checked by: `pack:diff-coverage` (report).

## 3.6 Input space

### TEST-09 Listed parsers have property and fuzz tests

- Rule: Each listed parser has a fuzz target and a corpus replay test ([QM-56](quality-measures.md#36-test-strength-and-input-space)). Each listed module has a property test ([QM-55](quality-measures.md#36-test-strength-and-input-space)). Add a fuzz target for each parser of outside bytes. Property test regression files and fuzz corpora are append-only.
- Checked by: `review`.

### TEST-14 Each subcommand has CLI cases

- Rule: For a project with a command line, each subcommand has CLI cases for help, one error, machine-readable output, `NO_COLOR` and a run with no terminal. Error cases assert the exit code of the `exit-codes` surface ([COMPAT-01](compatibility.md#compat-01-each-public-contract-is-listed-with-its-snapshot)).
- Checked by: `review`.

## 4. Keep or delete a test

Never only delete a test of an invariant, a fixed bug, an API contract or a protocol rule: rewrite it until it can fail, and delete the weak one after its replacement merges. Every delete or rewrite is a TEST-03 change.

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
