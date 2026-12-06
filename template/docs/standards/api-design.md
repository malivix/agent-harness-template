# API design

Status: **Decided**
Owner: the owner
Date: 2026-12-05

How public items are named, typed and grown. Only the owner changes a rule. The language's own API guidelines come from the pack supplement (the Rust API Guidelines in the rust pack). Breaking changes: [compatibility.md](compatibility.md).

## 1. Scope: project units and published packages

A public item is one that another unit can name. A published package has `published = true` in `harness/architecture.toml`. Rules about published packages cover those only; the rest cover all public items in the project.

## 2. Types

### API-07 Newtypes hide their inner value

- Rule: An ID, unit or checked value is a newtype with a private field (C-NEWTYPE-HIDE), built by a checked constructor or a fallible conversion. No implicit conversion to the inner type (C-DEREF). In languages without newtypes, use the nearest form, such as a branded type.
- Checked by: `review`.

### API-08 Builders take required values up front

- Rule: Over three optional settings means a builder. Required values go in its constructor, not setters. Setters take the builder by value and return it. `build` returns a complete type, as a result type when it validates.
- Checked by: `review`.

## 3. Errors

### API-10 One registry holds every error code, and a code is never reused

- Rule: Each error code is one `contracts/error-codes.toml` row (`code`, `kind`, `status`, `since`). Errors use only the constants the pack's code generator writes from it. A code taken out of use becomes `retired` and keeps its row; it never returns with a new meaning.
- Checked by: `review`.

Form: `<area>.<snake_case_cause>`, as `auth.login_required`. `status` is `active`, `deprecated` or `retired`. `kind` is one of the project's error kinds, which fixes the exit code in the `exit-codes` surface ([COMPAT-01](compatibility.md#compat-01-each-public-contract-is-listed-with-its-snapshot)). Deprecation follows [COMPAT-03](compatibility.md#compat-03-deprecate-before-you-remove).

## 4. Surface

### API-11 The public surface is small and every change shows

- Rule: Each public surface is as small as callers need. In a published package, the committed public API list (the pack's API listing tool, such as `cargo public-api` or api-extractor) changes in the code's pull request. Another unit's public type in a signature needs that unit in `public_deps`.
- Checked by: `review`.

## Rules in language packs

| ID | Pack |
| --- | --- |
| API-01 to API-06 | rust (`packs/rust/standards/api-design.md`) |
| API-09, API-12, API-13 | rust (`packs/rust/standards/api-design.md`) |
