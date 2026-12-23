# Code design

Status: **Decided**
Owner: the owner
Date: 2026-12-05

These rules apply to every project unit, including harness code. The pack supplement lists the lints of `pack:lint`.

## Units

### CODE-01 One job per unit

- Rule: Give each function and module one job that a sentence without "and" can describe, and each package one theme. Put branches in the caller and the loop in a function that takes a batch.

### CODE-02 Size limits

- Rule: Keep functions, arguments, nesting and Booleans within [QM-10 to QM-12](quality-measures.md#32-size-and-complexity), files within QM-14 and types within the pack's limit (QM-13 in Rust).
- Checked by: `pack:lint`, `review`.

### CODE-03 Decide in the core, act in the shell

- Rule: Make decisions in code without I/O. The shell reads input, calls the core and carries out the result. The core takes the clock, random values and environment as arguments.
- Checked by: `pack:lint`, `review`.

### CODE-04 Split only to hide something

- Rule: A new function, module or package hides real work behind a smaller interface. Never add a one-line helper with one caller. Merge units that a reader must read together.

### CODE-05 Meaning in types

- Rule: Parse untrusted input once, at the edge, into a precise type. Give each ID, unit and checked value its own type. Use an enum for an outcome or a mode, never a bool or a number code.
- Checked by: `pack:lint`, `review`.

### CODE-06 State is one enum

- Rule: Represent a state machine with one enum. Never keep two flags that can disagree.

### CODE-08 Bound everything

- Rule: Each queue, buffer, input length, retry loop and wait has a named limit. At the limit, return a typed error.

### CODE-09 No code without a caller

- Rule: Never add an option, interface, generic parameter or feature flag for future use.
- Checked by: `pack:lint`, `review`.

### CODE-10 No copies that drift

- Rule: Before you write a function, search for one that does the job. Never copy a function body.

### CODE-46 Keep branching low

- Rule: Keep functions within QM-15 and QM-16. Return early or split the work. Never hide branches in closures, combinator chains, lookup tables or macros.

### CODE-47 State conditions positively

- Rule (**Proposed**): Test the positive case first in an `if` with an `else`, and keep `not`, `no` and `disable` out of Boolean names. A guard clause can test a negation.
- Checked by: `pack:lint`, `review`.

### CODE-12 Dependencies point down

- Rule: A unit depends only on units in its own layer or lower layers of `harness/architecture.toml`. Never create cycles.
- Checked by: `pack:deps-policy`, `review`.

That file lists the layers, lowest first (for example types, core, ports, adapters, faces, bin), and these keys of each unit.

| Key | Meaning |
| --- | --- |
| `layer` | One of `layers` |
| `io` | `false` marks a pure unit. |
| `core` | `true` adds mutation and diff coverage. |
| `unsafe` | `true` allows unsafe features. Only the owner sets it. |
| `parsers`, `property_required` | Fuzz targets, and module paths that need property tests (TEST-09) |
| `checked_arithmetic` | `true` turns on the arithmetic and indexing lints. |

### CODE-20 Ports live with their user

- Rule: Define a port (an interface the core needs) in the unit that calls it. An adapter unit implements it. An exception needs an ADR.
- Checked by: `pack:deps-policy`, `review`.

### CODE-21 Real I/O only in adapters

- Rule: Filesystem, network, process, environment and clock calls appear only in adapter, face and bin units.
- Checked by: `pack:lint`, `review`.

### CODE-22 Wiring in the binary

- Rule: The bin unit only builds the adapters and passes them to the core.

## Errors and output

### CODE-18 Errors a person or agent sees

- Rule: Each error that reaches a user or agent has a stable code (API-10), the problem and the corrective step.

### CODE-19 Handle an error once

- Rule: Either return an error with added context or log it and recover. Never both.

### CODE-41 One module writes to stdout and stderr

- Rule: Each face unit (a CLI or a server front end) has one output module, with a reasoned suppression of the print lints. Only data goes to stdout. Logs and progress go to stderr.
- Checked by: `pack:lint`.

### CODE-43 Error text follows one style

- Rule: Start with a lowercase letter, omit the final period and put names and values in backticks. Give the fix on a separate help line. Never ask "did you mean".

### CODE-44 Log events use a literal message and listed fields

- Rule: A log message is a literal without format arguments. Values go in named snake_case fields listed in `harness/log-fields.toml`. The names `token`, `password`, `secret`, `authorization` and `cookie` are never fields.

## Names and comments

### CODE-25 Names are words

- Rule: Use full English words. The only short forms are `id`, `io`, `url`, `http`, `json`, `cli`, `sdk`, `api`, `ms` and the index `i`. Only the owner extends this list.

The unit comes last, as in `timeout_ms`. A Boolean starts with `is_`, `has_` or `can_`.

### CODE-26 One name per thing

- Rule: Use the same name for a concept in code, docs, CLI output and errors. Package names follow the pattern in `ARCHITECTURE.md`.

### CODE-34 Comments say why

- Rule: A comment gives a reason, a limit, an invariant or a source that the code cannot show. Never restate the next line or write change history.

### CODE-35 Public items have docs

- Rule: Each public item has a doc comment that states what it does and what it returns on error. Doc examples compile and pass.
- Checked by: `pack:lint`, `pack:doctest`.

### CODE-36 TODO names an issue

- Rule: A `TODO` or `FIXME` names an issue, as in `TODO(#123)`.

## Dependencies and tests

### CODE-40 A dependency needs a row

- Rule: Prefer the standard library. Give each new direct dependency an [allowlist row](security.md#41-the-allowlist-row) with a reason. Manifests hold version ranges and the lockfile pins exact versions.

### CODE-28 A new test fails first

- Rule: Show that each new test fails without the change. A bug fix commit carries a `Fails-first:` trailer with the command and the failing output line.
- Checked by: `commits` (report), `review`.

### CODE-27 Test what a caller sees

- Rule: See [TEST-06](testing.md#test-06-one-behavior-per-test-at-the-lowest-layer-that-shows-it).

### CODE-29 Fakes, not mocks

- Rule: See [TEST-07](testing.md#test-07-a-fake-passes-the-real-adapters-contract-suite).

### CODE-30 Deterministic tests

- Rule: See [TEST-10](testing.md#test-10-a-flaky-test-is-a-defect).

### CODE-31 The right kind of test

- Rule: See [the table of kinds](testing.md#2-layers-and-kinds) and [TEST-09](testing.md#test-09-listed-parsers-have-property-and-fuzz-tests).

### CODE-32 Changing a test needs a reason

- Rule: See [TEST-03](testing.md#test-03-never-weaken-a-test-to-get-green).

### CODE-33 No surviving mutants in core crates

- Rule: See [TEST-12](testing.md#test-12-a-surviving-mutant-gets-a-test-or-a-reasoned-skip).
