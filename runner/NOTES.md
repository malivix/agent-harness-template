# runner: S2 notes

Status: **Proposed** (agent, 2026-12-05). Work log of stage S2 (the gate runner).

Source: nexo `xtask/` at `51e408a` (read-only). Binary: `harness`. Package: `harness-runner`.

## Step 1: standalone copy

- Copied `xtask/src`, `xtask/tests` (with `tests/data`), nexo's `rust-toolchain.toml`
  (1.100.0), `clippy.toml` and `.config/nextest.toml`.
- `Cargo.toml`: own `[workspace]`, package `harness-runner`, bins `harness` (default) and
  `step-probe`; the same 8 deps with the same `=` pins and features; `[lints.*]` copied from
  nexo's `[workspace.lints.*]`. `.cargo/config.toml` keeps `global-min-publish-age`.
- `cargo generate-lockfile --offline`: 33 packages, every version equal to nexo's lock.
- The lib crate is `harness_runner` (was `xtask`); `CARGO_BIN_EXE_xtask` -> `_harness`.

Commands (all with `--locked --offline`): `cargo build --all-targets`, `cargo test`,
`cargo clippy --all-targets` (no warnings), `cargo fmt --check`.

## Step 6: tests that read nexo files

- Unit tests that `include_str!` nexo files now read copies under `tests/data/nexo/`
  (`harness/*.toml`, `.github/CODEOWNERS`, copied at `51e408a`): `github.rs`,
  `checks/protected_diff.rs`, `protected_rules.rs`, `checks/test_integrity/tests.rs`,
  `commands/verify/tests.rs`; loaders' "shipped file loads" tests read the same root
  (`config/*.rs`, `commands/accept.rs`, `commands/doctor.rs`).
- `real_path.rs` tests: `../runner`.
- `tests/lints.rs`: the root is the runner manifest; `[lints]` compared to the runner's.
- Integration tests that read nexo layout files are renamed `tests/nexo_roundtrip_*.rs`
  (`workflows`, `hook_files`, `githooks`, `clippy_configs`, `deny_layers`). Each test is
  `#[ignore = "nexo-roundtrip: ..."]`, so a plain `cargo test` lists them as **ignored**, never
  passed. Run: `NEXO_DIR=<nexo checkout> cargo test -- --ignored`; without `NEXO_DIR` they
  panic with a clear message. `hook_files` writes its git fixture under `CARGO_TARGET_TMPDIR`,
  never into the nexo checkout.
- `ci_base.rs`, `verify_runner.rs`, `workon_cli.rs` are self-contained and run as is.

Results after steps 1 and 6 (before steps 2-5): lib 690 passed; ci_base 22; lints 23;
verify_runner 9; workon_cli 12; doctests 1; nexo_roundtrip 32 ignored (32 pass with
`NEXO_DIR` set).

## Step 2: `harness/project.toml` (D-1, D-7 item 5)

- New `src/config/project.rs`. Every table and key is optional, `deny_unknown_fields`; a
  missing key takes nexo's compiled-in value, so nexo needs no file. The written-out form of
  those values is `tests/data/project.nexo.toml`; the test
  `written_out_nexo_file_equals_the_defaults` parses it and compares it to the defaults. I put
  it there, not at the template's `harness/`, because the brief keeps me inside `runner/`.
- Tables: `[project]` (name, env_prefix, runner_version), `[paths]` (harness_dir, scratch,
  worktrees), `[workspace]` (layout, vcs), `[[unit]]`, `[agents]` (root map, Claude file and
  import, the 100/20/40 line limits, the `##` sections), `[docs]` (agent_files, link_scope,
  path_extensions), `[commits]` (header 72, types, checked trailers, API surfaces, design
  folders, trailer floor 8 and blocklist, code_globs, non-code types, Test-change trailer),
  `[scope]` (build, harness inputs and packages), `[git]` (hooks), `[harness]` (crate,
  crate_dir: the merge-base build), `[accept]`, `[doctor] probes`, `[repo]` (step 4).
- Wired: agents-md, links/doc_text, commits and commit-msg, test-integrity's trailer,
  changed-crates scope, doctor probes, base_run's crate, the scratch folder (records,
  locks, merge-base builds), the step environment.
- Trust: `[commits]` feeds the core `commits` check, so `CheckContext` carries both
  `project` (head) and `policy` (`Project::load_trusted`: the merge-base copy via `git show`,
  defaults when absent). A branch cannot loosen its own commit rules.
- Env var: `HARNESS_ALLOW_UNPINNED_TOOLS`; `NEXO_ALLOW_UNPINNED_TOOLS` still accepted
  (`commands/verify.rs` `pin_policy`; tests `unpinned_opt_out_is_local_only` (old name) and
  `unpinned_opt_out_takes_the_harness_name`).
- Core paths: `protected_diff::core_globs(crate_dir, extra)` = compiled floor
  (`harness/policy.toml`, `harness/project.toml`) + nexo's `CORE_PATHS` mapped onto
  `[harness] crate_dir` (crate entries dropped when it is empty) + `[core] paths` read from the
  merge-base `harness/policy.toml`, else from the merge-base `protected.toml`. A branch that adds
  or removes a core path changes nothing on its own run.

## Step 3: generic parsers (D-2)

- Step keys `parser` (default = step id, so nexo's steps are unchanged), `measure`, `report`,
  `pattern` (`config/gates/parse_spec.rs`, checked at load in `config/gates.rs`): a generic
  parser needs `measure` (a QM ID); `report` only for junit/sarif, required by junit;
  `pattern` only for and required by `lines`, must compile and have a `msg` group.
- `parsers/generic.rs` (module docs hold the full rules): `exit-code` (the run is the one
  item; non-zero exit = one finding from the first `error` line, else the last stderr/stdout
  line); `junit` (the report at `report`, only if no older than the step start; ran testcases =
  examined, each failure/error = a finding; missing or stale report = examined nothing);
  `sarif` (the log at `report`, else stdout; each result = a finding; examined = listed
  artifacts, else results, at least 1 for a valid run); `lines` (each matching stdout/stderr
  line = a finding placed by `path`/`line` groups with `msg`; a non-zero exit with no match =
  one finding).
- End-to-end smoke in a scratch no-VCS folder: a `junit` step with a passing report (PASS),
  a `junit` step whose report holds a failure (FAIL, finding `test m b failed`), a `lines`
  step (FAIL, finding `src/a.py:3: lint: bad name`). `sarif` is unit-tested only.
- Kept: "examined nothing = UNKNOWN"; every finding needs a quality row (the `measure`).
  `render::unknown_fix` and `check_parsers` key on the parser name.

## Step 4: package providers (D-5)

- `[repo] packages = "cargo" | "globs" | "none"`; unset = cargo when the root has a
  `Cargo.toml`, else none. `globs` reads `[[unit]]` rows (`verify/packages.rs`).
- `[repo] package_arg`, default `["-p", "{name}"]` for cargo, `["{path}"]` otherwise;
  `{name}` and `{path}` expand per package (`expansion::package_words`).
- Scope alias: `scope = "changed-units"` = `changed-crates`.
- Both `--all-crates` and `--all-units` select all packages. Only `--all-units` also selects unit programs despite local path filters.
  Keep the full package list for the code check. The change set can select no packages in a valid project.
- `[repo] env_passthrough`: extra step variables, trailing `*` allowed.

## Step 5: no-VCS mode (D-4)

- `src/vcs.rs` `check_root` is the one rule (ruling R-32): `.git` at the root is git; no git
  around the root is no VCS; a root below another checkout's top is no VCS only when that
  checkout ignores it (the fixtures under `target/`) or a workspace lists it as a repo, and is
  refused (exit 3) otherwise. `Project::load` and `repo::no_vcs_root` both call it.
- `src/snapshot.rs` + `src/sha256.rs` (pure Rust SHA-256, no new dependency; tested against the
  FIPS vectors): `.harness/state/snapshot.json`. Change set = files added, changed or removed
  since the last snapshot; none = everything changed. Tool caches (`__pycache__`, ...) skipped.
- `History::Snapshot`: steps that need the merge base, and the `VCS_CHECKS` (`fails-first`),
  are `SKIP ... no VCS`; `commits` likewise. Never PASS.
- The last line and `gate.json` (`advisory` field) say `advisory: no VCS, policy not pinned`,
  or `no VCS, policy pinned` once a person ran `harness trust` and the policy, gates and
  quality files still match its digests (`src/trust.rs`, ruling R-31). Only a green,
  unfiltered run writes the snapshot, so a red run's change is seen again next time.
- `doctor` prints `git hooks: no VCS`; `tools.toml` is optional; `check-harness` uses the
  snapshot change set. Scratch is `.harness/out` when `project.toml` exists and there is no
  `Cargo.toml` (`[paths] scratch` overrides).
- Trust guard: `vcs` is read from the head copy, so `Project::load` refuses `[workspace] vcs =
  "none"` at a root that holds `.git` (config error, exit 3). Without it a branch could add
  that key and turn every history check, `protected-diff` included, into SKIP with exit 0.
  Probed on the nexo clone: exit 3 with the message. Test
  `no_vcs_setting_is_refused_in_a_git_checkout`. A folder with `harness/` below a git
  top level is its own no-VCS root only when ignored or listed as a workspace repo (R-32).
- Tests: `tests/no_vcs.rs` (3, under `CARGO_TARGET_TMPDIR`): history checks skip + advisory
  verdict; snapshot change set across green/red/green; the python-nogit fixture.

## Step 7: round trip on nexo

Clone: `git clone --local` of nexo `51e408a` into the scratchpad, branch `rt/probe` with one
`refactor` commit touching `crates/nexo-a2a/src/lib.rs` and a plan file. The pinned tools in
nexo's `.harness/tools/bin` were not copied (the copy was refused by a permission rule), so both
runs used the unpinned opt-out; installed nextest is 0.9.92, pin 0.9.152.

| step | `cargo xtask verify fast` | `harness verify fast` |
| --- | --- | --- |
| agents-md | PASS, 4 examined | PASS, 4 examined |
| links | PASS, 46 | PASS, 46 |
| fmt | PASS, 329 | PASS, 329 |
| clippy | PASS, 2 | PASS, 2 |
| test | FAIL, UNPINNED nextest 0.9.92 | FAIL, UNPINNED nextest 0.9.92 |
| doctest | UNKNOWN, examined nothing | UNKNOWN, examined nothing |
| unsafe-scope | PASS, 315 | PASS, 315 |
| commits | PASS, 1 | PASS, 1 |
| fails-first | PASS, 1 | PASS, 1 |
| exit code | 1 | 1 |

- Diff: none in verdict, examined count or detail; only timings differ (0.0 s vs 0.1 s).
- Same result with `HARNESS_ALLOW_UNPINNED_TOOLS=1` and with the legacy `NEXO_...=1`.
  Without either, `harness` stops with exit 4 naming the missing pinned nextest (xtask not
  rerun that way); the message still says `fix: cargo xtask tools install` (message strings
  not renamed).
- The `harness` binary ran from `runner/target/debug/` with the clone as working folder:
  discovery from another repo root works.
- Causes, read from the step logs: `test` FAILs because nextest finds 0 tests in the changed
  stub crate `nexo-a2a` and exits non-zero (`error: no tests to run`); the `UNPINNED` label is
  only the opt-out marker. `doctest` is UNKNOWN because `nexo_a2a` has 0 doctests (`running 0
  tests`). Both runners agree on both rows; neither is a runner defect, and this is not a green
  round trip of those two steps.
- Not run: `verify full`, and a run on the clone's `main`.

## Step 8: `fixtures/python-nogit`

- `harness/project.toml` (`vcs = "none"`, `layout = "folder"`, doctor probe `python3`),
  `gates.toml` with `compile` (`python3 -m py_compile`, exit-code, `when_changed src/**`),
  `unit` (`python3 -m unittest`, exit-code), `commits`, `fails-first`; `quality.toml` rows.
- No junit step: pytest is not installed here.
- In place: first run `4 passed, 0 failed, 0 unknown, 0 deferred, 2 skipped ...; advisory: no
  VCS`, snapshot of 10 files, exit 0; second run `compile` SKIP (nothing changed), 3 passed,
  3 skipped. `.harness/` and `.artifacts/` removed afterwards; the fixture's `.gitignore` covers
  them.

## Results (final)

`cargo fmt --check`: clean. `cargo clippy --all-targets`: no warnings. `cargo test`: lib 715,
ci_base 22, lints 23, no_vcs 3, verify_runner 9, workon_cli 12, doctests 1 = 785 passed, 0
failed; nexo_roundtrip 32 ignored, and 32 passed with `NEXO_DIR=<nexo>`.

Files: 60 of nexo's `src` files changed, 7 new (`config/project.rs`, `config/gates/parse_spec.rs`,
`parsers/generic.rs`, `verify/packages.rs`, `vcs.rs`, `snapshot.rs`, `sha256.rs`).
`runner/.gitignore` ignores `target/`, `.artifacts/`, `.harness/`.

## Not done, and why

- Keys parsed but not read yet: `[project] name, env_prefix, runner_version`, `[paths]
  harness_dir, worktrees`, `[workspace] layout` (informational), `[accept]` (accept.rs keeps
  its constants). They take nexo's values, so nothing changes on nexo.
- User-facing strings still say `cargo xtask ...` in fix hints; `walk::SKIPPED` is unchanged.
- `globs` provider: `[[unit]] path` is a literal folder, not a glob pattern.
- `cargo doc` (not run by nexo) fails on three inherited private-item and ambiguous
  intra-doc links (`hash.rs` `sha256::sha256_file`, `verify/render.rs` `fit`, `github.rs`
  `code_owners`); unchanged from nexo, not fixed here.
- No-VCS in CI: a genuine no-VCS folder (no `.git`) still exits 0 when green, with the
  advisory text; `--ci` does not refuse it. **Proposed**: refuse `--ci` in a no-VCS root.
- Pinned tools could not be copied into the clone, so the round trip ran with the opt-out.

## Command log (final pass)

All in `runner/` unless noted, all cargo calls with `--locked --offline`.

| Command | Result |
| --- | --- |
| `cargo fmt --check` | clean |
| `cargo clippy --all-targets` | 0 warnings, 0 errors |
| `cargo test --no-fail-fast` | 785 passed, 0 failed, 32 ignored |
| `NEXO_DIR=<nexo> cargo test --test 'nexo_roundtrip_*' -- --ignored` | 32 passed |
| `cargo doc --no-deps [--document-private-items]` | fails: 3 inherited link errors (above) |
| clone: `NEXO_ALLOW_UNPINNED_TOOLS=1 cargo xtask verify fast` | rows above, exit 1 |
| clone: `HARNESS_ALLOW_UNPINNED_TOOLS=1 harness verify fast` | same rows, exit 1 |
| clone: `NEXO_ALLOW_UNPINNED_TOOLS=1 harness verify fast` | same rows, exit 1 |
| clone: `harness verify fast` (no opt-out) | exit 4, missing pinned nextest |
| clone + `vcs = "none"` in `harness/project.toml` | exit 3, config error (file removed after) |
| scratch: junit/lines smoke | PASS, FAIL, FAIL as expected |
| `fixtures/python-nogit`: `harness verify fast` twice | exit 0 both, advisory, snapshot 10 files |
