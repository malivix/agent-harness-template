# Acceptance results

The acceptance set of [design.md](../design.md) section 4, run on 2026-12-05 from a release build
of `runner/` (`cargo build --release --locked --offline`). The template is version 0.1.0. Every
fixture was built in a scratch folder outside this repo. nexo was cloned and was not changed.

Which build ran which test (the runner reads the packs from this checkout when it runs, so a
pack fix takes effect without a rebuild):

- The final build, from the runner source of `afa411d`, ran: the round trip (a), the second
  b1 run with the planted python faults, the upgrade (c), the dogfood run and the test suites.
  Later commits change only docs, pack comments and `packs/docs/project/docs/layouts.md`.
- The build from `9ce342c`, with the python pack of `990af88`, ran the first b1 runs.
- The build with the init fix of `6d78bd6`, before that commit, ran b2 and b3. The typescript
  pack of `351105d` was on disk.

## Summary

| Test | Result |
| --- | --- |
| a. Round trip on nexo | same 9 PASS rows as `cargo xtask verify fast`; the runner adds 1 SKIP (`generated-drift`) |
| b1. Python folder, no git | PASS: 7 passed, 1 SKIP (`commits`: no VCS); planted faults give FAIL `py-format`, `py-lint`, `py-types`, `py-test` |
| b2. Rust and TypeScript monorepo, git | PASS after two fixes: 13 passed, 1 SKIP (first run); on a work branch, 9 passed, 5 SKIP |
| b3. Multi-repo folder: a git repo and a folder with no git | PASS: `workspace: PASS; 2 of 2 repos ran` after one fix |
| c. Upgrade | PASS: the edit survives, `.harness-new` is written, the unedited file updates |
| d. Policy parity | PASS: 83 examples (core) and 88 (core with rust), 0 failures, 3 known gaps |
| e. Provenance | PASS: no `review` row; with nexo, every file, rule, measure, step, command, hook, skill and agent has a row |

No row in any run was `UNKNOWN`. No `gate.json`, step log or ledger record in the fixtures has
the text `cargo xtask`. The one exception is the nexo round trip, where nexo's own runner is
`cargo xtask`.

## a. Round trip on nexo

- Setup:
  - `git clone --local` of nexo at `51e408a`, then the branch `rt/probe` with two commits:
    1. `harness/project.toml`, copied from `runner/tests/data/project.nexo.toml`, with a
       `Harness-change:` trailer;
    2. a doc-comment line in `crates/nexo-config/src/lib.rs`, a crate with tests.
- The first try put both changes in one commit. That gave FAIL `commits` in the runner: the
  commit changes `harness/project.toml` and has no `Harness-change:` trailer (ruling R-11; nexo's
  xtask has no such rule). Splitting the commit is the fix the message names.
- Tools: `cargo xtask tools install` installed cargo-deny 0.21.0, cargo-llvm-cov 0.9.2 and
  cargo-nextest 0.9.152 into `.harness/tools/bin`. Both runners used those pins.
  `HARNESS_ALLOW_UNPINNED_TOOLS` and `NEXO_ALLOW_UNPINNED_TOOLS` were not set.

| Step | `cargo xtask verify fast` | `harness verify fast` |
| --- | --- | --- |
| agents-md | PASS, 4 examined | PASS, 4 examined |
| links | PASS, 46 | PASS, 46 |
| generated-drift | (no such step) | SKIP: no harness/policy.toml, so harness sync is not set up |
| fmt | PASS, 329 | PASS, 329 |
| clippy | PASS, 215 | PASS, 215 |
| test | PASS, 1570 | PASS, 1570 |
| doctest | PASS, 3 | PASS, 3 |
| unsafe-scope | PASS, 315 | PASS, 315 |
| commits | PASS, 2 | PASS, 2 |
| fails-first | PASS, 1 | PASS, 1 |
| verdict | 9 passed, 0 skipped, exit 0 | 9 passed, 1 skipped, exit 0 |

The only difference is `generated-drift`, a core step that nexo does not have. It reports SKIP
because the nexo clone has no `harness/policy.toml`.

The ignored `nexo_roundtrip_*` tests also passed with `NEXO_DIR` set to the nexo checkout: 32
tests in 5 files, together with the 2 ignored provenance tests (34 ignored tests in all).

## b. Layouts

Each fixture ran `harness init`, then `harness tools install`, then `harness verify fast`.

### b1. Python folder with no git

- `init`: packs python and core, layout folder, vcs none, 97 files. It ended with
  `init: 4 pinned tools are not installed (mypy 2.4.1, pip-audit 2.10.1, pytest 9.2.0, ruff 0.17.6); next: harness tools install`.
- `harness sync --check`: exit 0.
- `verify fast` before `tools install`: exit 4. The message: `step py-format needs ruff 0.17.6,
  and .../.harness/tools/bin/ruff is missing; fix: harness tools install`.
- `tools install`: all 4 pins installed; the log is uv's (`Installed 5 executables: dmypy, mypy, ...`).
- `verify fast`, exit 0:
  - PASS: agents-md, links, generated-drift, py-format, py-lint, py-types, py-test;
  - SKIP: commits (no VCS);
  - advisory: no VCS; the snapshot holds 99 files.
- A planted failing test gave exit 1 and `FAIL py-test: test tests.test_calc test_add_wrong
  failed`. With the test removed, the run passed again: 4 passed, 4 SKIP ("no changed path
  matches" against the snapshot).
- Planted faults on the final build gave exit 1, 4 passed, 3 failed, 0 unknown, each with its
  path:
  - FAIL `py-format`: `ugly.py:1: unformatted: File would be reformatted`;
  - FAIL `py-lint`: ``lintme.py:1: F401 [*] `os` imported but unused``;
  - FAIL `py-types`: `badtype.py:2: Incompatible return value type (got "str", expected "int")`.

  After the faults were removed, the run passed.
- The first run found a pack defect. ruff reads `.gitignore` only inside a git repo, so in a
  folder with no git, `py-format` and `py-lint` checked the virtualenvs of the pinned tools
  under `.harness/tools`. Also, the `py-format` pattern did not match the output of ruff 0.17.
  Fixed in `990af88`.

### b2. Rust and TypeScript monorepo with git

- Fixture:
  - a cargo workspace at the root with `crates/demo` (a test and a doctest), and its
    `Cargo.lock` from `cargo generate-lockfile`;
  - `apps/web` with `package.json`, `tsconfig.json`, an eslint config, a vitest config, one
    `.ts` file and one `.js` file with a test;
  - `git init -b main` and one commit; no remote.
- `init`: packs rust, typescript and core; layout monorepo; unit `web` at `apps/web`; 127 files.
  - The tools line listed 7 pins: cargo-deny, cargo-llvm-cov, cargo-nextest, eslint, prettier,
    tsc and vitest.
  - Init printed the `git config core.hooksPath .githooks` command for the owner to run.
- `verify fast` before `tools install`: exit 4, `step test needs cargo-nextest 0.9.152 ...; fix:
  harness tools install`.
- `tools install`: 3 cargo pins and 4 npm pins installed.
- A new rust project needs a `Cargo.lock` before its first run: the rust steps pass `--locked`.
  The first fixture had none, and `test@web` failed with `cannot create the lock file ...
  because --locked was passed`. After the provider fix below, `clippy`, `test` and `doctest`
  failed the same way. The fixture then got a `Cargo.lock`.
- The first `verify fast` found a runner defect: FAIL `clippy@web` and FAIL `test@web`.
  - Cause: a monorepo with `[[unit]]` rows uses the `globs` package provider by default, so the
    root rust pack's `{packages}` steps got the unit folder `apps/web` instead of crate names.
  - Fix in `6d78bd6`: init writes `[repo] packages = "cargo"` when the root packs include rust
    and the project has units.
- The next run was FAIL on `clippy@demo`, `test@demo` and `doctest@demo`. This is a correct
  finding about the fixture, not a defect. The rust pack adds `[workspace.lints]` and denies
  warnings, and `crates/demo/Cargo.toml` did not inherit the lints, so cargo warned. After the
  fixture added `[lints] workspace = true`, the run passed.
- First run, on `main` with the init uncommitted, exit 0, 13 passed, 1 SKIP:
  - PASS: agents-md, links, generated-drift, fmt, clippy@demo, test@demo, doctest@demo,
    unsafe-scope, fails-first, ts-format-web, ts-lint-web, ts-types-web, ts-test-web;
  - SKIP: commits ("no merge base");
  - every row has a `GATE-DIFF` line `first run: the default branch main is the current branch
    and no origin/HEAD names it; the branch copy ran`;
  - the verdict line ends with `first run (...): steps that need a merge base were skipped`.
- `fails-first` PASSes on the first run because it does not read history: with no merge base
  it compares the changed `.rs` files with `HEAD`, where `crates/demo`'s test already is, so no
  test is new. `commits`, which reads history, reports SKIP.
- Then the init was committed on `main` with a `Harness-change:` trailer. A branch
  `feat/triple` added a function and a test in `apps/web`. Its run, exit 0, 9 passed, 5 SKIP:
  - PASS: agents-md, links, generated-drift, fmt, unsafe-scope, ts-format-web, ts-lint-web,
    ts-test-web (2 tests), commits (1 commit);
  - SKIP: clippy, test ("no crate changed"), doctest, fails-first and ts-types-web ("no changed
    path matches").

### b3. Multi-repo folder: a git repo and a folder with no git

- Fixture:
  - `svc/`: a python package with a test, `git init -b main`, one commit;
  - `web/`: the typescript files of b2, no git.
- `harness init --layout multi-repo` at the root: packs core only, layout multi-repo, vcs none,
  95 files. `harness/workspace.toml` lists `svc` and `web`. Init said to run `harness init` in
  each repo.
- `harness init` in `svc`: packs python and core, layout repo, vcs git, 102 files; 4 pins
  missing. The init was committed with a `Harness-change:` trailer.
- `harness init --layout folder --vcs none` in `web`: packs typescript and core, 97 files; 4
  pins missing.
- `tools install` in each: 4 pypi pins and 4 npm pins installed.
- The first `verify fast` in `web` found a pack defect: FAIL `ts-format`, 52 findings.
  - Cause: `prettier --check .` judged every markdown file the harness installs, AGENTS.md first.
  - Fix in `351105d`: the step checks only `.ts`, `.tsx`, `.js`, `.jsx`, `.mjs` and `.cjs`
    files, with `--no-error-on-unmatched-pattern`.
- After the fix:
  - `svc` alone: exit 0, 7 passed, SKIP `commits` (first run on `main`).
  - `web` alone: exit 0, 7 passed, SKIP `commits` (no VCS), advisory.
  - At the root with nothing changed: `SKIP svc (unchanged)`, `SKIP web (unchanged)`,
    `workspace: PASS; 0 of 2 repos ran`.
  - At the root after a commit on the `svc` branch `feat/shout` and an edit in `web`:
    `workspace: PASS; 2 of 2 repos ran`.
    - svc: 8 passed (agents-md, links, generated-drift, py-format, py-lint, py-types, py-test,
      commits).
    - web: 7 passed (agents-md, links, generated-drift, ts-format, ts-lint, ts-types, ts-test),
      SKIP commits (no VCS).
- Planted faults in `web` (a misformatted file, an unused variable, a type error, a failing
  test) gave exit 1 with each fault parsed:
  - FAIL `ts-format`: `src/ugly.js`;
  - FAIL `ts-lint`: `'unused' is assigned a value but never used`;
  - FAIL `ts-types`: `src/bad.ts:1: TS2322 ...`;
  - FAIL `ts-test`: `test src/double.test.js planted failed`.

  The counts were 3 passed, 4 failed, 0 unknown. After the faults were removed, the run passed.

## c. Upgrade

- v2 was this checkout copied to scratch (without `.git` and build output), with:
  - `VERSION` set to `0.2.0`;
  - a line added to `packs/standards/docs/testing.md` and to `packs/docs/project/docs/layouts.md`.
- v1: `harness init --from <this checkout> --layout folder --vcs none` on a python folder.
  `harness.lock` says `template_version = "0.1.0"`.
- The project added a local line to `docs/standards/testing.md`.
- `harness upgrade --from <v2> --check`: exit 1.
  - The plan: `update docs/layouts.md`, `skip-edited docs/standards/testing.md`.
  - The counts: add 0, update 1, keep 70, skip-edited 1, skip-local 16, remove 0.
- `harness upgrade --from <v2>`: exit 0, `upgrade: done; lock at template 0.2.0`.
  - `docs/standards/testing.md` keeps the local line and does not have the v2 line.
  - `docs/standards/testing.md.harness-new` has the v2 line.
  - `docs/layouts.md` has the v2 line.
  - `harness.lock` says `0.2.0`.
- A second `--check`: exit 0, `upgrade: up to date`.

## d. Policy parity

`policy::parity::tests::template_policy_has_parity_for_every_pack_set` passes. It checks
`template/harness/policy.toml` for the pack sets core and core with rust (the only pack-scoped
rules are `pack = "rust"`):

| Packs | Examples | Failures | Gaps |
| --- | --- | --- | --- |
| core | 83 | 0 | 3 |
| core, rust | 88 | 0 | 3 |

The 3 gaps are the forms the policy marks as Claude-only:

- `git push origin +feat/x` and `git push origin +main` (`git-force-push-plus`);
- `git -c core.hooksPath=/dev/null commit` (`skip-hooks`).

## e. Provenance

`runner/tests/provenance.rs`:

- `every_row_is_settled` always runs and passes: every row parses, has a known action, and none
  is at `review`.
  - The last `review` row was the `gen` command, which nexo's API-10 named but nexo never had.
    Per ruling R-1 it is now `drop`. Its target is
    `packs/standards/docs/api-design.md#API-10`, which no longer names a `gen` command.
- With `NEXO_DIR` set to the nexo checkout, the two ignored tests pass:
  - `provenance: 647 files, 261 rules, 203 measures, 14 steps, 6 skills, 2 agents, all with
    rows`;
  - `provenance: 13 commands, 5 hooks, all with rows`.
  - Files are the `git ls-files` paths. Rules are the `##`-`####` ID headings in
    `docs/standards`. Measures are every QM ID in `quality-measures.md`. Steps are every
    `gates.toml` tier. Commands and hooks are the names in the xtask command and hook dispatch.
  - Skills are `.agents/skills`, and agents are `.agents/agents`.

### Repeat the inventory comparison

The optional [inventory check](../../tools/check_provenance.py) reads a Nexo commit without changing the checkout.
It compares names in all eight groups. It ignores local edits and Git replacement objects.
Use a complete local clone, Git and Python 3.11 or later on macOS or Linux.

1. Set `NEXO_DIR` to the path of the Nexo clone. From the template root, run the command below.
   Expect `file 647 observed, 0 missing` and exit 0 for the original revision.

   ```sh
   original=$(git --no-replace-objects -C "$NEXO_DIR" rev-parse --verify '51e408a^{commit}') &&
     python3 -B tools/check_provenance.py "$NEXO_DIR" "$original"
   ```

2. Repeat with the full commit ID under review. Save the source ID and the inventory SHA-256 with the counts.
   Exit 1 means missing rows. Exit 2 means the comparison could not finish. Check the error before you repeat.
3. For a private comparison, set `candidate` to a separate copy of the complete inventory.
   Set `revision` to the full commit ID. Run the command below in a private terminal.
   Expect `Source` followed by that ID. Keep any listed names outside the public repository.

   ```sh
   python3 -B tools/check_provenance.py "$NEXO_DIR" "$revision" --inventory "$candidate" --names
   ```

4. Check behavior separately. Use the template root at the commit under review.
   Set `digest` to the 64 digits after `Inventory SHA-256` in step 3.
   Use absolute paths for `candidate` and `NEXO_DIR`. Run the following in a private shell.
   The hook test checks all three execute bits. A restrictive file creation mask can remove two at checkout.
   Keep the temporary parent private. Report a mode mismatch separately.
   Expect the same digest before Cargo starts. For the original revision, expect 34 passes across six test summaries and exit 0.
   On a mismatch, expect `Check the inventory digest.` and exit 2. Repeat step 3 before you continue.

   ```sh
   (
     set -eu
     trial=$(mktemp -d)
     trial=$(CDPATH= cd -P -- "$trial" && pwd -P)
     printf 'Private folder %s\n' "$trial"
     git clone --quiet --no-local --no-checkout -- "$NEXO_DIR" "$trial/source"
     git -C "$trial/source" switch --quiet --detach "$revision"
     test "$(git -C "$trial/source" rev-parse HEAD)" = "$revision"
     git clone --quiet --no-local . "$trial/template"
     test "$(git -C "$trial/template" rev-parse HEAD)" = "$(git rev-parse HEAD)"
     table="$trial/template/docs/provenance.toml"
     test -f "$table" && test ! -L "$table" || exit 2
     cp "$candidate" "$table"
     actual=$(python3 -c 'import hashlib, pathlib, sys; print(hashlib.sha256(pathlib.Path(sys.argv[1]).read_bytes()).hexdigest())' "$table")
     test "$actual" = "$digest" || { echo "Check the inventory digest." >&2; exit 2; }
     printf 'Inventory SHA-256 %s\n' "$actual"
     cd "$trial/template/runner"
     NEXO_DIR="$trial/source" cargo test --locked --offline --no-fail-fast --test 'nexo_roundtrip_*' --test provenance -- --ignored
   )
   ```

5. Save the two commit IDs, the digest and the test results privately. Remove only the printed temporary folder.
   The temporary template copy contains a private file. Never push it.

A matching name cannot establish that the rule text, implementation or outcome stayed the same.
See the [trial limits](../plans/active/production-readiness.md#can-one-inventory-gap-hide-another).

## Fast deadline (ruling R-19)

A project can [set the fast deadline](ci-tools.md#set-the-fast-deadline). The default is 480 seconds.
`init` warns if the step limits exceed it. At the deadline the active step fails with a timeout.
Each pending step also fails.

- `tests/fast_budget.rs` checks the default, a longer limit and an actual one-second timeout.
- `tests/verify_runner.rs` `fast_tier_deadline_fails_remaining_steps`;
- `src/commands/verify/tests.rs` `check_past_the_deadline_fails_with_timeout`;
- `tests/fast_budget.rs`: an over-budget run prints the `budget:` line first and still runs;
- `init` tests `a_rust_and_python_monorepo_warns_about_the_fast_budget`.

No acceptance fixture went over the budget.

## Test suites, run in `runner/`

| Check | Result |
| --- | --- |
| `cargo test --locked --offline` | exit 0: 917 passed, 0 failed, 34 ignored (838 lib tests plus the integration tests) |
| the 34 ignored tests, with `NEXO_DIR` | 34 passed |
| `cargo clippy --locked --offline --all-targets -- -D warnings` | clean |
| `cargo fmt --all --check` | clean |
| `RUSTDOCFLAGS="-D warnings" cargo doc --locked --offline --no-deps` | clean |

## Dogfood

This repo has its own harness in `harness/`. `runner/target/release/harness verify fast` at
`afa411d`, exit 0:

- PASS: agents-md, links, generated-drift, commits (13 commits), runner-fmt, runner-clippy,
  runner-test;
- each row has a `GATE-DIFF` line, because `main` has no `harness/gates.toml` yet.

## What did not run, and why

- No CI run. Nothing was pushed; the branch is local. The workflows that `harness sync` wrote
  in `.github/workflows/` have not run on a forge. One risk is not checked: the dogfood runner
  steps call `cargo ... --offline`, so a fresh CI machine must fetch the runner's dependencies
  first (the `install_harness` line, `cargo install --locked --path runner`, fetches the build
  dependencies but not the dev-dependencies).
- Full tier (`verify full`) was not part of the acceptance set and was not run on the fixtures.
  It covers `deps-policy`, `diff-coverage`, `test-all`, the audits and `links-online`, and
  several of those need the network.
- The go pack ran in no layout fixture; the acceptance set names no go fixture. Its 3 go pins
  (gotestsum, golangci-lint, govulncheck) installed with `go install`, which showed that install
  kind works. No go step ran.
- `pip-audit` and `ts-audit` are `ci_only` or full-tier steps, so no fixture ran them.
- Hooks were not enabled in any fixture: an agent may not set `core.hooksPath` (ruling R-9).

## Proposed decisions in this work

Each is marked Proposed for the owner and logged in [rulings.md](../rulings.md) as R-23 to R-27.

- Dogfood:
  - The harness of this repo was written by hand from a core-only init. A rust-pack init would
    have written a root `Cargo.toml` and root rust files, but the runner keeps its own
    workspace in `runner/`.
  - The runner steps are generic `exit-code` steps with `dir = "runner"`.
  - `[agents] tools = []`.
  - There is no `harness.lock`, because this repo is the template and never upgrades.
- The file walk skips folders that hold `CACHEDIR.TAG`, such as cargo's `target/` below the
  root. It also skips nested projects with their own `harness/project.toml`, such as `template/`
  or a repo in a multi-repo folder.
- Tool pins:
  - The pins of pytest, mypy, eslint and vitest are isolated tools. A project whose tests or
    configs import its own dependencies still installs those dependencies itself. The CI setup
    lines do that for typescript (`npm ci`).
  - The pinned majors are tsc 7.0.2 and vitest 5.1.2, the current releases when the packs were
    written.
- Init writes `[repo] packages = "cargo"` for a rust root with units (b2).
- The typescript format step checks only code files (b3).

## Tests that changed their assertions

Each commit carries a `Test-change:` trailer.

- `0cdeaf3`: three `default_name` tests rewritten for ruling R-16. They pinned the old local
  refusal and now assert a first run on the same scenarios:
  - `default_branch_equal_to_current_branch_is_a_first_run`;
  - `local_detached_self_naming_file_is_a_first_run`;
  - `file_name_at_head_second_parent_is_a_first_run`.
- `739f4b2`: the gates loader test that pinned the over-480 s refusal now asserts the load and its
  budget, per ruling R-19 (`fast_tier_over_the_deadline_loads_with_its_budget`).

## Compare GitHub links offline

**Proposed (R-278).** Use this probe to investigate a failed link check.
Keep the scheduled check and its result. A local object cannot prove that a reader has access.

Use Python 3.11 or later and Git in a trusted environment. Use the same Lychee version, files and exclusions as CI.
Run the command below from the project checkout. Set `template` to this template checkout.
Set `source` to the root of a trusted clone for `owner/repo`. You supply this mapping.
Keep the dump private. A dump can include URLs and local paths.

```sh
dump=$(mktemp)
lychee --no-progress --dump '**/*.md' > "$dump" &&
  python3 -B "$template/tools/probe_git_links.py" owner/repo "$source" "$dump"
```

Check one repository per run. Use `--pin main=ID` to map one branch to a known full commit ID.
Use the revision from the incident. A branch can move between runs.
The probe reads Git objects without a checkout change or a network request.
It accepts literal HTTPS GitHub `blob` and `tree` URLs. Use the exact repository name and case.

| Output | Meaning |
| --- | --- |
| `found` | A tree, text file or line range exists at the selected commit. |
| `broken` | The path is absent from a complete tree or the line range is invalid. |
| `unknown` | Missing evidence, unsupported input or an unverified anchor. Inspect the dump row. |
| `other` | Outside the selected URL prefixes. Includes other repositories, pull requests and runs. |
| `blobs` | Distinct file objects requested across all selected commits. |

Rows start at 1. A heading candidate is a text match. Confirm the rendered anchor separately.
Queries, percent escapes, symlinks and unpinned refs cannot establish a match.
Files must decode as UTF-8. Only tab, CR and LF are allowed among C0, DEL and C1 control characters.
These byte checks cannot identify every binary format or prove that GitHub displays the content as text.
Exit 0 means all selected targets were found. Exit 1 means at least one is broken.
Exit 2 takes precedence for any unknown, no selected targets or incomplete input.
A complete line at the end cannot establish that the producer included every target. Check the producer exit and totals.

Use a UTF-8 dump with a final newline, at most 50,000 rows and 4 MiB.
Git has one 15 s budget and 32 MiB of output across all commands.
Run `python3 -B -m unittest tools.test_probe_git_links` in the template checkout.

### Replay a saved link report

**Proposed (R-279).** Keep the exact dump. A second Lychee run can change the row order.
Save stdout separately from stderr. Repeat the same repository and any `--pin` option.

```sh
report=$(mktemp)
python3 -B "$template/tools/probe_git_links.py" owner/repo "$source" "$dump" > "$report"
python3 -B "$template/tools/probe_git_links.py" owner/repo "$source" "$dump" --check-report "$report"
```

| Field | SHA-256 input |
| --- | --- |
| `dump-sha256` | All original dump bytes, including line endings and unselected rows |
| `selection-sha256` | UTF-8 fields separated by NUL. Use `git-links-v1`, the exact repository name and the pin string or an empty field. |

Replay recomputes every result and compares the entire report, up to 2 MiB.
A match prints the same report and preserves exit 0, 1 or 2.
A mismatch prints no rows and returns 2 with a diagnostic on stderr.
Keep the report private. A hash cannot prove who produced it.
The checkout path can differ. The operator still verifies the repository mapping.

In this template, changes to the probe, its tests or the shared process reader run
`git-links-test` in the fast tier. Inspect the report and the test log.
One command runs the suite. A report can contain failures even when the tier succeeds.
The CI status line shows `REPORT` for both outcomes. Check the findings locally before merging.
