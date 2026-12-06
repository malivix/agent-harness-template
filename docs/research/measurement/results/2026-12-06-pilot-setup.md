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
- **Pilot set:** first 7 tasks; after the fixes below, 10.

## Arm recipes, as fixed by the checks

| Arm | What the agent finds in the repo |
| --- | --- |
| Bare | Code, tests, build files and project docs. Removed: `AGENTS.md` and `CLAUDE.md` at any depth, `.claude`, `.codex`, `.agents`, `.github`, `.githooks`, `harness/`, `xtask/`, `docs/standards`, `docs/quality`, and `.worktreeinclude`. The `xtask` workspace member and the workspace dependencies only it used are removed, and `Cargo.lock` is refreshed. |
| Own | nexo as it was at the base commit, with `core.hooksPath` set to `.githooks` and nexo's installed pinned tools in `.harness/tools`. At base, `cargo xtask verify fast` gives 7 passed and 2 skipped. |
| Template | Bare plus `harness init --packs rust` from agent-harness-template, pinned to `origin/main` at `210abdd` (an export, with the `harness` binary built from it), with hooks wired, the pinned tools installed, the `harness` binary on `PATH`, and `link_scope` narrowed to the template's own `docs/standards`. At base, `harness verify fast` gives 9 passed and 2 skipped. |

**Proposed:** each harness arm starts green at base, as an adopter's repo is after adoption. Setup friction is K10 (time to green) and is measured apart from this pilot.

Each fix came from a check:

1. **Nested instruction files.** The first calibration run showed the bare arm still held `crates/AGENTS.md`, and Codex read it. Instruction files are now removed at every depth.
2. **Hooks and pinned tools.** At base, neither the own arm nor the template arm could run its own checks: `.harness/tools` is git-ignored and no hooks were wired. Both arms now get what an adopter has after setup.
3. **Stale lock and adoption residue.** Stripping the `xtask` member left `Cargo.lock` stale, so every `--locked` cargo call failed in the bare and template arms; the calibration run hit this too. In the template arm, verify also failed at base: on 4 workspace dependencies that only `xtask` used, and on 97 links in nexo's older docs to anchors of nexo's own standards, which the template's standards files replace.
4. **Relative paths.** A relative work root made `codex exec --cd` resolve inside the bay, and the run exited at once with nothing recorded. Paths are now absolute, and every record keeps the stderr tail and the raw event stream.

## What the first real runs changed (task fairness)

Each fix below came from a run that failed in every arm for a reason the arm could not influence. A task like that cannot separate arms, so it only adds noise.

1. **Fixtures.** PR 113's hidden test reads `tests/examples/*.toml`, which the importer had put in the gold patch. Every file under `crates/*/tests/` is now hidden test material.
2. **Interface.** PR 113's hidden test calls `Document::policy`, `Policy::Rules` and an `Unreadable.reason` field, and the PR description names none of them. Every arm's prompt now gets an Interface section: the signatures, never the bodies, of the new public items the hidden tests reference. A scoping bug in that extractor put a `ConfigError` variant under `Layer` for PR 138. The template agent spotted the impossible interface, ran `harness blocked` and stopped, as its rules say. Each hunk now takes its enclosing item from git's hunk header.
3. **Test dependencies.** PR 126's hidden tests import `tempfile`, a dev-dependency only the gold adds. The prompt now lists the dev-dependencies the gold adds to crates that own hidden tests.
4. **Gold per arm.** In PRs 113, 117 and 136, the gold's `Cargo.toml` and `Cargo.lock` hunks did not apply to a stripped arm. Admission now applies the gold to the task repo, runs the arm's recipe on the result, and diffs that against the arm's base.

All 10 tasks (113, 117, 125, 126, 128, 129, 133, 135, 136, 138) are admissible on every arm. Runs made under an older prompt were discarded.

**Proposed: pass rate as the comparison signal.** Tests taken from a real PR also pin details its description never states, such as exact messages, exit codes and golden snapshots. Even a strong solution misses some of them. One bare run on PR 128 passed 49 of 56 hidden tests and still counts as unresolved. So the binary "resolved" verdict (K3) stays as the strict measure, and arms are compared mainly on the hidden-test pass rate. `gan pilot-score` computes it after the timed runs.

**Pinned template.** The first runs read the live agent-harness-template checkout, which another session was changing mid-run. The template arm now comes from a fixed export, and the template-arm runs made before the pin were discarded.

**Limitation: Codex ignores project config.** `codex exec` reports "Untrusted project-local configuration is disabled", so the own and template arms run without their `.codex/` config (rules and hooks). Both harness arms lose it equally. The only switch, `--trust`, writes trust entries into the owner's `~/.codex/config.toml`, so the owner decides it. A `-c projects.<path>.trust_level` override does not lift the check.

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

- **The matrix:** Codex across 10 tasks × 3 arms × 3 trials, which is 90 hoists, followed by scoring and the report. Restarted at 2026-12-06 18:20 CET after the fixes above.
- **Claude Code runs:** they need the owner to sign the `claude` CLI in.
