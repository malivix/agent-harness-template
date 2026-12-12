# API design

Status: **Decided**
Owner: the owner
Date: 2026-12-05

These rules cover public names, types and changes. Only the owner changes a rule. Each pack supplement gives the API guidelines for its language, such as the Rust API Guidelines. See [compatibility.md](compatibility.md) for breaking changes.

## 1. Scope: project units and published packages

A public item is an item that another unit can name. A published package has `published = true` in `harness/architecture.toml`. Rules for published packages apply only to those packages. All other rules apply to all public items.

## 2. Types

### API-07 Newtypes hide their inner value

- Rule: Use a newtype with a private field for an ID, unit or checked value (C-NEWTYPE-HIDE). Use a checked constructor or a fallible conversion. Never allow implicit conversion to the inner type (C-DEREF).
- Checked by: `review`.

In languages without newtypes, use the closest equivalent, such as a branded type.

### API-08 Builders take required values up front

- Rule: Use a builder for more than three optional settings. Pass required values only to the constructor. Setters take the builder by value and return it.
- Checked by: `review`.

The `build` method returns a complete type. If it validates the input, use a result type.

## 3. Errors

### API-10 One registry holds every error code, and a code is never reused

- Rule: Give each error code one row in `contracts/error-codes.toml` with `code`, `kind`, `status` and `since`. Use only the constants that the code generator in the pack creates from these rows.
- Checked by: `review`.

When you take a code out of use, mark it `retired` and keep its row. Never reuse the code with a new meaning.

Use the form `<area>.<snake_case_cause>`, as in `auth.login_required`. Set `status` to `active`, `deprecated` or `retired`. Set `kind` to a project error kind. The kind determines the exit code in the `exit-codes` surface ([COMPAT-01](compatibility.md#compat-01-each-public-contract-is-listed-with-its-snapshot)). Follow [COMPAT-03](compatibility.md#compat-03-deprecate-before-you-remove) for deprecation.

## 4. Surface

### API-11 The public surface is small and every change shows

- Rule: Keep each public surface as small as callers need. If a signature uses a public type from another unit, list that unit in `public_deps`.
- Checked by: `review`.

For a published package, update the committed public API list in the same pull request as the code. Use the listing tool from the pack, such as `cargo public-api` or api-extractor.

## Rules in language packs

| ID | Pack |
| --- | --- |
| API-01 to API-06 | rust (`packs/rust/standards/api-design.md`) |
| API-09, API-12, API-13 | rust (`packs/rust/standards/api-design.md`) |
