# Design

Status: **Proposed**
Owner: the owner
Date: 2026-12-05

The owner has not approved this file. Each rule describes only what the pack's lints check.

## 1. Design records

A design record is an ADR or the Design section of a plan ([docs.md](docs.md)).

### 1.1 Design triggers

| ID | Trigger |
| --- | --- |
| T1 | A new or removed project package |
| T2 | A new or removed normal or build edge between project units, or a changed `layer` value |
| T5 | A new feature flag key in a project manifest |
| T6 | A unit newly marked `unsafe = true` |

## 2. Rules

### DES-13 Keys from outside input use the std hasher

- Rule: Use the standard library's seeded hasher for a map or set with keys from outside the project. For the project's own keys, a custom hasher needs a suppression whose reason starts with `internal keys:`.
- Checked by: `pack:lint`, `review`.

### DES-14 Output never depends on hash order

- Rule: Take output and wire data from an ordered map or a sorted list. Any other loop over a hash map or set needs a suppression whose reason starts with `order free:`.
- Checked by: `pack:lint`, `review`.

### DES-17 No linear call per item, unless a named bound allows it

- Rule: Never insert into or remove from the middle of a list or string for each item of a collection. Use a deque, a swap removal, an in-place filter, a map or a set.
- Checked by: `pack:lint`, `review`.

A bounded call in a loop has a suppression with the reason `bound: MAX_X`, a constant. A single call outside a loop has the reason `once:`.

### DES-20 Size arithmetic is checked and limits are tested at the edge

- Rule: Use a checked conversion or a wider type for sizes, counts and indexes, never a lossy cast. Use the language's midpoint operation, never `(a + b) / 2`.
- Checked by: `pack:lint`.

### DES-21 Outside input never reaches a worst case without a cap

- Rule: Build each regular expression once, outside loops.
- Checked by: `pack:lint`.
