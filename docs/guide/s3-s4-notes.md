# S3 and S4 notes: runner commands and language packs

Status: **Proposed**
Owner: agent
Date: 2026-12-05
Branch: `worktree-agent-a8a628d62c36f5cb6`

What stages S3 (the `init`, `sync` and `upgrade` commands) and S4 (the packs) built, the test
results, where the work left the brief, and the questions for the owner. Every design call
below is the agent's, under the autonomy rule, and is **Proposed**.

## What was built

S4, the packs:

- `docs/packs.md` holds the `pack.toml` schema. `runner/src/pack.rs` loads a pack;
  `runner/src/pack/merge.rs` merges packs into gates.toml, quality.toml, tools.toml and the
  project keys.
- `packs/core`: the neutral steps. Fast: `commits`, `agents-md`, `links`, `generated-drift`.
  Full: `protected-diff`, and `test-lists` when a pack has a test list. Scheduled:
  `links-online` (lychee).
- `packs/rust`: nexo's 10 rust steps, 19 quality rows and 3 tool pins. A runner test parses
  nexo's files and compares them step by step and row by row with rust+core. The only
  extra rust+core steps are `generated-drift` and `links-online`. The core rows say
  `harness` where nexo said `xtask`, and "nested AGENTS.md" where nexo said "crate AGENTS.md".
- `packs/python` (ruff, mypy, pytest JUnit, pip-audit), `packs/typescript` (prettier, eslint,
  tsc, vitest JUnit, npm audit) and `packs/go` (gofmt, go vet, gotestsum JUnit, golangci-lint,
  govulncheck). Each has QM rows, a test list, format and lint hooks, a standards supplement
  and a `.claude/rules` checklist.

S3, the commands and runner leftovers:

- `harness init`:
  - Copies `template/` byte for byte. Links are copied as links.
  - Installs `AGENTS.md` as `harness/templates/AGENTS.md.in`, so `sync --check` can work
    without the template source.
  - Picks the packs: the ones named with `--packs`, else the ones it detects.
  - Merges the packs, then writes `project.toml` by text edits that keep the template's
    comments.
  - Installs the pack files, standards and rules, and merges fragments.
  - Seeds gates.toml, quality.toml and tools.toml, then runs sync.
  - Writes `harness/harness.lock`: the version, the packs, and each file's class, digest and
    source.
  - Finds the template through `--from`, then `HARNESS_TEMPLATE_DIR`, then the folder the
    runner was built from.
  - Follows R-9 for `core.hooksPath`.
- `harness sync [--check]` renders these files:
  - the managed block of AGENTS.md, and CLAUDE.md;
  - `.claude/settings.json` (permissions and hooks);
  - `.codex/config.toml`, `hooks.json` and `rules/project.rules`;
  - the git hooks, CODEOWNERS, and ci.yml and scheduled.yml.

  Content outside a managed block stays. `--check` lists the drift and exits 1. The core
  step `generated-drift` (QM-96.generated) runs the same compare.
- Policy:
  - `runner/src/policy*` compiles `harness/policy.toml` into Claude permission rules, Codex
    prefix rules and the hook rules.
  - The parity test has one matcher per agent format. It checks more than 60 examples per
    pack set; for packs `[]` and `["rust"]` it finds 0 failures and 3 documented gaps.
  - `harness hook policy` handles `PreToolUse` for Bash.
  - Both agents got, until ruling R-92, the format, lint, test-runs, pinned, doctor and policy hooks.
- `harness upgrade [--from <dir> | <dir>] [--check]`:
  - The D-3 plan: add, update, keep, skip-edited, skip-local, remove, leave-edited.
  - A `.harness-new` copy goes next to each edited file.
  - Migrations come from `migrations/<version>.toml`; the format is in
    `migrations/README.md`.
  - Afterwards it updates the lock and runs sync. `--check` exits 1 when an upgrade is due.
- `test-lists` (QM-40) compares the test names that each `[[test_list]]` command prints at
  the head with the names at the merge base. The merge-base side runs in a scratch worktree.
- Leftovers from `runner/NOTES.md`:
  - Hints name the `[project] runner` (default `harness`; nexo's round-trip file keeps
    `cargo xtask`).
  - The globs provider expands real globs.
  - The three broken doc links are fixed.
  - A step can take `dir`.
- New files: `VERSION` (0.1.0), `harness-template.toml` (the local and merged classes),
  `migrations/README.md`, `template/harness/allowlist.toml`, `packs/rust/files/architecture.toml`.

## Test results

- `cargo test --locked --offline` in `runner/`: 837 passed, 0 failed (the ignored tests are
  the existing long-running ones).
- An init test runs the R-9 person path: it checks that `core.hooksPath` is `.githooks` in
  the repository config.
- Clippy: `cargo clippy --locked --offline --all-targets` is clean.
- `cargo fmt --check` passes, and `cargo doc --no-deps` gives no warnings.
- The upgrade test `v1_to_v2_updates_keeps_edits_and_removes_dropped_files` passes. It
  covers a rename migration, `update`, `skip-edited` with `.harness-new`, `add`, `remove` and
  `leave-edited`, and it checks that `--check` changes nothing. It also checks that a kept
  local edit is no drift once the template matches the lock: the plan is `keep`, so
  `--check` exits 0 and the edit stays.

Acceptance (a) is a python folder with no git, at
`/private/tmp/claude-501/s/949239402943/scratchpad/s3/a`:

- `harness init --yes` picked packs python and core, layout folder, vcs none, and installed
  95 files.
- `sync --check` was clean.
- `verify fast` gave: PASS agents-md, links, generated-drift, py-format, py-lint; SKIP commits
  ("no VCS"); FAIL py-types and py-test. Both failures say "could not start", because mypy
  and pytest are not installed and the network is off.
- No row was UNKNOWN.

Acceptance (b) is a rust+typescript monorepo with git, at
`/private/tmp/claude-501/s/949239402943/scratchpad/s3/b`:

- `git init`, then `harness init --yes` picked packs rust, typescript and core. It made the
  unit `web` (apps/web), layout monorepo, and installed 125 files.
- It printed the hooksPath command, as an agent run should.
- `sync --check` was clean.
- Right after `git init` and `harness init`, `verify fast` printed no rows. It stopped
  because the default branch `main` was the current branch and there was no `origin/HEAD`.
  Then the pinned-tool check stopped it: `cargo-nextest` 0.9.152 was missing under
  `.harness/tools`.
- The rows below came only after I committed on `main`, switched to a work branch and set
  `HARNESS_ALLOW_UNPINNED_TOOLS=1`. `tools install` needs the network, which is off here.
- `verify fast` gave PASS for agents-md, links, generated-drift, fmt, clippy, test, doctest,
  unsafe-scope, fails-first and ts-types-web.
- It gave FAIL for ts-format-web, ts-lint-web and ts-test-web: prettier, eslint and vitest
  are not installed.
- It gave FAIL for commits. That is a true finding: a test commit of mine used `docs` for a
  change to `crates/demo/src/lib.rs`.
- No row was UNKNOWN.
- The first runs found defects, now fixed:
  - The AGENTS.md marker sat above the title.
  - `allowlist.toml` and `architecture.toml` were missing.
  - The Cargo.toml merge skipped `resolver = "3"` for an existing `[workspace]`.
- Two problems were in my demo input, not in the harness:
  - The demo crate did not inherit `edition` and `license`, so cargo warned that
    `workspace.package` was unused.
  - `doctest` was UNKNOWN until the crate had a doc example. That is HAR-09 working, not a
    missing parser.
- `upgrade --check` right after init said "up to date" in both projects.

## Deviations from the brief

- Leftover 7 is partly done. The printed output names the project's runner, but the step
  record (`gate.json`) still says `cargo xtask` in its lines.
- The upgrade source is a folder only: `--from <dir>` or a bare `<dir>`. A git ref is not
  supported yet.
- The python and go fast-tier budgets went down to 180 s each. Their first sums were
  300 s and 300 s, so a go+python monorepo could not fit the 480 s fast tier. rust (390 s)
  plus python or go still does not fit, and `init` then fails with the deadline error. Such
  a project lowers the budgets by hand. **Proposed**.
- `--yes` skips the question that `init` asks a person at a terminal. Agent runs never ask.
- The packs reuse QM-01, QM-05, QM-38, QM-40 and QM-64; no pack row needed a new ID. One
  new row: QM-96.generated, listed as **Proposed** in quality-measures.md section 1.6, with
  the pack uses of QM-05 (type errors), QM-40 (`test-lists`) and QM-82 (`links-online`).
- `generated-drift` is skipped when the project has no `harness/policy.toml`. Every harness
  check runs on every verify, and the no-VCS fixture tests had none.

## Decisions taken (all **Proposed**)

1. Sync owns all of `.claude/settings.json` `permissions` and the harness hook groups. A
   person's own rules go in `settings.local.json`.
2. The policy hook fails open on a broken policy file: one stderr line, then allow. The
   permission and prefix rules still apply.
3. Codex runs the test-runs hook on every Bash call, since it has no `PostToolUse` matcher
   per command.
4. A per-unit step gets the ID suffix `-<unit>`, `dir = "<unit path>"`, and `when_changed`
   under the unit folder.
5. Owner classes:
   - template: byte-identical; upgrade replaces it while it is unedited.
   - pack: as template.
   - generated: written by sync.
   - merged: add-only line or table merge.
   - local: never overwritten.

   The seed files are local. When the packs change them, upgrade writes a `.harness-new`
   copy.
6. On init, a template file that already exists and differs stays as it is, and the
   template copy is written as `<path>.harness-new` (R-10). A local file the project already
   has is kept.
7. The rust pack seeds `harness/architecture.toml`, and the template seeds
   `harness/allowlist.toml`. Upgrade treats `architecture.toml` as a pack file and
   `allowlist.toml` as local.
8. Only rust tools are pinned; the runner has no install kind for npm, pip or go tools. The
   other packs install their tools with `ci.setup` lines. Locally, a tool that is not
   installed gives a FAIL row with "could not start" and a hint.
9. A file the user deleted after init comes back as `add` on upgrade.
10. A file edited locally while the template still matches the lock is `keep`, not
    `skip-edited`. So `upgrade --check` stays green after an edit, such as filling in
    `harness/architecture.toml`, and a `.harness-new` copy is written only when the
    template changed.

## Rebase onto S5 and S6 (all **Proposed**)

The branch was rebased onto main's S5/S6 work. The merge choices:

1. Units: a `[[unit]] path` is a folder, a file glob (any glob with `**`, one package named
   after the row, main's `Unit::owns`), or a folder glob (`*` or `?` but no `**`, one package
   per matched folder, named after the folder). `changed_packages` maps changed files to the
   expanded packages; a shared build input marks every package; a row name in
   `harness_packages` stands for all of its packages. Two packages with one name are a config
   error (the branch had dropped the second one silently). `[` is a literal character, as in
   `walk::glob_matches`. The module doc of `runner/src/verify/packages.rs` holds the model.
2. `project.toml`: the union of both sides' keys.
3. Policy: a `[[path_rule]]` takes `layout` and `enforced_by`. A layout-scoped rule is never
   compiled into Claude permissions or Codex rules; a `{repo}` glob needs
   `layout = "multi-repo"` and `enforced_by = "hook:policy"`, so no literal `{repo}` rule can
   be emitted. While the policy has such a hooked rule, sync adds a
   `PreToolUse` policy hook for `Edit|Write|MultiEdit|NotebookEdit` (Codex:
   `^(apply_patch|Edit|Write)$`), and `harness hook policy` calls
   `workspace::edit_decision`, the logic of `harness workspace check-edit`, directly.
4. The `generated-drift` skip without `harness/policy.toml` moved into the policy commit so
   that S5's monorepo test passes at every commit.
5. `harness init --layout multi-repo` writes `harness/workspace.toml` (one `[[repo]]` per
   folder with `.git`, `harness/` or a pack-detected file), gives the root only `core` and no
   units, and leaves each repo to its own `harness init`. Before this, init wrote no
   workspace file, so workspace verify had nothing to read.
6. The edit hook is registered from the policy file alone, not from the folders around the
   project, so a repo's generated settings are the same inside a workspace and in a lone
   clone (no `generated-drift` in its CI). Outside a workspace the hook passes every edit.
7. `upgrade` applies a unit's packs at the unit's folder: a file glob at its folder part, a
   folder glob once per matched folder, so a per-unit step never gets a glob as its `dir`.

## Open questions for the owner

1. Upgrade from a git ref: should the runner clone or fetch it into a scratch folder?
2. Should the pin schema of `tools.toml` cover npm, pip and go tools?
3. The fix hint "install the step's tool with harness tools install" is wrong for unpinned
   tools.
4. A new project's first `verify fast` stops before any row: on the default branch with no
   `origin/HEAD`, and again on a pinned tool that is not installed. Should `init` say so, or
   should `verify` run on a first commit?
5. vitest flags (`--reporter=junit`, `vitest list`), the golangci-lint v2 text format and
   the mypy line format are taken from the tools' docs. None ran here, because the tools are
   missing.
6. The `when_changed` of the rust `diff-coverage` step keeps nexo's `xtask/src/**` glob, so
   that the step stays equal to nexo's. A template project has no `xtask/` folder.
7. Should `init` refuse a pack combination over the 480 s fast budget, as it does now, or
   scale the budgets down?
8. Take `init` into a project whose `AGENTS.md` has no managed markers. Sync puts the
   managed block first, so the file then starts with the marker, and `agents-md` fails on
   line 1. That needs a hand edit or a sync rule.
