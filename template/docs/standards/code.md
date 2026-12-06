# Code design

Status: **Decided**
Owner: the owner
Date: 2026-12-05

Scope: every unit of the project, harness code included. Only the owner changes a rule. A rule marked **Proposed** is not in force. Rule format: [README.md](README.md#rule-format). Numbers: [quality-measures.md](quality-measures.md). A `pack:lint` token means the pack's lint step; the pack supplement for this file names the exact lints.

## Single-purpose units

### CODE-01 One job per unit

- Rule: A function and a module each do one job that one sentence without "and" states. A package has one theme that a short noun phrase names; a package whose theme needs two phrases is split. A function works at one level: branches go in the caller, the loop goes in a callee that takes a batch.
- Checked by: `review`.

### CODE-02 Size limits

- Rule: A function, its argument list, its nesting, its bool parameters, a struct's bool fields and its types stay within the limits of [QM-10 to QM-12](quality-measures.md#32-size-and-complexity) and the pack's type-complexity row (QM-13 in the rust pack). A file stays within the lengths of QM-14.
- Checked by: `pack:lint`, `review`.

### CODE-03 Decide in the core, act in the shell

- Rule: Decisions live in code with no I/O. The shell reads input, calls the core and carries out what the core returns. The core gets the clock, random values and the environment as arguments.
- Checked by: `pack:lint`, `review`.

### CODE-04 Split only to hide something

- Rule: A new function, module or package hides real work behind a smaller interface. No one-line helper with one caller. Merge two units that a reader can only follow together.
- Checked by: `review`.

### CODE-05 Meaning in types

- Rule: Parse untrusted input once, at the edge, into a precise type. Give each ID, unit and checked value its own type. Use an enum for an outcome or a mode, never a bool or a number code.
- Checked by: `pack:lint`, `review`.

### CODE-06 State is one enum

- Rule: Keep a state machine in one enum with one variant per state. Never keep two flags that can disagree.
- Checked by: `review`.

### CODE-08 Bound everything

- Rule: Each queue, buffer, input length, retry loop and wait has a named limit. At the limit, return a typed error.
- Checked by: `review`.

### CODE-09 No code without a caller

- Rule: Write only what the goal needs. No option, interface, generic parameter or feature flag for a future use.
- Checked by: `pack:lint`, `review`.

### CODE-10 No copies that drift

- Rule: Before you write a function, search for one that does the job. Never copy a function body.
- Checked by: `review`.

### CODE-46 Keep branching low

- Rule: A function stays within the cyclomatic and cognitive limits of [QM-15 and QM-16](quality-measures.md#32-size-and-complexity). Fix a breach with early returns or a split at a real seam (CODE-04), never by moving branches into closures, combinator chains, lookup tables or macros.
- Checked by: `review`.

### CODE-47 State conditions positively

- Rule (**Proposed**): Write a condition in its positive form; an `if` with an `else` tests the positive case first. A bool name has no negative word such as `not`, `no` or `disable`. A guard clause that exits early may test a negation.
- Checked by: `pack:lint`, `review`.

## Units and modules

### CODE-12 Dependencies point down

- Rule: The layers, lowest first, are the ones `harness/architecture.toml` lists (for example types, core, ports, adapters, faces and bin). A unit depends only on its own layer or a lower one. No cycles. A port interface sits in the unit that calls it (CODE-20).
- Checked by: `pack:deps-policy`, `review`.

### harness/architecture.toml

The file lists the layers and each project unit with its layer and flags. The pack turns the layers into its dependency checker's rules, so an upward edge fails `deps-policy`, and adds the I/O bans to each unit with `io = false`.

| Unit key | Meaning |
| --- | --- |
| `layer` | One of `layers`. |
| `io` | `false` marks a pure unit (such as types, core, ports). |
| `core` | `true` puts the unit in the mutation and diff coverage scope. |
| `unsafe` | `true` allows the language's unsafe or escape features. Only the owner sets it. |
| `parsers` | Fuzz target names; each needs a fuzz target and a corpus replay test (TEST-09). |
| `property_required` | Module paths that need property tests (TEST-09). |
| `checked_arithmetic` | `true` turns on the pack's checked arithmetic and indexing lints. |

## Errors

### CODE-18 Errors a person or agent sees

- Rule: Each error that reaches a user or an agent has a stable code string, what went wrong, and the step that fixes it. A code never changes meaning. CODE-43 sets the text style; [API-10](api-design.md#api-10-one-registry-holds-every-error-code-and-a-code-is-never-reused) owns the code registry.
- Checked by: `review`.

### CODE-19 Handle an error once

- Rule: Either return an error with added context or log it and recover. Never both.
- Checked by: `review`.

## Ports and adapters

A port is an interface the core needs, such as a clock. An adapter implements it with real I/O in an outer unit.

### CODE-20 Ports live with their user

- Rule: Define a port interface in the unit that calls it and implement it in an adapter unit. No shared "interfaces" unit. An ADR names each exception.
- Checked by: `pack:deps-policy`, `review`.

### CODE-21 Real I/O only in adapters

- Rule: Filesystem, network, process, environment and clock calls appear only in adapter, face and bin units. Pure units have `io = false`.
- Checked by: `pack:lint`, `review`.

### CODE-22 Wiring in the binary

- Rule: The bin unit builds the adapters and passes them to the core. It holds no other logic.
- Checked by: `review`.

## Names

### CODE-25 Names are words

- Rule: Use full English words. Allowed short forms: `id`, `io`, `url`, `http`, `json`, `cli`, `sdk`, `api`, `ms`, and `i` for an index; the project adds to this list here, by an owner decision. Put the unit last, as in `timeout_ms`. A function name is a verb, a type name a noun. A bool starts with `is_`, `has_` or `can_`, in the language's naming case.
- Checked by: `review`.

### CODE-26 One name per thing

- Rule: Use the same name for a concept in code, docs, CLI output and errors. Package names follow one pattern that `ARCHITECTURE.md` states.
- Checked by: `review`.

## Tests

[testing.md](testing.md) owns the test rules. CODE-28 lives here; the others point to their home.

### CODE-27 Test what a caller sees

- Rule: See [TEST-06](testing.md#test-06-one-behavior-per-test-at-the-lowest-layer-that-shows-it).
- Checked by: `review`.

### CODE-28 A new test fails first

- Rule: Show that each new test fails without the change. A bug fix commit carries a `Fails-first:` trailer with the command and the failing output line.
- Checked by: `check:commits` (report), `check:fails-first` (report), `review`.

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

Doc comment format: [docs.md](docs.md) and the pack supplement.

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

Deny policy, cooldown and build-time code: [security.md](security.md).

### CODE-40 A dependency needs a row

- Rule: A new direct dependency, in any manifest, has a row in `harness/allowlist.toml` with a reason ([row format](security.md#41-the-allowlist-row)). The lockfile is the pin, so manifests use ranged requirements, not exact pins. Prefer the standard library when it does the job.
- Checked by: `review`.

## Output and logs

Agents and scripts read stdout, the exit code and error text, so all three stay stable. Formats: the output section of [architecture.md](../architecture/architecture.md).

### CODE-41 One module writes to stdout and stderr

- Rule: Each face unit (a CLI, a server front end) has one output module that writes to stdout and stderr, with a suppression and a reason for the print lints. stdout carries data only: command results, machine-readable output and protocol frames. Logs and progress go to stderr.
- Checked by: `pack:lint`.

### CODE-43 Error text follows one style

- Rule: An error message that a user or agent sees starts lowercase and has no final period. Names and values sit in backticks. A separate help line gives the fix. The message never asks a question such as "did you mean". Write each message as a static string with named fields. Every error variant that reaches the binary has a help text.
- Checked by: `review`.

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
| CODE-42 | One product's exit code table; the `exit-codes` surface of COMPAT-01 covers the idea. |

## Retired IDs

IDs are never reused ([STD-01](README.md#std-01-one-prefix-per-file-ids-never-reused)).

| ID | Title | Why |
| --- | --- | --- |
| CODE-48 | Plain output off a terminal | Proposed, never approved, and no plan or ADR named it. |
| CODE-49 | Text is UTF-8 English, and paths stay OS strings | Proposed, never approved, and no plan or ADR named it. |
