# Rust supplement to Compatibility

Status: **Decided**
Owner: the owner
Date: 2026-12-05

Rust rules and forms that add to the standards pack's `docs/standards/compatibility.md`. Rule IDs are shared with the template and never reused.

## 1. Rust forms of template rules

| Template rule | Rust form |
| --- | --- |
| COMPAT-01 `api` surface | the `cargo public-api` list of each published crate |
| COMPAT-02 `api` surface | what the Cargo SemVer reference calls major or minor; raising `rust-version` is minor |
| COMPAT-03 library item | `#[deprecated(since = "...", note = "...")]`; a config key is read through `#[serde(alias)]` |
| COMPAT-06 | serde types; a missing config field uses `#[serde(default)]`, a renamed one `#[serde(alias)]`; the config schema comes from `schemars` |
| COMPAT-10 | paths join through `Path` and `PathBuf` |

## 2. Toolchain

### COMPAT-07 The pinned toolchain is the MSRV

- Rule: The MSRV the project promises is the pinned toolchain (`rust-toolchain.toml`, harness.md section 7.1). A toolchain bump raises `rust-version` in the same commit, and the changelog names the new MSRV.
- Checked by: `review`.

Rustc's own target tiers differ from the project's support tiers of COMPAT-09: the project's CI, not rustc, proves its promise for a target.
