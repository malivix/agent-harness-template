# Testing

Status: **Decided**
Owner: the owner
Date: 2026-12-05

The pack supplement lists the test tools.

## 1. First step

Show that a new test fails before the fix ([CODE-28](code.md#code-28-a-new-test-fails-first)).

## 2. Layers and kinds

Use the first row that can show the behavior. A listed parser or module is an entry under `parsers` or `property_required` in `harness/architecture.toml`.

| Kind | Use it for |
| --- | --- |
| unit test next to the code | pure logic in one module |
| property test | a large input space: codecs, parsers, builders, name rules |
| integration test | a unit's public API |
| contract suite | a fake that stands in for an adapter |
| CLI case | output of a subcommand |
| snapshot | other structured output that someone reads |
| fuzz target | a listed parser that reads outside bytes |
| model check | a hand-written lock or atomic structure |

## 3. Rules

### TEST-01 Expected values come from the spec

- Rule: Work out each expected value by hand from the specification or issue and write it as a literal. For a value too large to work out, use a snapshot that a person reads once.

### TEST-02 Every test asserts a real value

- Rule: Assert a value that the code under test produces, not a constant, the value itself, or only success or presence. A named expected failure and an error propagated from the code under test also count.

### TEST-03 Never weaken a test to get green

- Rule: Explain each removed or skipped test and each changed assertion or snapshot ([QM-40](quality-measures.md#35-tests-pass-integrity-and-hygiene)) in a `Test-change:` trailer and in the pull request. The reviewer decides whether it blocks. Without a review, name it in your report for the owner.
- Checked by: `test-integrity` (report), `test-lists` (report, removed tests), `commits` (report), `review`.

If a test contradicts the specification and nothing newer in the project supports the test, correct the test. If the specification looks wrong, run `harness blocked "<reason>"` and stop.

### TEST-04 Production code never knows it is under test

- Rule: Production code has no test names, CI variable reads, equality checks that return a constant or test-only logic (QM-41). Vary behavior through a port, a clock or a seed.

### TEST-05 Each test owns its data

- Rule: Write only in the test's temporary directory. Read fixtures only from the same unit. Never write environment variables or share mutable state between tests.

### TEST-06 One behavior per test, at the lowest layer that shows it

- Rule: Name the test for its behavior, as in `rejects_invalid_config`. Move a test down if a lower layer can show the behavior.

### TEST-07 A fake passes the real adapter's contract suite

- Rule: Use a small fake that implements the port, never a mock of project code. The fake and the real adapter pass the same contract suite.

### TEST-08 Snapshots are small, redacted and reviewed

- Rule: Keep one named output per snapshot. Redact times, paths and IDs with the tool's filters, never the field under test. Explain each output change in the pull request.

### TEST-10 A flaky test is a defect

- Rule: Never use sleeps, fixed waits, retries or an external network in a test. Supply the clock and random seed as inputs. Stress each new or changed test before merge.
- Checked by: `pack:test`, `review`.

Fix a flaky test, or quarantine it with an issue, an owner and an expiry, so that it reports but blocks no merge. Never quarantine a security test or a test for a fixed bug.

### TEST-11 Tests stay inside their time limits

- Rule: Keep every test within the QM-46 limits. Moving a slow test to another profile changes the pack's test runner configuration, a protected file.
- Checked by: `pack:test`.

### TEST-12 A surviving mutant gets a test or a reasoned skip

- Rule: On changed lines in a unit with `core = true`, each mutant (a small code change by a tool) makes a behavior test fail. An equivalent mutant gets a skip with a reason that names it. An agent never decides equivalence alone.

### TEST-13 Coverage points at gaps and is never the goal

- Rule: Use coverage to find untested lines. The only coverage checks are diff coverage and the per-unit drop limit ([QM-52 and QM-53](quality-measures.md#36-test-strength-and-input-space)).
- Checked by: `pack:diff-coverage` (report).

### TEST-09 Listed parsers have property and fuzz tests

- Rule: Give each parser of external bytes a fuzz target and a corpus replay test, and each listed module a property test. Only append to regression files and fuzz corpora.

### TEST-14 Each subcommand has CLI cases

- Rule: For each subcommand, test help, one error with its exit code, machine-readable output, `NO_COLOR` and a run without a terminal.

## 4. Keep or delete a test

Rewrite or delete a test that passes with its behavior broken. Delete a test that a stronger one at the same layer covers. Keep a test for an invariant, a fixed bug, an API contract or a protocol rule until its replacement merges.
