# API design

Status: **Decided**
Owner: the owner
Date: 2026-12-05

These rules cover every item that another unit can name. See [compatibility.md](compatibility.md) for breaking changes.

### API-07 Newtypes hide their inner value

- Rule: Use a newtype with a private field and a checked constructor for an ID, unit or checked value. Never convert it implicitly to the inner type. Without newtypes in the language, use the closest form, such as a branded type.

### API-08 Builders take required values up front

- Rule: Use a builder for more than three optional settings. The constructor takes the required values, each setter takes and returns the builder, and `build` returns a complete type or a result.

### API-10 One registry holds every error code, and a code is never reused

- Rule: Give each error code one row in `contracts/error-codes.toml` with `code`, `kind`, `status` and `since`. Use only the constants that the pack's generator makes from these rows.

The form is `<area>.<snake_case_cause>`, as in `auth.login_required`. The `kind` sets the exit code. The `status` is `active`, `deprecated` or `retired`, and a retired row stays.

### API-11 The public surface is small and every change shows

- Rule: Keep each public surface as small as callers need. List a unit in `public_deps` when a signature uses its public type.

For a package with `published = true` in `harness/architecture.toml`, update the committed public API list in the same pull request.
