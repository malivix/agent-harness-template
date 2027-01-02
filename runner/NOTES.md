# Notes for the runner crate

Status: **Proposed**
Owner: agent
Date: 2026-12-23

Read this before you change `runner/`. It holds what the code does not show by itself. The reasons are in the [design](../docs/design.md), and R numbers are [rulings](../docs/rulings.md).

## Build and test

Run these in `runner/`. Cargo started elsewhere does not find `rust-toolchain.toml` and can pick another compiler (R-137).

| Need | Command |
| --- | --- |
| One test | `cargo test --locked --offline <test-name>` |
| All tests | `cargo test --locked --offline` |
| Lints | `cargo clippy --locked --offline --all-targets -- -D warnings` |
| Format | `cargo fmt --all --check` |
| Docs | `RUSTDOCFLAGS="-D warnings" cargo doc --locked --offline --no-deps` |
| Pack tests that download tools | `cargo test --locked --test packs_e2e -- --ignored` |

- Dependencies are pinned with `=`. A new one is the owner's decision. Cargo refuses a crate version younger than 7 days.
- `unsafe` code is forbidden. `clippy.toml` bans some standard functions and gives the rule ID for each.
- Write to stdout and stderr only through `src/output.rs`.
- A text of `verify` is a `Problem`, `Block` or `RunText` of `src/message.rs`. `Row.shown` holds what the screen says, `Row.lines` what `gate.json` and the ledger say. Do not print a row's lines. Tool output goes into `Problem::quote`: no line of it can then start a CI command, and a cut run keeps the line of it that says why. `RunText::lines` hides known tokens (`checks::secrets::hidden`); do not print a problem another way.
- Whole outputs are in `tests/data/output/`. A failing comparison prints the new text; read it before you copy it into the file.
- Two test runs in one checkout can delete each other's fixtures (OQ-003). Use separate checkouts for concurrent runs.
- Integration tests take a folder from `tests/support` (`Scratch`). Unit tests use `fixture::Fixture`.

## Change a setting or a key

1. Release the reader first. Older pinned runners refuse an unknown key, and so does the runner that CI builds at the merge base: it reads the branch's `harness/project.toml` and `harness/quality.toml`. Merge the new reader, then use the key in a later pull request.
2. Add a `project.toml` key to `docs/guide/project-settings.md` with its default. The test `the_guide_lists_every_key_with_its_default` compares them.
3. If the key decides what CI installs, who owns a path or which branch is the default, add it to `TRUST_KEYS` in `src/config/project/trusted.rs` (R-80).

Of the `[paths]` keys, the code reads only `scratch`. The other folders are fixed in the code, so a change to those keys has no effect.

## Change a check

- `CheckContext` has two project files. Judge a change by `policy`, the trusted copy. `project` is the branch's copy, which the change can edit.
- A finding needs a quality row for its QM ID. A step that examined nothing gives `no result`, so set the examined count.
- A step without `parser` uses the parser with the name of its ID. Generic parsers are in `GENERIC` and all others in `PARSERS`, both in `src/parsers.rs`.
- `src/parsers/evidence.rs` reads what a test runner prints: one reader per runner, for a whole run and for one that a time limit cut. A reader takes the lines it understands, so that the next one does not read the output of an inner run. Its test data in `tests/data/tests` is real output; record a new version of a runner there. After a time limit only this module reads the output, because a report can be cut.
- `evidence` never changes whether a step fails. A missing report keeps `examined = 0`.
- A parser that reads a file takes it through `new_report` in `src/parsers.rs`. Do not compare the time of a file with a clock: that let a report of the last run count.
- A check that compares with the merge base and can judge open edits on the default branch goes into `HEAD_CHECKS` in `src/verify/plan.rs`. It then gets `HEAD` as the merge base.
- Add a check that must survive a branch that deletes it to `CORE_CHECKS` in `src/verify/plan.rs` (R-28).
- Add a file that judges changes to `CORE_PATHS` in `src/checks/protected_diff.rs`. Its `xtask/` prefix stands for `[harness] crate_dir`.
- Do not move `src/verify/base.rs`. CI looks for that path to decide whether the merge base can run the core checks.
- To remove a command or a check, add it to `src/retired.rs`. Older projects still call it (R-369).

## Build a part of the measure engine

The [design](../docs/measure-engine.md) has the reasons; the types say who owns what and which error means what. Start at the head of `src/engine.rs`.

- A part that is not built returns `Reason::NotBuilt` or `HarnessError::not_built`. Never return an empty result for it: that reads as "nothing found".
- To build a unit, replace the constant `UNIT` in `src/measures/<unit>.rs`. Its rows are in `src/measures/<unit>.toml`, and it can use only the facts that they name. When some of its rows stay planned, `Unit::builds` says false for them.
- A join that goes through all files uses `in_runs` (`src/engine/project/workers.rs`). Each thread has its own `Work`, and the steps are added up afterwards, so neither the result nor the limit depends on the number of threads.
- Rows are judged in one place, `measures::run`. The step, the fixtures and the answer of an adapter all go through it.
- The fault, the look-alike and the limit of a row are cases in `../fixtures/measures/<unit>/<row>/cases.toml`. The test `every_built_row_proves_itself` runs them all and refuses a built row without them. Write many alike files or lines as numbers, `m@01..29@.py`, and what the change leaves alone under `both`; `RowCases::read` says how. The cases are built into the runner: name a new folder in `src/fixture/planted.rs`, and build the runner again after an edit of a case. Never run cases from the project that is checked: they name files that are written, and some are run.
- `counted` in the text of a row says that its findings are never called worse, always or up to a value. `Standing::Counted` in `src/profile/standing.rs` decides it, also for values of the whole project. A row that is medium or has a limit of the project (`has_own_limit`) is never only counted.
- Findings reach the screen only through `profile::finish`. Do not print a second list.
- Draw from `Fuel` in a reader and from `Work` in a join or a unit before each loop over more than the input.
- After a change to a lexer or a tree reader, compare `cargo run --release --example engine_dump -- <language> <folder>` with the second reader in `../tools/engine-oracle/`. The example `engine_path` runs all built parts over one folder and prints counts and times.
- Raise the level of a row only in `src/measures/proof.toml`, with the experiment that showed it. `starts` in the catalog is only for what an older check really did, with its level. A row on `links` that reads Rust stays weak all the same, see `Row::level`.
- A reader in `src/formats` that looks again at text it has read, or repeats a name for each row, draws work for it. Add such a text to the tests in `src/formats/tests.rs`.

## Messages

Write the command in a message as `cargo xtask`. The output module replaces it with `[project] runner`, which is `harness` by default.

Use the check result to build annotations. Never parse rendered text for a position or a status. Only the top-level CLI owns the live display. The child wait loop updates elapsed times. Keep the final result complete when a failure was already printed.

## Files that tests compare

| You change | Then check |
| --- | --- |
| `harness/*.toml` of this repository | `tests/dogfood.rs`. For `policy.toml` also the commands in `src/policy/agent_rules.rs`. |
| `packs/rust` or `packs/core` | `src/pack/merge/tests.rs` compares the steps, quality rows and tool pins with the copies in `tests/data/roundtrip/`. Change both. |
| A new pack | The list in `every_shipped_pack_loads` in `src/pack.rs` |
| `template/harness/*.toml` | Unit tests compile these files in |

## Traps

- `git::show` remembers files below `harness/` at a full commit ID, for one process. Never do this for a branch name or the index: both can change during a run.
- The tests are built with `opt-level = 1`, because without it they take 1.6 times the user time. CI uses 0 for the install, clippy and the tests, since it builds everything anew and that takes four times the work with 1. `ci-branch.py` and `ci_env` of these steps name the level, and it must be the same: else Cargo builds all crates again.
- `ci-branch.py` builds in the folder that `verify` later gives to the checkout, `harness-<hash>` below the target folder, see `src/verify/build_folder.rs`. In another folder no step finds that build.
- A test never compares times: that breaks on a busy machine. Count starts of Git or steps. `counted::assert_linear` counts what the budgets draw and what calls `counted::add`. A search or comparison that draws no budget calls `add`, else the test does not see it. The work must stay on the thread of the test, as `Case::judge` does it.
- The number of Git starts sets the time of the test suite: the system starts about 1,000 in a second, on any number of threads. `Fixture::branch` makes a branch without one. It writes no reflog, so `git switch -` does not know the branch before it.
- Two fixtures that exist at once need two names, else the tests write into the files of each other. `Fixture::new` refuses the second one.
- A Rust merge-base build runs in its own worktree with its own target folder. Never point it at the checkout's `target/` (R-226).
- A test with a new `HOME` in which the runner starts `rustc` or `cargo` calls `share` from `tests/support/toolchain.rs`. Without it rustup installs a whole toolchain into the fixture, over the network, in 5 s or more.
- In a folder without Git, `verify --ci` can exit 0 with `advisory: no VCS`. It proves nothing about history.
- Exit codes: 0 pass, 1 failed, 2 usage, 3 configuration, 4 environment.
