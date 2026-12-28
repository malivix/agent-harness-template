# Rust supplement to Code design

Status: **Decided**
Owner: the owner
Date: 2026-12-05

Rust rules that add to the standards pack's `docs/standards/code.md`. Rule IDs are shared with the template and never reused. A rule marked **Proposed** is not in force. Scope: every crate, harness crates included.

## 1. Checks for template rules

The template's `pack:lint` token is the `clippy` step in this pack.

| Template rule | Rust check |
| --- | --- |
| CODE-02 | `check:clippy (too_many_lines, too_many_arguments, fn_params_excessive_bools, excessive_nesting)` |
| CODE-03 | `check:clippy (disallowed_methods)` |
| CODE-05 | `check:clippy (fn_params_excessive_bools)` |
| CODE-09 | `check:clippy (dead_code)` |
| CODE-21 | `check:clippy (disallowed_methods, disallowed_types)` from the pure-crate `clippy.toml` |
| CODE-35 | `check:clippy (missing_docs, missing_errors_doc)`, `check:doctest` |
| CODE-36 | `TODO(#123)` names a forge issue number |
| CODE-40 | `Cargo.lock` is the pin, so no `=x.y.z` requirement in a manifest |
| CODE-41 | `check:clippy (print_stdout, print_stderr, dbg_macro, disallowed_methods)`; the output module carries `#[expect]` with a reason |
| CODE-43 | each message is a static `#[error("...")]` string with named fields |
| CODE-44 | `tracing` events |
| CODE-47 | `check:clippy (if_not_else, nonminimal_bool, bool_comparison)` |

## 2. Layout

Product crates live in `crates/<prefix>-<role>/`, and the folder name equals the package name. Every product crate has an entry in `harness/architecture.toml`. Every crate inherits the workspace lint table, except the unsafe crates of CODE-37. `deny.toml` turns the layers into cargo-deny `wrappers`, so an upward edge fails `deps-policy`; the pack's `deny.toml` shows the form in a comment. Each crate with `io = false` has its own `clippy.toml`: a copy of the root plus the I/O bans (`packs/rust/files/clippy.pure-crate.toml` in the template's repository); a test keeps the copies equal.

## 3. Lint tables

The lint levels live in the root `Cargo.toml` (`[workspace.lints]`) and the limits and bans in the root `clippy.toml`. Each rule's `Checked by` line names the lints it relies on. Only these choices need a reason:

| Choice | Why |
| --- | --- |
| Every crate has `[lints] workspace = true`; `.cargo/config.toml` sets `[build] warnings = "deny"` and the `clippy` step sets `CARGO_BUILD_WARNINGS=deny` | `warn` fails like `deny`, locally and in CI. |
| `clippy::all` deny, `pedantic` warn, with a short noise allow list | Strict by default. A pedantic lint a rule names never joins the allow list. |
| Suppress with `#[expect(lint, reason = "...")]`, never `allow` | `allow_attributes` and `allow_attributes_without_reason` deny (HAR-04). |
| `indexing_slicing`, `arithmetic_side_effects`, `as_conversions`, `string_slice` allow, deny in `checked_arithmetic` crates | Parser, protocol and schema crates read outside bytes; routine code would need many expects (QM-109). |
| A crate with `unsafe = true` copies the workspace table with `unsafe_code = "deny"` | An inheriting crate cannot relax `forbid`. Each unsafe module carries `#[expect(unsafe_code, reason = "...")]`. |
| `cognitive_complexity` stays off | It counts branches; QM-15 and QM-16 measure complexity. |
| `missing_docs_in_private_items` stays off | A presence gate invites docs that echo the name. |
| `rustfmt.toml`: `style_edition = "2024"`, `max_width = 100`, `newline_style = "Unix"` | Stable rustfmt only. |

## 4. Rules

### CODE-07 Match every case

- Rule: A `match` on a workspace enum lists every variant, with no `_` arm.
- Checked by: `check:clippy (wildcard_enum_match_arm)`.

### CODE-45 No new macro without a listed reason

- Rule: A new `macro_rules!` definition needs an entry in the macro allow list, with a reason that a function or a generic cannot do the job. Standard macros such as `vec!` and `format!` need none. A proc-macro crate needs its own `harness/architecture.toml` entry.
- Checked by: `review`.

### CODE-13 Module files

- Rule: No `mod.rs` files. A module `foo` with children is `foo.rs` plus a `foo/` folder. `lib.rs` declares modules and re-exports the public surface, and holds no logic. A file holds one public type or one function family.
- Checked by: `check:clippy (mod_module_files)`, `review`.

### CODE-14 Small public surface

- Rule: An item is private unless another module uses it. Use `pub(crate)` before `pub`. A public item has a doc comment.
- Checked by: `check:clippy (unreachable_pub, missing_docs)`.

### CODE-15 Typed errors in library crates

- Rule: A library crate returns its own error enum, built with `thiserror` and named for what failed, as in `ConfigError`. Each variant is one cause, keeps its source with `#[source]`, and carries the values a fix needs. Only an error enum in a published crate carries `#[non_exhaustive]` (API-05); inside the workspace they stay exhaustive.
- Checked by: `review`.

### CODE-16 anyhow only at the top

- Rule: `anyhow` is allowed in binary crates and harness crates only. `Box<dyn Error>` is not allowed anywhere.
- Checked by: `review`.

### CODE-17 No panics outside tests

- Rule: No `unwrap`, `expect`, `panic!`, `todo!`, `unimplemented!` or `std::process::exit` outside tests. Index a slice only where the bound is proven, with an `#[expect]` that says why.
- Checked by: `check:clippy (unwrap_used, expect_used, panic, todo, unimplemented, exit)`.

`allow-panic-in-tests` exempts `panic!` only, so `todo!`, `unimplemented!` and `unreachable!` also fail in tests. Outside `checked_arithmetic` crates, clippy does not check the slice sentence.

### CODE-23 Generic or dyn

- Rule: Use `dyn Trait` at the composition root and for lists of plug-ins. Use a generic parameter on a hot path. Pick one per port and keep it.
- Checked by: `review`.

### CODE-24 No runtime in the core

- Rule: Pure-layer crates do not depend on an async runtime. A core `async fn` uses only `core` and `std` futures. No lock guard lives across an `.await`.
- Checked by: `check:clippy (await_holding_lock)`, `review`.

## 5. Unsafe code

### CODE-37 Unsafe only in named crates

- Rule: `unsafe` appears only in crates marked `unsafe = true` in `harness/architecture.toml`. Only the owner adds a crate to that list.
- Checked by: `check:unsafe-scope`.

### CODE-38 Each unsafe block has a proof

- Rule: An unsafe block holds one unsafe operation and a `// SAFETY:` comment that states the invariant it relies on. A safe wrapper checks its inputs before the block. The module carries `#[expect(unsafe_code, reason = "...")]`.
- Checked by: `check:clippy (undocumented_unsafe_blocks, multiple_unsafe_ops_per_block, unnecessary_safety_comment)`.

### CODE-39 Unsafe crates run under Miri

- Rule: Each unsafe crate has tests for every safe wrapper, and they pass under Miri.
- Checked by: `review`.
