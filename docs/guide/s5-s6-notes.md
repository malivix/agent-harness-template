# S5 and S6 notes: layouts and the improvement loop

Status: **Proposed**
Owner: agent
Date: 2026-12-05

What stages S5 (layouts: monorepo, multi-repo, workon, leases) and S6 (ledger, improve, owner queue, protected judges, stats) built in `runner/`, how it was tested, where it leaves the design, and what the owner should decide. Init, sync, upgrade and the policy hook (S3/S4) are not here.

**Later change.** R-369 removed leases with their `THEIRS` rows, the hash chain with `ledger verify`, `improve` and `upstream`.
The text below records the first build.

## Built

### S5

- `harness/workspace.toml` with `[[repo]] path, name` (`runner/src/workspace.rs`): load and validate (no `..`, no duplicate names), find the nearest root, resolve inherited files (repo copy, then root copy), and decide whether a path may be edited.
- Workspace `harness verify [fast|full] [--repo <name>] [--all-repos]` at the root (`runner/src/commands/verify/workspace.rs`): runs each changed repo checkout, including linked worktrees as `<repo>@<branch>`, prints `== repo X ==` sections and a last line `workspace: PASS|FAIL; n of m repos ran; failed: ...`.
- `harness workon <repo> <type>/<name> [--from]`, `--list`, `--remove <repo> <branch>` (`runner/src/commands/workon/workspace.rs`). A repo without git is refused.
- `harness workspace list | check-edit <path>` (`runner/src/commands/workspace_cmd.rs`).
- Policy rule `multi-repo-outside-worktree` in `template/harness/policy.toml`, a new block only, `enforced_by = "hook:policy"`, with the Codex gap.
- Monorepo: `[[unit]]` paths may be globs; changed files map to units; a shared build input marks every unit; a `scope = "changed-units"` step with `{packages}` runs per unit as `<step>@<unit>` (`runner/src/commands/verify/per_unit.rs`, `runner/src/verify/packages.rs`).
- Leases: `harness lease take|release|list` (`runner/src/lease.rs`, `runner/src/commands/lease.rs`) and `THEIRS` rows (`runner/src/commands/verify/theirs.rs`).
- Docs: `packs/docs/project/docs/layouts.md`, linked from `packs/docs/project/docs/README.md`.

### S6

- Hash-chained ledger with a closed taxonomy (`runner/src/ledger.rs`, `runner/src/ledger/classify.rs`) and `harness ledger verify|list|add`. `verify`, `blocked` and the owner queue write records.
- `harness improve [--max N] [--since] [--force]` with the promotion ladder, proposal files `docs/harness/proposals/<date>-<slug>.md`, one change in flight, `--force` only at a terminal (`runner/src/commands/improve*`).
- `harness owner-queue add|list|ask` (`runner/src/commands/owner_queue.rs`); `harness blocked` in a headless run prints that ask = deny and records the report.
- Protect the judges: the commits check requires a `Harness-change:` trailer on commits that touch `[commits] harness_change_globs` (ruling R-11), read from the merge-base copy; a test pins that a branch changing a core check is judged by the merge-base copy (`runner/src/verify/base.rs`).
- `harness stats [--since]` with a minimum sample of 10 (`runner/src/commands/stats.rs`).
- Docs: `packs/docs/project/docs/improve.md`, linked from `packs/docs/project/docs/README.md`.

## Test results

Run in `runner/` on 2026-12-05:

- `cargo test --locked --offline`: 762 unit tests and 12 integration test files pass, among them `tests/multi_repo.rs` and `tests/monorepo.rs`.
- `cargo clippy --locked --offline --all-targets -- -D warnings`: clean. `cargo fmt --check`: clean.

Acceptance, all in `tests/multi_repo.rs` on `fixtures/multi-repo` (repo-a with git and a bare origin, repo-b without git):

| Acceptance item | Result |
| --- | --- |
| verify at the root prints two sections | pass: `== repo repo-a ==` (SKIP, unchanged) and `== repo repo-b ==` (advisory: no VCS), `workspace: PASS; 1 of 2 repos ran` |
| a failing change in repo-a is attributed | pass: `== repo repo-a@fix/subtract ==` then `FAIL unit`, `failed: repo-a@fix/subtract` |
| the ledger chain verifies | pass: `harness ledger verify` exit 0, two `test-fail` records with repo and session |
| improve writes a proposal after two failures | pass: one file, `Rule: QM-38`, with a Prediction section |
| owner-queue ask asks one question | pass: one `?`, both open items listed |

`tests/monorepo.rs` checks per-unit rows (`check@api`, `check@web`), a failure in one unit, and a shared build input marking every unit. A manual run of the same story plus leases, stats and a green fix behaved as expected.

## Deviations from the design

- **Harness-change on by default.** nexo's xtask had no such check. The template default globs are `harness/**`, `packs/**`, `runner/**`, `.agents/**`, `template/**`; `[]` turns it off. The commit-msg hook does not check it; the `commits` step in verify does. Narrowed by R-344: `harness init` now writes `[]`, and only a file that omits the key gets these globs.
- **THEIRS needs finding paths.** An exit-code step has no paths, so its failure stays `FAIL` even when the file is leased by another session.
- **Flaky** is recorded only on a clean git head (a row passes on the head where it last failed). No-VCS repos never get `flaky`.
- **Workspace verify refuses `--ci`.** CI runs inside each repo.
- `gate.json` does not carry the THEIRS note of the verdict line.
- Per-unit rows lose the unpinned-tool note keyed by the base step ID.
- The ledger's last line is protected only by the `harness-state` policy rule, since nothing chains after it.
- Inheritance is resolved and shown by `harness workspace list`; emitting the root's policy, standards and skills into a repo is left to `harness sync` (S4).
- Not built from D-7: the catch rate on a seeded-defect set, and `harness upstream`.
- The task named `docs/layouts.md`; the consumer docs went to `packs/docs/project/docs/layouts.md` and `packs/docs/project/docs/improve.md`, because a project reads them as `docs/` and the runner's messages point there.
- `harness workspace check-edit` finds the workspace from any folder below it (a repo's own `harness/` does not hide it), resolves a relative path against the current folder, and resolves symlinks, so the absolute path an edit hook sends is judged the same as a root-relative one.

## Proposed decisions

All need the owner's yes:

1. Worktrees live at `<root>/.worktrees/<repo>/<branch-slug>`.
2. THEIRS: a `FAIL` row whose every finding path is leased by one other live session becomes a `REPORT` row `THEIRS <session>: was FAIL: ...`; never green, not failing this run; ignored on `--ci` and without a session ID.
3. Session ID order: `HARNESS_SESSION`, `CLAUDE_CODE_SESSION_ID`, `CODEX_SESSION_ID`.
4. Ledger and leases live at the workspace root (else the main checkout), git-ignored.
5. Ladder thresholds: twice for a rule or gate, 10 clean runs for a planted test; proposals default to 3 per run; prediction check date 14 days ahead; stats minimum sample 10.
6. Harness-change default globs as above.
7. The policy hook enforces `multi-repo-outside-worktree` by calling `harness workspace check-edit <path>`. The rule uses two keys the S4 policy parser must accept: `layout = "multi-repo"` and the `{repo}` placeholder in `globs`.
8. The source order in `packs/docs/project/docs/layouts.md` adds recorded owner decisions between the owner in the task and accepted ADRs; the rest is the standards order (ADRs, standards, plans, research).
