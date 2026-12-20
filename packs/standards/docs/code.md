# Code design

Status: **Decided**
Owner: the owner
Date: 2026-12-05

These rules apply to every project unit, including harness code. Only the owner changes a rule. A rule marked **Proposed** is not in force. See the [rule format](README.md#rule-format) and [quality measures](quality-measures.md). The `pack:lint` token identifies the lint step of the pack. The supplement lists the exact lints.

## Single-purpose units

### CODE-01 One job per unit

- Rule: Give each function and module one job. Describe it in one sentence without "and".
- Checked by: `review`.

Give each package one theme that a short noun phrase can name. Split a package that needs two phrases.

Keep each function at one level. Put branches in the caller and the loop in a function that takes a batch.

### CODE-02 Size limits

- Rule: Apply [QM-10 to QM-12](quality-measures.md#32-size-and-complexity) to function size, arguments, nesting, Boolean parameters and Boolean fields in structs. Apply the type complexity limit of the pack to types (QM-13 in the Rust pack). Keep file lengths within QM-14.
- Checked by: `pack:lint`, `review`.

### CODE-03 Decide in the core, act in the shell

- Rule: Make decisions in code without I/O. The shell reads input, calls the core and carries out the result. Pass the clock, random values and environment to the core as arguments.
- Checked by: `pack:lint`, `review`.

### CODE-04 Split only to hide something

- Rule: Use a smaller interface to hide real work in a new function, module or package. Never add a one-line helper with one caller. Merge units that a reader must read together.
- Checked by: `review`.

### CODE-05 Meaning in types

- Rule: Parse untrusted input once, at the edge, into a precise type. Give each ID, unit and checked value its own type. Use an enum for an outcome or a mode, never a bool or a number code.
- Checked by: `pack:lint`, `review`.

### CODE-06 State is one enum

- Rule: Represent a state machine with one enum. Use one variant per state. Never keep two flags that can disagree.
- Checked by: `review`.

### CODE-08 Bound everything

- Rule: Each queue, buffer, input length, retry loop and wait has a named limit. At the limit, return a typed error.
- Checked by: `review`.

### CODE-09 No code without a caller

- Rule: Write only what the goal needs. Never add an option, interface, generic parameter or feature flag for future use.
- Checked by: `pack:lint`, `review`.

### CODE-10 No copies that drift

- Rule: Before you write a function, search for one that does the job. Never copy a function body.
- Checked by: `review`.

### CODE-46 Keep branching low

- Rule: Keep functions within the cyclomatic and cognitive complexity limits in [QM-15 and QM-16](quality-measures.md#32-size-and-complexity). Use early returns or split the work as CODE-04 specifies. Never move branches into closures, combinator chains, lookup tables or macros to meet the limits.
- Checked by: `review`.

### CODE-47 State conditions positively

- Rule (**Proposed**): Write positive conditions and test the positive case first in an `if` with an `else`. Keep negative words such as `not`, `no` and `disable` out of Boolean names. A guard clause that exits early can test a negation.
- Checked by: `pack:lint`, `review`.

## Units and modules

### CODE-12 Dependencies point down

- Rule: Use the layers in `harness/architecture.toml`, lowest first (for example, types, core, ports, adapters, faces and bin). A unit can depend only on units in its own layer or lower layers. Never create cycles.
- Checked by: `pack:deps-policy`, `review`.

Put the port interface in the unit that calls it (CODE-20).

### harness/architecture.toml

The file lists layers, project units and the layer and flags for each unit. The pack converts the layers into dependency rules. An upward dependency fails `deps-policy`. The pack adds I/O restrictions to each unit with `io = false`.

| Unit key | Meaning |
| --- | --- |
| `layer` | One of `layers`. |
| `io` | `false` marks a pure unit (such as types, core, ports). |
| `core` | `true` puts the unit in the mutation and diff coverage scope. |
| `unsafe` | `true` allows the language's unsafe or escape features. Only the owner sets it. |
| `parsers` | Fuzz target names. Each needs a fuzz target and a corpus replay test (TEST-09). |
| `property_required` | Module paths that need property tests (TEST-09). |
| `checked_arithmetic` | `true` turns on the pack's checked arithmetic and indexing lints. |

## Errors

### CODE-18 Errors a person or agent sees

- Rule: For each error that reaches a user or agent, give a stable code string, the problem and the corrective step. Never change the meaning of a code. Follow CODE-43 for text style and [API-10](api-design.md#api-10-one-registry-holds-every-error-code-and-a-code-is-never-reused) for the code registry.
- Checked by: `review`.

### CODE-19 Handle an error once

- Rule: Either return an error with added context or log it and recover. Never both.
- Checked by: `review`.

## Ports and adapters

A port is an interface the core needs, such as a clock. An adapter implements it with real I/O in an outer unit.

### CODE-20 Ports live with their user

- Rule: Define the port interface in the unit that calls it. Implement it in an adapter unit. Never use a shared "interfaces" unit.
- Checked by: `pack:deps-policy`, `review`.

Document each exception in an ADR.

### CODE-21 Real I/O only in adapters

- Rule: Filesystem, network, process, environment and clock calls appear only in adapter, face and bin units. Pure units have `io = false`.
- Checked by: `pack:lint`, `review`.

### CODE-22 Wiring in the binary

- Rule: The bin unit builds the adapters and passes them to the core. It holds no other logic.
- Checked by: `review`.

## Names

### CODE-25 Names are words

- Rule: Use full English words.
- Checked by: `review`.

The permitted short forms are `id`, `io`, `url`, `http`, `json`, `cli`, `sdk`, `api` and `ms`. You can also use `i` for an index. Only the owner can add short forms to this list.

Put the unit last, as in `timeout_ms`. Name a function with a verb and a type with a noun. Start a Boolean name with `is_`, `has_` or `can_` in the naming case of the language.

### CODE-26 One name per thing

- Rule: Use the same name for a concept in code, docs, CLI output and errors. Package names follow one pattern that `ARCHITECTURE.md` states.
- Checked by: `review`.

## Tests

This file defines CODE-28. See [testing.md](testing.md) for the other test rules.

### CODE-27 Test what a caller sees

- Rule: See [TEST-06](testing.md#test-06-one-behavior-per-test-at-the-lowest-layer-that-shows-it).
- Checked by: `review`.

### CODE-28 A new test fails first

- Rule: Show that each new test fails without the change. A bug fix commit carries a `Fails-first:` trailer with the command and the failing output line.
- Checked by: `check:commits` (report), `review`.

### CODE-29 Fakes, not mocks

- Rule: See [TEST-07](testing.md#test-07-a-fake-passes-the-real-adapters-contract-suite).
- Checked by: `review`.

### CODE-30 Deterministic tests

- Rule: See [TEST-10](testing.md#test-10-a-flaky-test-is-a-defect).
- Checked by: `pack:test`, `review`.

### CODE-31 The right kind of test

- Rule: See [testing.md section 2](testing.md#2-layers-and-kinds) and [TEST-09](testing.md#test-09-listed-parsers-have-property-and-fuzz-tests).
- Checked by: `review`.

### CODE-32 Changing a test needs a reason

- Rule: See [TEST-03](testing.md#test-03-never-weaken-a-test-to-get-green).
- Checked by: `check:test-integrity` (report), `check:commits` (report).

### CODE-33 No surviving mutants in core crates

- Rule: See [TEST-12](testing.md#test-12-a-surviving-mutant-gets-a-test-or-a-reasoned-skip).
- Checked by: `review`.

## Comments

See [docs.md](docs.md) and the pack supplement for the doc comment format.

### CODE-34 Comments say why

- Rule: A comment gives a reason, a limit, an invariant or a source that the code cannot show. Never restate the next line or write change history.
- Checked by: `review`.

### CODE-35 Public items have docs

- Rule: Each public item has a doc comment that states what it does and what it returns on error. Doc examples compile and pass.
- Checked by: `pack:lint`, `pack:doctest`.

### CODE-36 TODO names an issue

- Rule: A `TODO` or `FIXME` comment names an issue in the project's tracker, as in `TODO(#123)`.
- Checked by: `review`.

## Dependencies

See [security.md](security.md) for the deny policy, cooldown and build-time code.

### CODE-40 A dependency needs a row

- Rule: For each new direct dependency in any manifest, add a row with a reason to `harness/allowlist.toml` ([row format](security.md#41-the-allowlist-row)). Use version ranges in manifests. The lockfile pins exact versions.
- Checked by: `review`.

Prefer the standard library when it meets the need.

## Output and logs

Agents and scripts depend on stable stdout, exit codes and error text. See the output section of [architecture.md](../architecture/architecture.md) for the formats.

### CODE-41 One module writes to stdout and stderr

- Rule: Give each face unit (a CLI or a server front end) one output module for stdout and stderr. Include a suppression and a reason for the print lints.
- Checked by: `pack:lint`.

Send only data to stdout, including command results, machine-readable output and protocol frames. Send logs and progress to stderr.

### CODE-43 Error text follows one style

- Rule: Start an error message for a user or agent with a lowercase letter. Omit the final period. Enclose names and values in backticks.
- Checked by: `review`.

Give the fix on a separate help line. Never ask a question such as "did you mean". Use a static string with named fields. Supply help text for every error variant that reaches the binary.

### CODE-44 Log events use a literal message and listed fields

- Rule: Each log event has a literal message with no format arguments. Values go in named snake_case fields listed in `harness/log-fields.toml`. The names `token`, `password`, `secret`, `authorization` and `cookie` never appear as fields.
- Checked by: `review`.

## Rules in language packs

| ID | Pack |
| --- | --- |
| CODE-07, CODE-45 | rust (`packs/rust/standards/code.md`) |
| CODE-13 to CODE-17 | rust (`packs/rust/standards/code.md`) |
| CODE-23, CODE-24 | rust (`packs/rust/standards/code.md`) |
| CODE-37 to CODE-39 | rust (`packs/rust/standards/code.md`) |

## Not in the template

| ID | Why |
| --- | --- |
| CODE-11 | One product's workspace layout and crate naming. The pack supplement states a generic layout. |
| CODE-42 | One product defined its own exit code table. The `exit-codes` surface of COMPAT-01 covers this contract. |

## Retired IDs

IDs are never reused ([STD-01](README.md#std-01-one-prefix-per-file-ids-never-reused)).

| ID | Title | Why |
| --- | --- | --- |
| CODE-48 | Plain output off a terminal | Proposed, never approved, and no plan or ADR named it. |
| CODE-49 | Text is UTF-8 English, and paths stay OS strings | Proposed, never approved, and no plan or ADR named it. |
