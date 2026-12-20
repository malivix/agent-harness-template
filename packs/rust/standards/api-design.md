# Rust supplement to API design

Status: **Decided**
Owner: the owner
Date: 2026-12-05

Rust rules that add to the standards pack's `docs/standards/api-design.md`. Rule IDs are shared with the template and never reused. Checklist IDs such as C-CONV come from the [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/checklist.html).

## 1. Scope

A public item is marked `pub` and another crate can name it. API-05 and API-06 cover published crates only; the rest cover all workspace public items. Workspace enums stay exhaustive (CODE-07); only published-crate items get `#[non_exhaustive]`.

| Template rule | Rust check |
| --- | --- |
| API-07 | conversions through `TryFrom`; no `Deref` to the inner type |
| API-08 | `check:clippy (return_self_not_must_use)` |
| API-11 | `cargo public-api` list; `public_deps` in `harness/architecture.toml` |

## 2. Names and conversions

### API-01 Names follow the API Guidelines

- Rule: Types and traits `UpperCamelCase`, all else `snake_case` (C-CASE). Cheap borrow `as_`, costly copy `to_`, consuming `into_` (C-CONV). No `get_` getter prefix (C-GETTER). Iterators are `iter`, `iter_mut`, `into_iter` (C-ITER). No filler such as `use-` or `with-` in a feature name (C-FEATURE).
- Checked by: `check:clippy (wrong_self_convention, should_implement_trait, iter_without_into_iter)`, `review`.

### API-02 Conversions use the standard traits

- Rule: Write `impl From<A> for B`, never `impl Into<B> for A`. Fallible is `TryFrom`, never a panicking `From`. Infallible is `From`, never `TryFrom` with `Infallible`. A string parse is `FromStr`, a borrowed view `AsRef`.
- Checked by: `check:clippy (from_over_into, infallible_try_from, fallible_impl_from)`.

### API-03 must_use where a dropped value is a bug

- Rule: `#[must_use]` marks pure functions, builder methods returning `Self`, guard types and handle types, with a reason string when the risk is not plain.
- Checked by: `check:clippy (must_use_candidate, return_self_not_must_use, double_must_use, must_use_unit)`.

## 3. Types

### API-04 Public types implement the common traits

- Rule: A public type implements `Debug`, plus `Clone`, `PartialEq`, `Eq`, `Hash`, `Default`, `Display` where sensible (C-COMMON-TRAITS). A secret holder hand-writes a masked `Debug` (SEC-03). Public types are `Send` and `Sync` unless their purpose forbids it, asserted by the ASYNC-08 test.
- Checked by: `check:clippy (missing_debug_implementations)`, `check:test`, `review`.

### API-05 Published types can grow

- Rule: In a published crate, a public struct has private fields unless it is plain data listed in `harness/api.toml` (C-STRUCT-PRIVATE). A public enum or struct that can gain a variant or field gets `#[non_exhaustive]` when first made public.
- Checked by: `review`.

### API-06 Traits that outside code never implements are sealed

- Rule: In a published crate, a public trait only the project implements has a private supertrait in a private module, and its doc says it is sealed. A trait for outside implementations is listed as open in `harness/api.toml`.
- Checked by: `review`.

## 4. Errors

### API-09 Error types are complete and documented

- Rule: A public error type implements `std::error::Error`, `Display`, `Debug`, `Send`, `Sync` and `'static` (C-GOOD-ERR), and its `source` chain keeps the cause. A public function returning `Result` has an `# Errors` doc section; one that can panic has `# Panics`.
- Checked by: `check:clippy (missing_errors_doc, missing_panics_doc)`, `check:test`.

## 5. Features

### API-12 Features only add

- Rule: A Cargo feature only adds code. None removes, disables or changes behavior, excludes another, or moves existing public code behind it. To support less, add a positive feature such as `std`. Removing a feature is major.
- Checked by: `review`.

### API-13 Every feature combination builds and passes tests

- Rule: Each crate builds with no default features, each feature alone, and every combination up to the QM-08 powerset depth. Tests run with default and with all features.
- Checked by: `review`.
