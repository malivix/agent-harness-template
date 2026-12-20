# Rust supplement to Security and dependencies

Status: **Decided**
Owner: the owner
Date: 2026-12-05

Rust rules and tool notes that add to the standards pack's `docs/standards/security.md`. Rule IDs are shared with the template and never reused.

## 1. Tools for the template rules

| Template rule | Rust form |
| --- | --- |
| SEC-05 | `Cargo.lock` is committed, and every cargo call carries `--locked`. `deny.toml` holds the policy, with no `allow-git` entry; every crate comes from crates.io. `cargo update` runs only with `--precise` for one crate, or as `cargo update --offline --workspace` to add a workspace crate's edge to a dependency that has an allowlist row and is already in `Cargo.lock`. |
| SEC-06 | `.cargo/config.toml` sets `[registry] global-min-publish-age`; Cargo 1.99 and earlier ignore it. `CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE` appears in no committed file. |
| SEC-07 | A crate with a build script or proc macro is in the allowlist `build_time` list; a crate with a build script is also in `deny.toml` `allow-build-scripts`. A `[[bans.build.bypass]]` entry is an SEC-08 exception. |
| SEC-10 | Kingfisher installs as a pinned binary, never by its crates.io name. |
| SEC-11 | Release binaries are built with `cargo auditable`. |

## 2. Supply-chain escape hatches

| Tool | Hatch |
| --- | --- |
| cargo-deny | `[advisories] ignore`, `[bans] skip` and `skip-tree`, `[[bans.build.bypass]]`, `[licenses] exceptions` and `clarify`, `[sources] allow-git` |
| cargo-audit | `--ignore <ID>` and its config ignore list |
| cargo-vet | `regenerate exemptions`, `add-exemption`, `trust`, new `imports` |

`.cargo/audit.toml` and `**/tests/secret_canary.rs` are protected paths of the rust pack.

## 3. Arithmetic and panics

### SEC-04 Release builds trap integer overflow

- Rule: `[profile.release]` sets `overflow-checks = true`. Code handling outside sizes or counts uses checked arithmetic and checked casts and returns an error; a `wrapping_*` or `saturating_*` call in a parser or protocol crate has a comment saying why.
- Checked by: `review`.

The pack's `Cargo.toml.fragment` sets `overflow-checks = true`. The arithmetic lints are `allow` in the workspace and deny only in a crate with `checked_arithmetic = true` in `harness/architecture.toml` (see the lint tables in the code supplement).

## 4. Audits

### SEC-12 Audits cover dependencies before the first public binary

- Rule: `cargo vet check` passes before the first public binary, and the exemption count never rises after it starts. Agents never certify an audit or run `regenerate exemptions`. Imported audit sets come only from owner-named sources.
- Checked by: `review`.
