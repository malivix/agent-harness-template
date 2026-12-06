# Rust quality standard for an agent-maintained workspace

Background research from the nexo project, dated 2026-11-28; kept unchanged. Links to nexo files may not resolve.

Status: research notes, 2026-11-28
Scope: what to enforce, with which tools and numbers, for a new Rust workspace that AI agents write and review.

## How to read this

- **[V]** means verified in a primary source this session: cloned repo source, crates.io API, tool docs, or a local command. The path or URL is given.
- **[U]** means not verified. It comes from recall or from a page that did not answer the question. Treat it as an open question.
- Repos were cloned with `git clone --depth 1` into `scratchpad/repos/<name>`. Paths below are relative to that folder. Nothing was built or run from them.
- Lint groups were read from clippy `master` (the `rust-clippy` clone, roughly Rust 1.102). The local clippy is 0.1.97 (April 2026) and may differ. Re-check any lint name on the pinned toolchain before it goes into `Cargo.toml`.
- Numbers marked "start value" are my proposals, not copied from a project.

## 1. Versions: latest versus installed

Latest stable Rust is 1.100.1, released 2026-11-27 [V: `rust/RELEASES.md` on master; `rustup check` locally]. The local default toolchain is a nightly from 2026-04-30 (1.97.0-nightly), and local `stable` is 1.97.1. The local machine is behind, so do not copy local tool output as "current".

| Tool | Latest on crates.io (2026-11-28) | Installed here | Notes |
|---|---|---|---|
| cargo-deny | 0.22.2 (2026-11-27) | 0.20.2 | [V] |
| cargo-audit | 0.23.0 | 0.22.1 | [V] |
| cargo-vet | 0.10.3 (2026-10-22) | not installed | [V] |
| cargo-crev | 0.27.1 (2026-04-12) | not installed | [V] version only |
| cargo-machete | 0.10.1 | 0.9.1 | [V] |
| cargo-shear | 1.14.1 (2026-11-13) | not installed | [V] |
| cargo-udeps | 0.1.61 (2026-04-29) | installed, version not checked | [V] |
| cargo-semver-checks | 0.51.0 (2026-10-03) | 0.47.0 | [V] |
| cargo-public-api | 0.52.0 (2026-05-25) | installed | [V] |
| cargo-hack | 0.6.46 | installed | [V] |
| cargo-nextest | 0.9.152 (2026-11-13) | 0.9.92 | [V] |
| cargo-llvm-cov | 0.9.2 (2026-11-20) | installed | [V] |
| cargo-mutants | 27.1.0 (2026-06-02) | installed | [V] |
| cargo-fuzz | 0.13.2 | installed | [V] |
| bolero | 0.13.7 | none | [V] |
| proptest | 1.12.0 | none | [V] |
| kani-verifier | 0.68.0 (2026-09-16) | cargo-kani installed | [V] |
| cargo-geiger | 0.14.0 (2026-10-12) | 0.13.0 | [V] |
| rust-code-analysis-cli | 0.0.25, last published **2023-01-13** | none | [V] stale on crates.io |
| cargo-modules | 0.28.0 (2026-10-18) | none | [V] |
| cargo-depgraph | 1.6.0, last published 2023-12-07 | none | [V] stale |
| cargo-release | 1.1.7 | none | [V] |
| release-plz | crates.io shows 0.4.3 (this is the library crate; the CLI ships as binaries and a GitHub Action) | none | [V] version; CLI packaging [U] |
| cargo-dist | 0.34.0 (2026-11-02); repo says it is now called `dist` | none | [V] |
| lychee | 0.24.2 | 0.24.2 | [V] |
| typos-cli | 1.52.2 | 1.50.2 | [V] |
| committed | 1.1.12 | installed | [V] |
| cocogitto | 7.0.0 (2026-03-04) | none | [V] |
| cargo-sort | 2.1.5 | installed | [V] |
| taplo-cli | 0.10.0, last published 2025-05-23 | none | [V] |
| jscpd (npm) | 5.4.3 (2026-11-08) | 4.0.5 | [V] `npm view` |
| scc | 4.1.0 (master README) | 4.1.0 | [V] |
| thiserror / anyhow | 2.0.21 / 1.0.105 | n/a | [V] |
| miette | 7.6.0 (last release 2025-04-27) | n/a | [V] |
| snafu / error-stack | 0.9.2 / 0.8.0 | n/a | [V] |
| archunit (Rust) | 0.0.4 (2026-11-26, about 4k downloads) | n/a | [V] very young |
| cargo-layers | 0.1.0 (2026-11-12, 24 downloads) | n/a | [V] very young |

Practical rule: pin every tool version in one file (`xtask` or `tools.toml`) and install with `cargo binstall --locked` or `taiki-e/install-action`. The local mismatch above shows why: unpinned tools drift by months.

## 2. What the surveyed projects actually do

### 2.1 Tool adoption in CI

Counted from `.github/workflows`, `justfile`, `.cargo/` in the clones. The count of "insta" was ignored because it matched "install". Source: grep over those paths [V].

| Tool | Used by (in CI or scripts) |
|---|---|
| cargo-nextest | uv, jj, ruff, codex, zed |
| cargo-deny | uv, jj, ruff, codex, cargo, release-plz, cargo-deny, agent-client-protocol |
| cargo-vet | uv, cargo-deny (`cargo-deny/supply-chain/config.toml` imports audits from embark, firefox, google, isrg, mozilla, wasmtime, zcash) |
| cargo-shear (`--deny-warnings`) | uv, ruff, codex (`codex/.github/workflows/rust-ci.yml`), zed |
| cargo-machete / cargo-udeps | none of the clones |
| cargo-hack | nushell, cargo, a2a-rs (`--each-feature`), agent-client-protocol |
| cargo-semver-checks | cargo, release-plz |
| cargo-llvm-cov | a2a-rs, monty |
| cargo-mutants | none |
| Kani | none |
| miri | zed, monty |
| cargo-fuzz | ripgrep, ruff, a2a-rs, monty |
| typos | uv, nushell, codex, cargo, cargo-deny, a2a-rs, zed, agent-client-protocol |
| codespell | jj, codex |
| lychee | a2a-rs, release-plz, zed |
| rumdl (Markdown linter) | jj |
| zizmor (GitHub Actions linter) | uv, jj, ruff, release-plz, zed, monty |
| cargo-geiger | none |
| jscpd or any duplication tool | none |
| `RUSTDOCFLAGS` / `cargo doc` check | ripgrep, jj, ruff, helix, release-plz, cargo, agent-client-protocol |

What this says: nextest, deny, shear, typos, and doc builds are normal. Mutation testing, Kani, geiger, and duplication tools are not used by any surveyed project, so adopting them is our own choice and needs our own thresholds.

### 2.2 Lints in workspace `Cargo.toml`

All of these use `[workspace.lints]` inherited by each crate with `[lints] workspace = true` [V: each repo's root `Cargo.toml`].

- **uv, ruff:** `clippy::pedantic` at `priority = -2`, then individual `allow`s for noisy pedantic lints (`missing_errors_doc`, `missing_panics_doc`, `module_name_repetitions`, `must_use_candidate`, `similar_names`, `too_many_lines`, `match_same_arms`). Selected restriction lints at `warn`: `print_stdout`, `print_stderr`, `dbg_macro`, `exit`, `get_unwrap`, `empty_drop`, `empty_structs_with_brackets`, `rc_buffer`, `rc_mutex`, `rest_pat_in_fully_bound_structs`, `use_self`. Rust lints: `unsafe_code = "warn"`, `unreachable_pub = "warn"`. Ruff also sets `iter_over_hash_type`, `redundant_clone`.
- **agent-client-protocol:** `pedantic`, `cargo`, `exhaustive_enums`, `exhaustive_structs`; rustc `missing_docs`, `missing_debug_implementations`, `future_incompatible`, `rust_2018_idioms`, `unused`, `let_underscore`.
- **monty:** `unsafe_code = "deny"`, `pedantic` (with `cast_precision_loss`, `doc_markdown`, `match_same_arms`, `missing_errors_doc`, `similar_names`, `too_many_lines` allowed), plus `allow_attributes`, `undocumented_unsafe_blocks`, `absolute_paths`, `redundant_clone`, `dbg_macro`, `use_self`. This is the closest match to a strict, agent-friendly table.
- **codex-rs:** about 35 individual `deny`s: `unwrap_used`, `expect_used`, `disallowed_methods`, `redundant_clone`, `uninlined_format_args`, `await_holding_lock`, `await_holding_invalid_type`, and many `manual_*` and `needless_*` lints. `clippy.toml` sets `allow-expect-in-tests`, `allow-unwrap-in-tests`, and `large-error-threshold = 256`.
- **nushell:** `unwrap_used = "deny"`, `format_push_string`, `used_underscore_binding`; `AGENTS.md` bans `.unwrap()` outside tests.
- **jj:** about 27 pedantic lints chosen one by one at `warn` (`manual_let_else`, `ref_option`, `use_self`, `wildcard_imports`, `unused_trait_names` and others).
- **cargo:** `clippy::all` allowed, `correctness` warned, plus `dbg_macro`, `print_stdout`, `print_stderr`, `disallowed_methods`, `disallowed_types`, `self_named_module_files`; and the `xtask-lint-docs` crate.
- **zed:** `dbg_macro`, `todo`, `redundant_clone`, `disallowed_methods` at `deny`; style group allowed on purpose for speed.
- **helix, ripgrep:** no workspace lint table.

Finding: **no surveyed repo sets `cognitive-complexity-threshold`, `too-many-lines-threshold`, or `excessive-nesting-threshold`** in `clippy.toml`. uv, ruff, and monty explicitly allow `too_many_lines`. Two other clones outside this survey do set one value each: goose `too-many-lines-threshold = 200` and rmcp `too-many-arguments-threshold = 10` [V: `goose/clippy.toml`, `rmcp/clippy.toml`]. So a complexity gate is a choice we make, not something to copy.

### 2.3 `clippy.toml`: the useful kind of config

The surveyed repos use `clippy.toml` mostly for `disallowed-methods`, `disallowed-types`, and `disallowed-macros`, which turn architecture rules into compiler checks [V]:

- ruff: `std::env::var`, `std::fs::read_to_string`, `std::fs::metadata`, `std::fs::read_dir`, `std::fs::write` are banned in ty crates with the reason "Use System::... instead". This is a ports-and-adapters rule enforced by lint: code must go through the `System` trait, not the real filesystem.
- cargo: `std::env::var`, `std::env::vars` banned in favor of `Config::get_env`; `std::collections::HashMap` banned in favor of a faster map.
- cargo-deny: `std::sync::Mutex` banned for `parking_lot`; `std::path::Path` banned for its own `Path`; `print*`/`dbg` macros banned.
- zed: `std::process::Command::spawn/output/status` banned for async equivalents.
- a2a-rs: `chrono::DateTime::to_rfc3339` banned because it writes `+00:00` instead of `Z`.
- nushell: `std::time::Instant` banned because WASM panics.

The defaults, read from `rust-clippy/clippy_config/src/conf.rs` [V]: `cognitive-complexity-threshold = 25`, `too-many-lines-threshold = 100`, `too-many-arguments-threshold = 7`, `type-complexity-threshold = 250`, `excessive-nesting-threshold = 0` (off), `large-error-threshold = 128`, `enum-variant-size-threshold = 200`, `max-struct-bools = 3`, `max-fn-params-bools = 3`, `avoid-breaking-exported-api = true`, `check-private-items = false`, all `allow-*-in-tests = false`.

### 2.4 Lint groups that moved (clippy master) [V: `rust-clippy/clippy_lints/src`]

Do not trust older blog posts. On master:

- `cognitive_complexity` is in **restriction** (not nursery). It uses `cognitive-complexity-threshold`.
- `excessive_nesting` is in **complexity**, but is off until `excessive-nesting-threshold` is set above 0.
- `too_many_lines` is **pedantic**. `too_many_arguments` is **complexity** (warn by default). `type_complexity` is complexity.
- `unwrap_used`, `expect_used`, `panic`, `todo`, `unimplemented`, `unreachable`, `indexing_slicing`, `arithmetic_side_effects`, `as_conversions`, `dbg_macro`, `print_stdout`, `print_stderr`, `exit`, `mem_forget`, `undocumented_unsafe_blocks`, `multiple_unsafe_ops_per_block`, `allow_attributes`, `allow_attributes_without_reason`, `absolute_paths`, `pub_use`, `mod_module_files`, `self_named_module_files`, `std_instead_of_core`, `clone_on_ref_ptr`, `let_underscore_must_use`, `let_underscore_untyped`, `wildcard_enum_match_arm`, `missing_docs_in_private_items`, `missing_trait_methods`, `default_numeric_fallback`, `impl_trait_in_params`, `error_impl_error`, `string_slice`, `exhaustive_enums`, `exhaustive_structs`, `shadow_*`, `try_err`, `panic_in_result_fn`, `infinite_loop`, `empty_drop`, `unused_trait_names`, `renamed_function_params`, `cfg_not_test`, `missing_assert_message`, `unnecessary_safety_comment`, `tests_outside_test_module`, `module_name_repetitions` are all **restriction**.
- `disallowed_methods`, `disallowed_types`, `disallowed_macros` are **style** (warn by default).
- `await_holding_lock` and `await_holding_refcell_ref` are **suspicious**.
- `fn_params_excessive_bools`, `large_futures`, `needless_pass_by_value`, `cast_possible_truncation`, `unused_async` are **pedantic**.
- `future_not_send`, `missing_const_for_fn`, `redundant_pub_crate`, `option_if_let_else`, `significant_drop_tightening` are **nursery**.
- `string_to_string` no longer exists on master. Do not list it.
- Clippy advises against enabling whole `restriction`; pick lints one at a time.

## 3. Recommended lint policy

Put every lint in `[workspace.lints]` in the root manifest and have each crate inherit with `[lints] workspace = true`. Verify inheritance with a check, because uv-style and codex-style repos both found drift: codex runs `.github/scripts/verify_cargo_workspace_manifests.py` for exactly this [V: `codex/.github/workflows/repo-checks.yml`], and `cargo-workspace-lints` (0.1.5, 53k downloads) does it as a cargo subcommand [V crates.io].

**Rust lints (rustc):**

```toml
[workspace.lints.rust]
unsafe_code = "forbid"          # relax per crate with a written reason
missing_docs = "warn"           # public items only; "deny" once the API settles
missing_debug_implementations = "warn"
unreachable_pub = "warn"
unused_must_use = "deny"
let_underscore_drop = "warn"
rust_2018_idioms = { level = "warn", priority = -1 }
future_incompatible = { level = "warn", priority = -1 }
nonstandard_style = { level = "warn", priority = -1 }
unexpected_cfgs = { level = "warn", check-cfg = [] }

[workspace.lints.rustdoc]
broken_intra_doc_links = "deny"
private_intra_doc_links = "deny"
invalid_html_tags = "deny"
bare_urls = "deny"
invalid_rust_codeblocks = "deny"
redundant_explicit_links = "warn"
missing_crate_level_docs = "warn"
unescaped_backticks = "warn"
```

The rustdoc lint names and defaults come from `doc.rust-lang.org/rustdoc/lints.html` [V]. `missing_doc_code_examples` is nightly-only; skip it.

`unsafe_code = "forbid"` cannot be locally overridden with `#[allow]`. If a crate needs unsafe (for example a sandbox crate), set `deny` for that crate in its own `[lints.rust]` table instead of using `workspace = true`, and add `undocumented_unsafe_blocks` and `multiple_unsafe_ops_per_block`. Keep unsafe in one small crate.

**Clippy lints:**

```toml
[workspace.lints.clippy]
all = { level = "deny", priority = -2 }       # correctness, suspicious, style, complexity, perf
pedantic = { level = "warn", priority = -2 }
# Allowed pedantic lints (same set uv, ruff, and monty agree on)
module_name_repetitions = "allow"
must_use_candidate = "allow"
missing_errors_doc = "allow"      # turn on for public library crates
missing_panics_doc = "allow"
similar_names = "allow"
# Restriction lints worth enabling one by one
unwrap_used = "deny"
expect_used = "deny"
panic = "deny"
todo = "deny"
unimplemented = "deny"
dbg_macro = "deny"
print_stdout = "deny"             # CLI output goes through one output module
print_stderr = "deny"
exit = "deny"
mem_forget = "deny"
indexing_slicing = "warn"
arithmetic_side_effects = "warn"  # noisy; see note
string_slice = "warn"
as_conversions = "warn"
allow_attributes = "deny"         # use #[expect(..., reason = "...")] instead
allow_attributes_without_reason = "deny"
undocumented_unsafe_blocks = "deny"
multiple_unsafe_ops_per_block = "deny"
let_underscore_must_use = "deny"
let_underscore_untyped = "warn"
clone_on_ref_ptr = "warn"
rc_buffer = "warn"
rc_mutex = "warn"
absolute_paths = "warn"
self_named_module_files = "deny"  # one module style across the workspace
std_instead_of_core = "warn"      # only if a crate must be no_std; otherwise omit
wildcard_enum_match_arm = "warn"
infinite_loop = "warn"
empty_drop = "warn"
try_err = "warn"
panic_in_result_fn = "deny"
unused_trait_names = "warn"
use_self = "warn"
redundant_clone = "deny"
await_holding_lock = "deny"
# Complexity gates (see section 4)
cognitive_complexity = "warn"
excessive_nesting = "warn"
too_many_lines = "warn"
too_many_arguments = "deny"
type_complexity = "warn"
fn_params_excessive_bools = "deny"
large_futures = "warn"
disallowed_methods = "deny"
disallowed_types = "deny"
disallowed_macros = "deny"
```

Notes:

- Lint-level ordering: groups use `priority = -2` or `-1` so individual lines win. This is the pattern uv and ruff use [V].
- Use `#[expect(lint, reason = "...")]` instead of `#[allow]`. uv's `AGENTS.md` says "PREFER `#[expect()]` over `[allow()]`" [V: `uv/AGENTS.md`]. `allow_attributes` plus `allow_attributes_without_reason` enforce it. An `expect` that stops firing becomes a warning, so stale suppressions clean themselves up.
- `unwrap_used`, `expect_used`, `panic` fire in tests. Set `allow-unwrap-in-tests`, `allow-expect-in-tests`, `allow-panic-in-tests`, `allow-indexing-slicing-in-tests`, `allow-print-in-tests`, `allow-dbg-in-tests` to `true` in `clippy.toml` (codex, nushell, and cargo do the same for a subset [V]).
- `arithmetic_side_effects`, `indexing_slicing`, `as_conversions` are noisy. Start at `warn` and promote per crate once clean. Not tested on a real codebase here [U].
- `exhaustive_enums` and `exhaustive_structs` fit only crates that publish a stable API (agent-client-protocol does this [V]). Enable them per public crate.
- `-D warnings` in CI turns every `warn` into a failure, so `warn` in the table means "fails CI, not local build" [V pattern in `jj/.github/workflows/ci.yml`: `cargo +stable clippy --all-features --workspace --all-targets -- -D warnings`].

## 4. `clippy.toml` thresholds

Start values. Defaults are from `conf.rs` [V]. No surveyed project sets these, so these are stricter than every repo checked.

```toml
msrv = "1.100.0"                    # keep equal to workspace rust-version
cognitive-complexity-threshold = 15 # default 25
too-many-lines-threshold = 80       # default 100
too-many-arguments-threshold = 5    # default 7
excessive-nesting-threshold = 4     # default 0 (off)
type-complexity-threshold = 200     # default 250
max-fn-params-bools = 1             # default 3
max-struct-bools = 2                # default 3
large-error-threshold = 128         # default; codex raised to 256
enum-variant-size-threshold = 200   # default
avoid-breaking-exported-api = false # let agents rename private-ish public items before 1.0
allow-unwrap-in-tests = true
allow-expect-in-tests = true
allow-panic-in-tests = true
allow-indexing-slicing-in-tests = true
allow-print-in-tests = true
allow-dbg-in-tests = true
await-holding-invalid-types = ["tokio::sync::MutexGuard", "tokio::sync::RwLockReadGuard", "tokio::sync::RwLockWriteGuard"]
```

Why these numbers: an agent writes a 150-line function as readily as a 30-line one, so the tool must say no. Cognitive complexity 15 is the figure SonarSource uses as its default for "refactor this" [U, from recall]. Review each threshold after the first 2 weeks of real code; widen only with a written reason in the PR.

Add `disallowed-methods` and `disallowed-types` for every port. For this project, candidates are: `std::fs::*`, `std::env::var*`, `std::process::Command`, `std::time::SystemTime::now`, `std::time::Instant::now`, `tokio::time::sleep` outside an `io`/`clock` crate, `reqwest::Client::new`, and `std::net::*`. Each entry names the replacement. This is ruff's `System` trait pattern [V: `ruff/clippy.toml`]. Use clippy's per-crate `#![allow(clippy::disallowed_methods)]` only in the adapter crate that owns the real call.

## 5. rustfmt

Decision: **stable rustfmt only, with a minimal config.** Reasons: one toolchain, no `+nightly` in the commit hook, no version churn. jj uses a pinned nightly for `group_imports` and `imports_granularity` and had to disable `wrap_comments` after a rustfmt nightly change [V: `jj/rustfmt.toml`, comment dated 2026-08-30]. codex runs `cargo fmt -- --config imports_granularity=Item --check`, which also needs nightly to take effect, and its `rustfmt.toml` comments say the warnings "can be ignored" [V: `codex/codex-rs/rustfmt.toml`, `rust-ci.yml`].

Unstable options per `rustfmt/Configurations.md` [V]: `group_imports`, `imports_granularity`, `wrap_comments`, `format_code_in_doc_comments`, `comment_width`, `normalize_comments`, `error_on_line_overflow`, `format_strings` are **unstable**. `edition`, `style_edition`, `max_width`, `use_small_heuristics`, `newline_style`, `reorder_imports`, `reorder_modules`, `use_field_init_shorthand`, `use_try_shorthand` are **stable**.

```toml
# rustfmt.toml
style_edition = "2024"
max_width = 100
use_small_heuristics = "Default"
newline_style = "Unix"
```

uv, cargo, and nushell use almost nothing beyond the edition [V]. Import grouping then comes from clippy lints (`wildcard_imports`, `absolute_paths`) rather than rustfmt. If import order becomes a problem, revisit with a pinned nightly used only by `cargo xtask fmt`, as jj does.

Also keep: `taplo` for TOML formatting is stale (0.10.0, published 2025-05-23) [V]; use `cargo-sort` (2.1.5, 2026-11-19) for `Cargo.toml` key order [V].

## 6. Supply chain and dependencies

**cargo-deny** is the main gate. Version 0.22.2. Four checks [V: cargo-deny docs, `cargo-deny/deny.template.toml`]: `advisories`, `bans`, `licenses`, `sources`. Strict settings from the docs example: `multiple-versions = "deny"`, `wildcards = "deny"`, `unmaintained = "all"`, `unsound = "all"`, `unknown-registry = "deny"`, `unknown-git = "deny"`, explicit license `allow` list, `confidence-threshold = 0.93`, `graph.targets` set to real targets. jj's `deny.toml` is looser (`multiple-versions = "warn"`, `wildcards = "allow"`, `confidence-threshold = 0.8`) [V]. codex keeps each advisory `ignore` with an id, a reason, the dependency path, and a removal condition [V: `codex/codex-rs/deny.toml`]. Copy that rule: no ignore without those four things.

The `bans` section also gives **crate-level architecture control**: `deny = [{ crate = "X", wrappers = ["Y"] }]` lets only `Y` depend on `X` [V: cargo-deny docs]. And `[[bans.features]]` can forbid features per crate. This enforces "only the `sandbox` crate may use `landlock`" with no extra tool.

**cargo-audit** 0.23.0 checks the RustSec database; `cargo-deny` already does that in `advisories`, so audit adds little in CI. Keep `cargo-audit` for `cargo audit bin` on release binaries built with `cargo-auditable` (0.7.8) [V README]. nushell runs `cargo-audit`; most repos use deny alone [V].

**cargo-vet** (0.10.3). Only uv and cargo-deny use it among the clones [V]. It needs an audit record for each new dependency or an import from a trusted source. cargo-deny's `supply-chain/config.toml` imports seven sources (embark, firefox, google, isrg, mozilla, wasmtime, zcash) [V]. Cost: every dependency bump can need a new audit. Fit: worth it once the product ships binaries to others; skip in the first milestone. Run `cargo vet` in "informational" mode (non-blocking) first.

**cargo-crev** 0.27.1 (last release 2026-04-12). Reviews are a web of trust that few people use. No surveyed project uses it [V]. Skip.

**Unused dependencies:**

- **cargo-shear** 1.14.1 is used by uv, ruff, codex, and zed in CI, with `--deny-warnings` in codex [V]. It is static (reads source with `syn`), checks workspace dependencies, misplaced dev/build dependencies, and unlinked files; macro-only usage needs an ignore entry [V from search summary of its docs].
- **cargo-machete** 0.10.1 is regex-based and fast, with false negatives and positives; no surveyed repo uses it [V].
- **cargo-udeps** 0.1.61 compiles, needs nightly, and is weak on workspaces [V from shear's comparison, second-hand].
- Pick **cargo-shear**. Zed's workspace explicitly allows the cargo lint `unused_dependencies` and uses shear instead [V: `zed/Cargo.toml`].

**cargo-geiger** 0.14.0 reports unsafe counts in the dependency tree; the README calls its library "unversioned and highly unstable" and says it is meant as "statistical input" [V]. No surveyed project uses it. With `unsafe_code = "forbid"` in our own crates, geiger adds only a report on dependencies. Optional, nightly job, non-blocking.

Other: pin the build with `Cargo.lock` committed and `--locked` on every CI command. uv's rule: never update all dependencies; use `cargo update --precise` [V: `uv/AGENTS.md`]. Add `cargo-minimal-versions` (0.1.39) for library crates that publish [V version only; behavior U].

## 7. API stability

**cargo-semver-checks** 0.51.0. Reads rustdoc JSON, runs "many dozens" of lints, compares against crates.io by default or `--baseline-rev` / `--baseline-root` [V: README]. Exit codes: 0 pass, 100 deny-level break, 101 could not run [V]. Misses: type changes in fields and parameters, generics and lifetime changes, feature-subset breakage [V]. Used by cargo and release-plz [V]. Config under `[workspace.metadata.cargo-semver-checks.lints]` [V]. release-plz runs it by default (`semver_check = true`) [V].

**cargo-public-api** 0.52.0. Lists one line per public item, diffs between versions or git refs, and supports a snapshot test with `UPDATE_SNAPSHOTS=yes cargo test` [V]. Needs a nightly of 2025-08-02 or newer for rustdoc JSON; each tool version maps to a nightly range [V].

Use both for different jobs: semver-checks answers "is this a legal version bump?"; a committed public-api snapshot makes every API change visible in the PR diff for review. Before the first release, semver-checks has no baseline, so only the snapshot applies. Mark internal crates `publish = false` and do not run either on them.

## 8. Tests and coverage

- **cargo-nextest** 0.9.152. Config in `.config/nextest.toml`; profiles via `-P`; custom profiles inherit from `default` (names must not start with `default-`); retries default to none [V: nexte.st/docs/configuration]. Nextest does **not** run doctests [V: miri README says nextest does not support doctests], so also run `cargo test --workspace --doc` (jj does this separately [V: `jj/.github/workflows/ci.yml` comment]). Used by uv, jj, ruff, codex, zed [V].
- **Snapshot tests:** `insta` 1.49.0 with `cargo-insta` 1.49.0 [V]. uv uses it heavily with its own `uv_snapshot!` macro and rules against duplicating snapshots [V: `uv/AGENTS.md`]. Good for CLI output, which is this project's main surface.
- **cargo-llvm-cov** 0.9.2. Flags: `--fail-under-lines`, `--fail-under-functions`, `--fail-under-regions`, `--fail-under-file-lines`, `--fail-uncovered-*`; `--ignore-filename-regex`; `cargo llvm-cov nextest`. Branch coverage (`--branch`) and doctest coverage (`--doctests`) need nightly and are unstable [V: README].
- **Coverage floors (start values):** lines 85 and functions 85 workspace-wide; 90 lines for crates in `core/`; per-file floor `--fail-under-file-lines 60` to stop one empty file hiding behind a good average. Exclude generated code, `xtask`, and `main.rs` shims. Surveyed repos that use llvm-cov (a2a-rs, monty) did not show a hard floor in what I read; a2a-rs only ignores `**/gen/**` in `codecov.yml` [V]. These floors are my proposal [U].
- **cargo-mutants** 27.1.0. Exit codes: 0 all caught, 1 usage error, 2 uncaught mutants, 3 timeouts, 4 baseline failed, 5 and 6 bad `--in-diff` [V: mutants.rs/exit-codes]. PR mode: `git diff origin/$BASE.. > git.diff; cargo mutants --no-shuffle --in-diff git.diff`, which needs `fetch-depth: 0`; the docs warn it "can miss some problems" found by a full run [V: mutants.rs/pr-diff, mutants.rs/ci]. Full run: `cargo mutants --in-place` on `main` or a schedule [V]. No surveyed project uses it, so score and cost on our code are unknown [U]. Start value: 0 surviving mutants in the diff for crates in `core/`; full-run survivor ratio under 15% scheduled.
- **proptest** 1.12.0 and **bolero** 0.13.7. Bolero's README shows `bolero::check!()` harnesses inside `#[test]`, and a `cargo bolero test <name>` runner; engine list (afl, libfuzzer, honggfuzz) comes from repo topics [V partially]. Whether the same harness doubles as a Kani proof is **[U]**. Proptest is the safe default for parsers and codecs; use `cargo-fuzz` (0.13.2, used by ripgrep, ruff, a2a-rs, monty [V]) for byte-level input. Pick one of proptest or bolero for property tests; do not mix.
- **Miri.** `cargo +nightly miri test` or `cargo miri nextest run`; finds UB, leaks, data races; no FFI, no networking, slow, one execution per seed, `-Zmiri-many-seeds` for more [V: miri README]. Avoid flags that turn off checks in the gate. Used by zed and monty [V]. With `unsafe_code = "forbid"` in most crates, run Miri only on the crates that allow unsafe, on a schedule.
- **Kani** 0.68.0. Bit-precise model checker, `#[kani::proof]` harnesses, checks panics and overflow, function contracts experimental, `--default-unwind <n>` for loops, Linux and macOS [V: kani README and usage]. Limits on async, concurrency, and std support were not confirmed from the pages fetched **[U]**. No surveyed project uses it [V]. Use only on small pure functions (parsers for the schema subset, name normalization, argument escaping) on a schedule.
- **loom** 0.7.3 for concurrency model tests of any hand-written sync primitive [V version; usage U].

## 9. Duplication and complexity metrics

- **jscpd** (npm 5.4.3 latest; 4.0.5 installed). Supports `rust` as a format (`jscpd --list` locally prints it [V]). The workspace already has `<workspace>/.jscpd.json` with `threshold: 3`, `minLines: 8`, `minTokens: 80`, `reporters: ["console"]`, and an ignore list including `**/target/**` [V]. It is token-based; default runs find exact clones only; `--ignore-identifiers`, `--max-gap-lines`, `--similarity` widen it; `--semantic` is experimental and needs a 548 MB model [V from docs]. Documentation did not list `threshold` exit behavior explicitly [U]; test it. Start value for a Rust workspace: `threshold` 2 (percent), `minLines` 10, `minTokens` 100, ignore tests and generated code, run on `crates/**/src`. Because it matches tokens, it is cheap and Rust-aware enough for a gate, but it misses renamed-variable clones unless identifiers are ignored.
- **Rust-aware duplication.** No Rust-AST clone detector was found in this research. `scc --dryness` reports ULOC divided by SLOC [V: scc README]. Clippy catches local duplication through `match_same_arms`, `branches_sharing_code`, and `if_same_then_else` (not verified in the group listing here [U]).
- **rust-code-analysis** (Mozilla). The repo is not archived and has 865 commits [V], but `rust-code-analysis-cli` was last published 2023-01-13 on crates.io [V]. It computes many metrics and exports them; the page did not list which [U]. Do not make it a gate. A thin `xtask` over `syn` can compute function length and nesting if clippy is not enough.
- **scc** 4.1.0 is installed. It estimates complexity by counting branch and loop keywords per language file, has `--cognitive` (nesting-weighted) and `--by-file -s complexity`, outputs json, and has **no threshold or fail option** [V: README and `scc --help`]. Use it as a report (trend over time), not a gate. Whether Rust has a `languages.json` entry was not confirmed, but `scc` counts Rust as a language in practice [U].
- **lizard** supports Rust, reports NLOC, CCN, token count, parameter count; `-C` CCN limit and `-a` parameter limit; exits non-zero on warnings [V from README]. It is a Python tool and needs `uv run`. Optional second opinion; clippy thresholds already cover the same ground, so skip unless clippy proves too slow.
- **File size.** Add a custom check, 500 lines per file as a start value [U], since neither clippy nor jscpd limits file length. zed's `AGENTS.md` says the opposite: avoid many small files [V: `zed/AGENTS.md`]. Our rule is "one module, one reason to change", so file size is a warning signal, not a hard limit; put it as a warning in the xtask report.
- Track trends with `tokei` or `scc` JSON output in CI artifacts per merge to `main`. No surveyed repo does so.

## 10. Architecture and layer enforcement

Three levels, from cheapest to most custom:

1. **Crate graph (cargo-deny `bans`).** `deny` with `wrappers` limits who may depend on a crate; `[[bans.features]]` limits features [V]. This works for third-party crates (for example, only the `transport-http` crate may use `reqwest`). It is not enough for first-party layer rules, so use level 2 for those.
2. **Custom `xtask check-arch`.** Read `cargo metadata` (the `cargo_metadata` crate) and compare the workspace graph to a rules file (`architecture.toml`: layer of each crate, allowed edges). This is what codex does with Python scripts: `verify_tui_core_boundary.py` forbids `codex-tui` from depending on or importing `codex-core`, checking both `Cargo.toml` sections and source regexes (`codex_core::`, `use codex_core`) [V: `codex/.github/scripts/verify_tui_core_boundary.py`]; and `verify_cargo_workspace_manifests.py` checks manifest inheritance [V]. Write the same in Rust inside `xtask` so no Python is needed. Checks: (a) no edge that points up a layer; (b) no cycles; (c) every crate has `[lints] workspace = true`; (d) every crate is listed in `architecture.toml`; (e) crate names follow the naming rule; (f) source files do not name a forbidden crate path (catches `pub extern crate` and re-exports).
3. **Module level inside a crate.** `cargo-modules` 0.28.0: `dependencies --acyclic` fails on cycles; `orphans --deny` fails on files not in the module tree [V: README]. Young Rust "archunit" crates exist: `archunit` 0.0.4 (file and module rules, layers, `have_no_cycles`, metrics; MIT; repo `dragonsec-ai/ArchUnitRust`) [V: docs.rs page], `archaven`, `rust_arkitect`, `rvtest`, `rustqual` [V names from search]. They parse source rather than `cargo metadata`. All are at 0.x with few users. Treat as optional and wrap behind `xtask` so one can be swapped out. Not recommended for the gate yet.
4. **`cargo-depgraph` and `cargo-modules` graphs** are for review docs only. `cargo-depgraph` was last published 2023 [V].

The lint-based approach in section 4 (`disallowed-*`) is the fourth, finest level: it blocks specific calls inside allowed crates.

## 11. Docs, spelling, links, commits

- **Rustdoc:** `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --document-private-items` and `cargo test --doc` [V: pattern in jj, ruff, ripgrep, release-plz, cargo]. Lint names in section 3.
- **typos** 1.52.2: `_typos.toml` or `typos.toml` with `[default.extend-words]`, `[files] extend-exclude`; JSON output; exit 2 when typos are found; designed for low false positives; pre-commit and GitHub Action available [V: README]. Used by 8 of the clones [V]. Chosen over codespell (Python).
- **lychee** 0.24.2: `lychee.toml`, `--offline` checks only local links, `--cache`, exit 2 when a link fails, exit 3 on config error [V: README]. Use `--offline` in the fast tier and full network check on a schedule so flaky sites cannot block merges. Used by a2a-rs, release-plz, zed [V].
- **Markdown lint:** jj uses `rumdl` (npm 0.3.8; jj pins action v0.3.4) [V]. `markdownlint-cli2` printed 0.24.2 from `npm view`, the same string as lychee's version, so treat that number as unconfirmed [U]. Pick `rumdl`, a single Rust binary that matches the toolchain.
- **Vale** (prose linter): not installed and not verified [U]. Skip in v1. The workspace asks for a Humanizer-style pass by hand; that is an agent step, not a tool.
- **Commits:** `committed` 1.1.12 keys: `style` (`none` or `conventional`), `subject_length` 50, `line_length` 72, `imperative_subject` true, `subject_capitalized` true, `no_fixup` true, `merge_commit` true, `allowed_types` (fix, feat, chore, docs, style, refactor, perf, test), `allowed_scopes`, `no_wip` [V: crate-ci/committed `docs/reference.md`]. Check with `committed origin/main..HEAD --no-merge-commit`. **cocogitto** 7.0.0: `cog check`, `cog changelog`, `cog bump`, monorepo support, hooks, GitHub action [V: README]. Choose `committed` for checking only, because release-plz already does changelog and bump from the same commit messages [V]. Do not use two tools that bump versions.

## 12. `cargo xtask` versus just or make

The xtask pattern: an `xtask` workspace member plus alias `xtask = "run --package xtask --"` in `.cargo/config.toml`. Pros: only cargo and rustc needed, no shell, cross-platform. Cons: compile time, no lifecycle hooks, project-local only [V: matklad/cargo-xtask README]. In the clones [V]:

- helix, cargo, jj (`gen-protos`), codex-rs `tools/argument-comment-lint` use Rust helper crates.
- nushell uses `toolkit.nu` and cargo aliases such as `cargo nuclippy` [V: `nushell/AGENTS.md`].
- codex and a2a-rs use `just`; monty uses `make`.
- uv and ruff use Python scripts in `scripts/`.

Recommendation: **`cargo xtask` for all gates, plus a 10-line `justfile` that only forwards (`just check` runs `cargo xtask check`)**. Reasons for agents: one entry point with `--help`; typed arguments; the same code runs locally and in CI, so CI YAML only calls `cargo xtask ci <tier>`; no shell quoting; the arch check (section 10) and manifest checks live in the same crate. Keep `xtask` dependencies small (`clap`, `cargo_metadata`, `anyhow`, `serde`, `toml`) and put it behind its own `[profile]` so it builds fast. The crate `xtask` 0.1.4 on crates.io has about 1.8k downloads; do not depend on it [V].

## 13. Release tooling

- **release-plz** (release PRs, version bump from Conventional Commits, changelog via git-cliff, tags, publish, runs cargo-semver-checks). Config keys [V: release-plz.dev/docs/config]: `[workspace]` `release_always` (default true), `semver_check` (true), `release`, `pr_labels`, `git_tag_enable`, `git_release_enable`, `publish`, `git_only`; per-package `[[package]]` overrides including `release = false`, `changelog_include`, `version_group`; `[changelog]` with `commit_parsers`, `protect_breaking_commits`. Default for `features_always_increment_minor` is false, so in 0.x a `feat` bumps only the patch; flip it to true if we want Cargo-style 0.x minors [V]. Used by its own repo and by a2a-rs (`release-plz.toml` at root [V]).
- **cargo-release** 1.1.7: manual, local release command; no PR flow. Skip if release-plz is used.
- **cargo-dist** 0.34.0 (project says it is now `dist`): generates a GitHub release workflow with build, host, publish, announce, installers; lints its generated workflow with zizmor [V: README]. uv and ruff ship `dist-workspace.toml` [V]. Use for binary and installer builds of the CLI. The README did not mention release-plz or attestations [U]. Plan: release-plz makes the tag; cargo-dist builds binaries on the tag. Keep that split.
- Add `cargo-auditable` to the release build so `cargo audit bin` works on shipped binaries [V].

## 14. CI layout and the gate

Reference: codex has an explicit split. `blocking-ci.yml` is "the single entrypoint for checks that block a PR merge" and ends in a job named `required` that runs with `if: always()` and checks the `needs` results, so a skipped job cannot look green; the `required` list is what the branch ruleset requires [V: `codex/.github/workflows/blocking-ci.yml`]. `rust-ci.yml` is a PR workflow with a `changed` job (path filters), fmt, `cargo shear --deny-warnings`, a dylint package; `rust-ci-full.yml` runs on pushes to `main` with a lint/build matrix across runners and targets, `clippy --tests -- -D warnings`, release profile, sccache, and nextest per platform [V]. jj does the same with a `required checks (merge queue)` job and a separate hack workflow [V: `jj/.github/workflows/ci.yml`]. Pin actions by commit SHA and lint workflows with zizmor, as uv, jj, ruff, zed, and monty do [V].

Single entry: `cargo xtask check [--tier fast|full|nightly]`. All three tiers call the same underlying steps.

### Tier 1: fast (local, pre-push, agent loop). No network. Target under 3 minutes warm.

```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo nextest run --workspace --locked --profile fast     # fail-fast, no retries
cargo test --workspace --doc --locked
cargo xtask check-arch                  # layer graph, manifest lint inheritance, naming
cargo shear --deny-warnings
cargo sort --workspace --check
typos
lychee --offline --no-progress '**/*.md'
rumdl check .
jscpd --config .jscpd.json crates       # threshold 2
committed origin/main..HEAD --no-merge-commit
```

Agents run the fast tier after every edit batch and must not report done until it passes. `AGENTS.md` in the new repo should say so, as uv's does ("NEVER assume clippy warnings or test failures are pre-existing" [V: `uv/AGENTS.md`]). Add `cargo clippy` on the changed crates only (`-p`) for the inner loop.

### Tier 2: full (every PR, required checks). Target under 15 minutes.

Everything in tier 1, plus:

```
cargo deny --locked check                                # advisories bans licenses sources
cargo hack clippy --workspace --each-feature --no-dev-deps -- -D warnings
cargo hack check --workspace --rust-version              # MSRV
cargo llvm-cov nextest --workspace --fail-under-lines 85 --fail-under-functions 85 \
      --fail-under-file-lines 60 --ignore-filename-regex '(xtask|/tests/|main\.rs)'
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --document-private-items
cargo semver-checks check-release --workspace             # published crates only
cargo test -p <crate> public_api                          # snapshot test of public API
cargo mutants --in-place --no-shuffle --in-diff git.diff  # changed lines only, core crates
zizmor .github/workflows
```

Matrix: Linux x86_64 for everything; macOS aarch64 and Windows x86_64 for build and nextest only. `cargo hack --each-feature` instead of `--feature-powerset`, because the power set is exponential; if a crate has an interaction that matters, use `--feature-powerset --depth 2` with `--group-features` and `--mutually-exclusive-features` [V: cargo-hack README]. Use `--partition M/N` to split the job. Reserve the real `--feature-powerset` for the nightly tier on crates with 6 or fewer features.

Merge rule: a final job named `required` with `if: always()` that fails unless every needed job succeeded; the branch ruleset requires only that job [V pattern: codex, jj].

### Tier 3: scheduled and pre-release (nightly cron, and on tags)

```
cargo mutants --in-place                                  # full run; track survivor ratio
cargo +nightly miri nextest run -p <unsafe crates>
cargo fuzz run <target> -- -max_total_time=300            # per target, from a corpus cache
cargo kani -p <small pure crates>                         # harnesses only
cargo hack check --workspace --feature-powerset --depth 3
cargo +nightly llvm-cov --branch --workspace              # branch coverage, report only
cargo geiger --all-features                               # report only
cargo audit                                               # fresh advisory DB
lychee --cache --max-cache-age 1d '**/*.md'               # network link check
cargo outdated / renovate or dependabot PR
```

Open a tracking issue automatically when a scheduled job fails; do not block unrelated PRs. a2a-rs has `fuzz.yml`, `coverage.yml`, `codeql.yml` as separate workflows in this style [V: workflow file names].

### Thresholds summary (all start values unless stated)

| Check | Gate value | Basis |
|---|---|---|
| Clippy | zero warnings (`-D warnings`) | jj, codex, nushell [V] |
| Cognitive complexity | 15 | stricter than default 25 [V default] |
| Function length | 80 lines | stricter than default 100 [V default] |
| Arguments | 5 | default 7 [V default] |
| Nesting | 4 | default off [V default] |
| Bool params | 1 | default 3 [V default] |
| Line coverage | 85 workspace, 90 core, 60 per file | proposal [U] |
| Mutants in changed lines | 0 survivors in core | proposal [U] |
| Duplication (jscpd) | 2 percent, 10 lines, 100 tokens | existing workspace file is 3 percent, 8 lines, 80 tokens [V] |
| Public API | snapshot diff reviewed; semver-checks pass | cargo, release-plz [V] |
| cargo-deny | all four checks pass, zero unexplained ignores | codex [V] |
| Unused deps | zero (shear `--deny-warnings`) | uv, ruff, codex, zed [V] |
| Docs | zero rustdoc warnings | pattern in 7 repos [V] |
| Commit subject | 50 characters, imperative, conventional type | committed defaults [V] |

## 15. Workspace organization

### 15.1 What the surveyed workspaces do

- **ripgrep:** one root package `ripgrep` plus nine small library crates in `crates/` (`core`, `globset`, `grep`, `ignore`, `matcher`, `pcre2`, `printer`, `regex`, `searcher`) [V: `ls ripgrep/crates`]. Library crates are published and reusable; the binary is thin. `grep-*` crates form a layered pipeline: `matcher` trait, `regex`/`pcre2` implementations, `searcher`, `printer`. That is a ports-and-adapters shape: `grep-matcher` is the port, the regex engines are adapters.
- **uv:** about 70 crates under `crates/`, all named `uv-*`; names are by role and size: `uv-pep440`, `uv-pep508`, `uv-normalize` (leaf data types), `uv-resolver`, `uv-installer`, `uv-cache`, `uv-client` (infrastructure), `uv-cli` (arguments), `uv` (binary) [V: `ls uv/crates`]. Recent crates split by action: `uv-pip-commands`, `uv-project-commands`, `uv-lock-operations` so commands do not live in one giant crate. `uv-macros`, `uv-bench`, `uv-dev` are tools. Release profile: `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`; dev profile `debug = "line-tables-only"`; extra profiles `fast-build`, `no-debug`, `minimal-size`, `profiling` [V: `uv/Cargo.toml`]. Version-pinned workspace dependencies: crates inter-depend with `version = "0.0.102", path = ...` [V].
- **ruff:** `ruff_*` and `ty_*` crates; shared parser and AST crates used by both products [V: `ruff/AGENTS.md`].
- **codex-rs:** 142 entries in the workspace root, directories without prefix while package names carry `codex-` (for example directory `core`, package `codex-core`) [V: `ls codex/codex-rs`, partly inferred from `verify_tui_core_boundary.py` using `codex-core` and `TUI_ROOT = codex-rs/tui`]. Protocol crates are separate from implementations (`app-server-protocol`, `code-mode-protocol`, `exec-server-protocol`, `code-mode-host`, `code-mode-runtime`, `rmcp-client`, `codex-mcp`) [V names]. The rule "tui must not import core; go through the app-server protocol boundary" is enforced by script [V].
- **jj:** `lib` (`jj-lib`), `cli`, `git-backend`, `local-working-copy`, `simple-stores`, `default-index`, `testutils`-style crates; `lib` is the stable library, `cli` the thin front-end; `resolver = "3"`, `edition = "2024"`, `rust-version = "1.97.1"` with a note listing the five places to update on a bump [V: `jj/Cargo.toml`].
- **helix:** `helix-core`, `helix-view`, `helix-term`, `helix-lsp`, `helix-dap`, `helix-vcs`, `helix-tui`, `helix-stdx`, `helix-loader`, `helix-event`, `helix-parsec`, plus `xtask`. Layering: `core` (text model, no UI) then `view` (editor state) then `term` (terminal front-end) [V: dir listing; layering from names, inferred].
- **nushell:** `nu-*` crates (`nu-protocol`, `nu-engine`, `nu-parser`, `nu-command`, `nu-cli`, `nu-table`, `nu-utils`, plus plugins); `rust-toolchain.toml` pins the toolchain two releases behind latest by policy [V: `nushell/rust-toolchain.toml` comment].
- **zed:** 200-plus crates, `cargo` lint `unused_dependencies` allowed in favor of shear; `clippy.toml` bans blocking process APIs; one `AGENTS.md` rule: no `mod.rs`, library root path in `[lib] path = "..."` so crates have descriptive file names [V: `zed/AGENTS.md`].
- **cargo:** `crates/` with `cargo-util`, `cargo-platform`, `xtask-*` crates; `rustfmt.toml` is `style_edition = "2024"` only [V].

Conventions that repeat: one name prefix per workspace; `crates/` flat directory; thin binary crate; protocol or types crate separated from logic; `rust-toolchain.toml` pinned with an exact stable (uv `rust-version = "1.98.0"` and a `rust-toolchain.toml`; nushell `channel = "1.98.1"`; codex `channel = "1.99.1"` with `clippy`, `rustfmt`, `rust-src`) [V]; edition 2024 everywhere [V]; workspace-level `[workspace.dependencies]` and `[workspace.lints]` [V].

### 15.2 Error strategy

Counted `Cargo.toml` files declaring each crate [V: grep in clones]:

| Repo | thiserror | anyhow | other |
|---|---|---|---|
| codex-rs | 46 crates | 74 crates | color-eyre in workspace |
| uv | 64 | 43 | none |
| ruff | 13 | 23 | none |
| nushell | 6 | 3 | miette in 11 crates (diagnostics for users) |
| jj | 13 | 0 | eyre in workspace |
| helix | yes | no | none |
| cargo, zed, pctx | yes | yes | none |
| ripgrep, release-plz, cargo-deny | no thiserror | yes | none |
| a2a-rs | yes | no | none |

Pattern: **typed errors with `thiserror` in library crates; `anyhow` (or `eyre`) only in binaries and top-level glue.** nushell adds `miette` because its errors are shown to users with source spans; miette's last release is 2025-04-27 [V]. `thiserror` is 2.0.21 [V]. Rules for this project (proposal, consistent with the survey):

- Every library crate defines one public `Error` enum (`#[non_exhaustive]`), with variants per cause and `#[source]` chains. Clippy `error_impl_error` forbids naming it plain `Error` in restriction; either allow that lint or name it `<Crate>Error` [V lint exists, restriction].
- No `anyhow` in `core/` or any crate that other crates depend on. `anyhow` allowed in the `cli` binary and `xtask`. Enforce with cargo-deny `bans` wrappers [V feature].
- Errors that agents see must carry a stable machine code (string constant) plus a human message, since the tool's users are agents. This is product design, not from the survey.
- `Box<dyn Error>` banned by `disallowed_types`.
- `large-error-threshold`: keep errors small; box large payloads. codex had to raise it to 256 [V].

### 15.3 Ports and adapters in Rust

Evidence from the survey [V]: ruff's `System` trait for filesystem and environment access, enforced by `disallowed-methods`; ripgrep's `Matcher` trait implemented by regex and PCRE2 crates; codex's protocol crates between the TUI and the engine, enforced by a boundary script.

Shape for this project:

- `domain` crates: pure types and logic, no I/O, no async runtime, no `std::fs` (enforced by `disallowed-methods`).
- `ports` traits live next to the domain that needs them (`trait Transport`, `trait Clock`, `trait SecretStore`, `trait Sandbox`), not in a shared "traits" crate.
- `adapter` crates implement ports (`transport-stdio`, `transport-http`, `sandbox-wasm`) and depend on domain, never the reverse.
- The `cli` and `sdk` crates wire adapters to domain at the top (composition root); they hold no logic.
- Prefer generics or `dyn Trait` per port by need: `dyn` at the composition root and for plug-in lists, generics in hot paths.
- Enforce direction with the `xtask check-arch` rules and `cargo-deny` wrappers.

Suggested naming: all packages `<prefix>-<role>`; directories under `crates/` match package names without the prefix only if there is a strong reason; codex does the shorter directory name [V], uv uses the full name [V]. Pick the uv style (directory equals package name) so `grep` and paths match.

## 16. Concrete proposal for the new workspace (summary)

1. Toolchain: pin `rust-toolchain.toml` to stable 1.100.1 with `clippy`, `rustfmt`, `rust-src`; `rust-version = "1.100"`; `edition = "2024"`; `resolver = "3"`. Bump on a schedule, not on every release (nushell keeps two behind; jj and codex track within one) [V].
2. Layout: `crates/<prefix>-<role>/` flat; a `xtask` member; `architecture.toml` listing layers; `deny.toml`; `clippy.toml`; `rustfmt.toml`; `.config/nextest.toml`; `release-plz.toml`; `dist-workspace.toml`; `_typos.toml`; `lychee.toml`; `.jscpd.json`; `committed.toml`; `justfile` forwarder.
3. `AGENTS.md` for the repo: short; says "run `cargo xtask check` before saying done"; bans `unwrap`, `panic`, `#[allow]` (use `#[expect]` with reason), local suppressions of arch rules; "prefer exhaustive match"; "no fully qualified names"; "never update the whole lockfile" (all taken from uv's rules [V]).
4. Start with tier 1 and tier 2 on day one. Add tier 3 jobs one at a time once there is code to test, mutants first (cheap to start), Kani last.
5. Record every threshold in `docs/quality.md` with the date and the reason; change only through a PR that explains the change.

## 17. Open questions

- Does `cargo-mutants --in-diff` stay fast enough on a workspace with async code and a code-mode sandbox? Not measured.
- Does Kani handle our argument-escaping and schema code, or will `unwind` bounds explode? Not tested.
- Can one bolero harness run as a unit test, a fuzz target, and a Kani proof? README did not say.
- jscpd `threshold` exit code behavior is not documented in the page fetched; test it on a seeded duplicate.
- markdownlint-cli2 version output looked suspicious (same as lychee); re-check.
- `rust-code-analysis` current metric list and whether a newer release exists on GitHub only.
- Whether cargo-dist keeps working with release-plz tags; no source says either way.
- Clippy lint names used above come from master; confirm each on 1.100.1 with one `cargo clippy` run when the workspace exists.
- Coverage floors and mutant targets are proposals; calibrate after the first milestone.
- `arithmetic_side_effects` and `indexing_slicing` noise level on real code is unknown.

## 18. Sources

Primary source read this session:

- Cloned repos under the scratchpad `repos/` folder: ripgrep, uv, ruff, jj, nushell, zed, helix, cargo, codex, cargo-deny, release-plz, a2a-rs, agent-client-protocol, monty, pctx, rust-clippy, rustfmt (files cited above).
- https://embarkstudios.github.io/cargo-deny/checks/cfg.html and https://embarkstudios.github.io/cargo-deny/checks/bans/cfg.html
- https://mutants.rs/ci.html, https://mutants.rs/pr-diff.html, https://mutants.rs/exit-codes.html
- https://github.com/obi1kenobi/cargo-semver-checks, https://github.com/Enselic/cargo-public-api
- https://github.com/model-checking/kani and https://model-checking.github.io/kani/usage.html
- https://release-plz.dev/docs/config
- https://github.com/taiki-e/cargo-llvm-cov, https://github.com/taiki-e/cargo-hack, https://nexte.st/docs/configuration/
- https://github.com/rust-lang/miri
- https://doc.rust-lang.org/rustdoc/lints.html
- https://github.com/crate-ci/typos, https://github.com/crate-ci/committed (and its `docs/reference.md`), https://github.com/lycheeverse/lychee
- https://github.com/cocogitto/cocogitto, https://github.com/axodotdev/cargo-dist
- https://github.com/kucherenko/jscpd, https://github.com/boyter/scc, https://github.com/terryyin/lizard, https://github.com/mozilla/rust-code-analysis
- https://github.com/regexident/cargo-modules, https://docs.rs/crate/archunit/latest
- https://github.com/matklad/cargo-xtask, https://github.com/rustsec/rustsec/tree/main/cargo-audit, https://github.com/crev-dev/cargo-crev, https://github.com/mozilla/cargo-vet, https://github.com/camshaft/bolero
- crates.io API for versions and dates; `rust-lang/rust` `RELEASES.md`.
- Local commands: `rustup check`, `cargo --version` and similar, `jscpd --list`, `scc --help`, `npm view`.
