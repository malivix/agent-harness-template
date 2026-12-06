# Pilot setup and calibration, 2026-12-06

Phase 2 of the [measurement spec](../spec.md). This note records the task set, the arm checks and the first calibration run. It holds no arm comparison yet.

## Tooling (gantry, local)

| Command | What it does |
| --- | --- |
| `gan import-pr` | Turns a merged nexo PR into a held-out task: the base snapshot, its integration test files as hidden tests, the rest of the diff as the gold patch, and the PR title and description as the prompt. |
| `gan grade` | Gold validation on the untouched base: the base fails the hidden tests and the gold patch passes them. |
| `gan pilot-admit` | The same gold validation after each arm recipe ran, with gold hunks on removed harness paths dropped. |
| `gan pilot` | One hoist: prepares the arm, starts the agent CLI headless in a bay, harvests the diff, grades it with the hidden tests and writes a record. |
| `gan pilot-report` | Per agent, model and arm: resolved, escaped and timed-out counts as k/n, plus medians of wall time, tool calls, tokens, agent cost and diff size. |
| `scripts/pilot-matrix.sh` | Runs the matrix one hoist at a time, rotates the arm order by trial and task, and resumes after a stop. |

## Task set

16 nexo PRs (113 to 138) that change both `crates/*/src` and `crates/*/tests/*.rs` were imported.

- **Gold validation:** 15 of 16 are admissible. PR 127 is not: its hidden test already passes at base.
- **Prompt check:** the hidden tests of 8 admissible tasks use crate names that do not exist at base and that the prompt never names, such as new types, functions and test fixtures. Every arm would fail to compile them, so they would measure nothing. Those 8 are held back. They can return later with the interface added to every arm's prompt.
- **Pilot set:** 7 tasks: 113, 126, 128, 133, 135, 136 and 138. Their gold patches run from 42 to 3,109 lines.
- **Per-arm admission:** all 7 are admissible on the bare, own and template arms.

## Arm recipes, as fixed by the checks

| Arm | What the agent finds in the repo |
| --- | --- |
| Bare | Code, tests, build files and project docs. Removed: `AGENTS.md` and `CLAUDE.md` at any depth, `.claude`, `.codex`, `.agents`, `.github`, `.githooks`, `harness/`, `xtask/`, `docs/standards`, `docs/quality`, and `.worktreeinclude`. The `xtask` workspace member and the workspace dependencies only it used are removed, and `Cargo.lock` is refreshed. |
| Own | nexo as it was at the base commit, with `core.hooksPath` set to `.githooks` and nexo's installed pinned tools in `.harness/tools`. At base, `cargo xtask verify fast` gives 7 passed and 2 skipped. |
| Template | Bare plus `harness init --packs rust` from agent-harness-template (commit `ceb8fcd`), with hooks wired, the pinned tools installed, the `harness` binary on `PATH`, and `link_scope` narrowed to the template's own `docs/standards`. At base, `harness verify fast` gives 9 passed and 2 skipped. |

**Proposed:** each harness arm starts green at base, as an adopter's repo is after adoption. Setup friction is K10 (time to green) and is measured apart from this pilot.

Each fix came from a check:

1. **Nested instruction files.** The first calibration run showed the bare arm still held `crates/AGENTS.md`, and Codex read it. Instruction files are now removed at every depth.
2. **Hooks and pinned tools.** At base, neither the own arm nor the template arm could run its own checks: `.harness/tools` is git-ignored and no hooks were wired. Both arms now get what an adopter has after setup.
3. **Stale lock and adoption residue.** Stripping the `xtask` member left `Cargo.lock` stale, so every `--locked` cargo call failed in the bare and template arms; the calibration run hit this too. In the template arm, verify also failed at base: on 4 workspace dependencies that only `xtask` used, and on 97 links in nexo's older docs to anchors of nexo's own standards, which the template's standards files replace.
4. **Relative paths.** A relative work root made `codex exec --cd` resolve inside the bay, and the run exited at once with nothing recorded. Paths are now absolute, and every record keeps the stderr tail and the raw event stream.

## Calibration: Codex, bare arm, PR 133 (one run)

| | |
| --- | --- |
| Model | `gpt-6.2-astra`, the configured default, reasoning effort medium |
| Resolved by the hidden tests | yes |
| Wall time | 82 s |
| Tool calls | 14 shell commands, 2 file edits |
| Tokens | 20.8k uncached input, 1.4k output, 440k cache read |
| Diff | 3 files, 23 lines |

This run predates the nested-file fix, so its arm was not fully bare: Codex read `crates/AGENTS.md` and the nexo rule files. It counts as a check of the pipeline, not as a data point.

## Not yet done

- **The matrix:** Codex across 3 arms × 7 tasks × 3 trials, which is 63 hoists. Trial 1 (21 hoists) started at 2026-12-06 16:00 CET.
- **Claude Code runs:** they need the owner to sign the `claude` CLI in.
