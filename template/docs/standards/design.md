# Design

Status: **Proposed**
Owner: the owner
Date: 2026-12-05

The owner has not approved this file. Only the owner changes a rule. DES-13, DES-14, DES-17, DES-20 and DES-21 stay Proposed; each states only what the pack's lint checks, and the pack turns those lints on. The pack supplement holds the rest of the Proposed design rules. The tables are guidance.

## 1. Design records

A design record is an ADR in `docs/decisions/` or the Design section of a plan. ADR and plan formats: [docs.md](docs.md).

### 1.1 Design triggers

| ID | Trigger |
| --- | --- |
| T1 | A new or removed project package |
| T2 | A new or removed normal or build edge between project units, or a changed `layer` value |
| T5 | A new feature flag key in a project manifest |
| T6 | A unit newly marked `unsafe = true` |

## 2. Design patterns

| Use case | Pick | Else |
| --- | --- | --- |
| Swappable primitives (IDs, units) | Newtype, private field, checked constructor ([API-07](api-design.md#api-07-newtypes-hide-their-inner-value)) | Never a plain type alias |
| Fixed step order known at compile time, costly misuse | Typestate, each step consumes the value | Run-time or stored state: enum ([CODE-06](code.md#code-06-state-is-one-enum)) |
| Many optional settings | Builder ([API-08](api-design.md#api-08-builders-take-required-values-up-front)) | Few fields: constructor or default |
| One swappable operation | Function parameter | Several methods or state: interface |
| Closed set of cases | Enum and a match over every case | Open plug-ins: interface object |
| Release on every exit path | Scoped guard | Fallible cleanup: an explicit `close` |
| Thread-shared plain data, short sections | A mutex or an atomic | Async I/O or strict order: actor |
| Swap an I/O technology | Port and adapter ([CODE-20](code.md#code-20-ports-live-with-their-user)) | Pure logic |

## 3. Data structures

Speed: [performance.md](performance.md). Outside input means bytes the project did not make: config, wire messages, upstream replies, names from outside.

### DES-13 Keys from outside input use the std hasher

- Rule: A hash map or set keyed by outside input uses the standard library's default, seeded hasher. A custom hasher holds only keys the project makes itself, with a suppression whose reason starts `internal keys:`.
- Checked by: `pack:lint`, `review`.

### DES-14 Output never depends on hash order

- Rule: A loop over a hash map or set carries a suppression whose reason starts `order free:`. Data that reaches output or a wire message comes from an ordered map or a sorted list.
- Checked by: `pack:lint`, `review`.

## 4. Algorithms

### 4.1 Terms

| Term | Meaning |
| --- | --- |
| linear call | An insert into or removal from the middle of a list or string. |
| bound reason | A suppression reason `bound: MAX_X` naming a constant. |
| limit const | A constant named `MAX_*`, `MIN_*` or `*_LIMIT`. |

### DES-17 No linear call per item, unless a named bound allows it

- Rule: Code never makes a linear call once per item of a collection; use a deque, a swap removal, a filter in place, a map or a set. A use inside a loop carries a suppression with a `bound: MAX_X` reason; a single use outside a loop carries a `once:` reason.
- Checked by: `pack:lint`, `review`.

### DES-20 Size arithmetic is checked and limits are tested at the edge

- Rule: No lossy cast on sizes, counts and indexes; use a checked conversion or a wider type. Compute a midpoint with the language's overflow-safe midpoint, not `(a + b) / 2`.
- Checked by: `pack:lint`.

### DES-21 Outside input never reaches a worst case without a cap

- Rule: A regex is built once, outside loops.
- Checked by: `pack:lint`.

## Rules in language packs

| ID | Pack |
| --- | --- |
| DES-07, DES-08, DES-10, DES-11 | rust (`packs/rust/standards/design.md`) |

## Retired IDs

IDs are never reused ([STD-01](README.md#std-01-one-prefix-per-file-ids-never-reused)).

| ID | Title | Why |
| --- | --- | --- |
| DES-01 | A change that hits a design trigger names its design record | Proposed, never approved, and no plan or ADR named it. |
| DES-02 | A design section names its options and the measure of each quality goal | Proposed, never approved, and no plan or ADR named it. |
| DES-03 | A decision that code can break has a fitness check that can fail | Proposed, never approved, and no plan or ADR named it. |
| DES-04 | Review judges what the checks cannot | Restated the reviewer's job, which the `review-change` skill owns. |
| DES-05 | Pick the pattern from the catalogue | The pattern table is guidance; the rule added nothing a reviewer could check. |
| DES-06 | Only smart pointers and guards implement Deref | Proposed, never approved, and no plan or ADR named it. |
| DES-09 | A trait has two implementors or a listed reason | Proposed, never approved, and no plan or ADR named it. |
| DES-12 | A collection type outside std has one recorded reason | Proposed, never approved, and no plan or ADR named it. |
| DES-15 | Keys keep their hash and equality | Default lints already fail these cases; the rule added no check. |
| DES-16 | A function in scope states its cost | Proposed, never approved, and no plan or ADR named it. |
| DES-18 | A collection handler calls a slow port once per batch | Proposed, never approved, and no plan or ADR named it. |
| DES-19 | A hand-written algorithm is listed and tested against a model | Proposed, never approved, and no plan or ADR named it. |
