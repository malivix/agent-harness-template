# Rust supplement to Harness standard

Status: **Decided**
Owner: the owner
Date: 2026-12-05

Rust files, steps, hooks and rules that add to the standards pack's `docs/standards/harness.md`. Rule IDs are shared with the template and never reused.

## 1. Files

| Group | Paths |
| --- | --- |
| Build and lint config | `Cargo.toml`, `Cargo.lock` (every build uses `--locked`), `rust-toolchain.toml`, `rustfmt.toml`, `clippy.toml`, `**/clippy.toml`, `deny.toml`, `typos.toml`, `.rumdl.toml`, `.cargo/config.toml`, `.cargo/mutants.toml`, `.cargo/audit.toml`, `.config/nextest.toml` |
| Ignored by git | `target/` (the pack sets `[paths] scratch = "target"`), `*.pending-snap` |
| Nested map | `crates/AGENTS.md`, linking the `rust.md` and `crates.md` checklists |

Review build and lint settings in the PR. The owner decides changes to thresholds and new dependencies.

## 2. Steps

The template's `pack:<role>` tokens map to these steps: `lint` is `clippy`; `test`, `test-all`, `doctest`, `deps-policy` and `diff-coverage` are the steps of the same ID.

| Item | Rust form |
| --- | --- |
| `fmt` step | `cargo fmt --all --check` |
| `clippy` step | `cargo clippy --locked {packages} --all-targets --message-format json`, env `CARGO_BUILD_WARNINGS=deny`, `scope = "changed-units"` |
| `test` and `test-all` steps | `cargo nextest run --locked --profile default --retries 0 --no-tests=fail`; JUnit at `target/nextest/default/junit.xml` |
| `doctest` step | `cargo test --doc --locked {packages}`, `packages = "lib"` |
| `deps-policy` step | `cargo-deny --locked --offline --format json check licenses bans sources`; CI runs `cargo fetch --locked` first |
| `rust-audit` step | `cargo-deny --locked check advisories`, in CI only, a report (QM-64). `did not finish` means that the advisory database did not load. |
| `diff-coverage` step | `cargo llvm-cov --locked --workspace --json` |
| Building steps in CI | `CARGO_INCREMENTAL=0`, as Cargo sets it itself since 1.99 where `CI` is set; the runner passes no `CI` |
| `unsafe-scope` check | fails the word `unsafe` in code outside `unsafe = true` crates (CODE-37), also in a file that no target compiles. It does not read a package that is no workspace member |
| `doctest` result | Does not run when there is no doc example. Gives no result when the library sets `doctest = false` or the output has none. Fails when the change removes the last example. |
| One test | `cargo nextest run --locked -p <package> <test-name>` |
| Code lines (ratchet) | exclude `#[cfg(test)]` modules |
| Merge-base build | `cargo build --locked --release` of the runner's pinned version; drops `CARGO*` (except `CARGO_HOME`), `RUSTC*`, `RUSTFLAGS`, `RUSTUP_TOOLCHAIN` |

## 3. Version policy

- `rust-toolchain.toml` pins the latest stable release; edition 2024, resolver 3; components `rustfmt`, `clippy`, `llvm-tools`. MSRV equals the pin (COMPAT-07). A project with Rust code before the harness keeps its own toolchain, `Cargo.toml`, rustfmt, clippy and `.cargo` files: `init` installs none of the pack's.
- Nightly runs only in the scheduled tier, at a pinned date.

## 4. HAR-08 lines for this pack

| ID | Rule |
| --- | --- |
| E4 | A Node, Python, Go or Linux-only tool runs only with `defer_to_ci = true`. |
| E5 | A tool that needs nightly runs only in the scheduled tier. |

## 5. Rules

### HAR-04 Suppress with expect and a reason

- Rule: A lint suppression is `#[expect(lint, reason = "...")]`. Debt in old code uses a reason that starts with `debt:`.
- Checked by: `clippy`.
