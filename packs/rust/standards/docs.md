# Rust supplement to Docs

Status: **Decided**
Owner: the owner
Date: 2026-12-05

Rust rules that add to the standards pack's `docs/standards/docs.md`. Rule IDs are shared with the template and never reused. This file installs next to the template standards when the rust pack is on.

## 1. Rustdoc

The public item docs that CODE-35 requires:

| Part | When | Content |
| --- | --- | --- |
| Summary line | always | One present-tense sentence, at most 80 characters, saying what the item does |
| `# Errors` | returns `Result` | Each error kind and when |
| `# Panics` | can panic | The condition |
| `# Safety` | `unsafe fn` or `unsafe trait` | What the caller must uphold |
| `# Examples` | public library functions and types | A doc test; `no_run` only for network examples |
| Links | any item mention | An intra-doc link, as in ``[`Catalog`]`` |
| Crate docs | each `lib.rs` | Contents, layer, main entry types |

### DOC-08 Public items follow the rustdoc format

- Rule: Each public item's doc comment has the parts the table requires for it.
- Checked by: `doctest`, `clippy (missing_errors_doc, missing_panics_doc, missing_safety_doc)`, `review`.

## 2. Comments

### DOC-12 Comments use the line form

- Rule: **Proposed**: plain comments use `//`, doc comments `///` or `//!`; no block comments outside `vendor/` and generated files. DOC-11's marker is `// code-comment: <reason>`.
