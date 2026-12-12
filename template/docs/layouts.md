# Layouts

Status: **Proposed**
Owner: agent
Date: 2026-12-12

See `[workspace]` in `harness/project.toml` for the layout.
Use the [installation procedure](runbooks/install-harness.md) to select one.

| Layout | Where to run `harness verify fast` |
| --- | --- |
| `folder` | In the folder. Each tier uses its own last successful snapshot. |
| `repo` | In the Git worktree. |
| `monorepo` | In the worktree. Check the rows for the affected units. |
| `multi-repo` | At the workspace root. Check which repositories ran. |

## Which rule wins

Follow the [source order](standards/README.md#source-order).
The **Proposed** order below adds previous owner decisions at position 2.

1. Instructions from the owner for the current task.
2. Recorded owner decisions in rulings or the [Answered table](owner-queue.md#answered).
3. Accepted architecture decision records in `docs/decisions/`.
4. Standards in `docs/standards/`.
5. Plans in `docs/plans/`.
6. Research notes in `docs/research/`.

## Monorepo

Example sections of `harness/project.toml` follow.

```toml
[workspace]
layout = "monorepo"

[[unit]]
name = "web"
path = "apps/web/**"
packs = ["typescript"]

[[unit]]
name = "api"
path = "services/api"

[scope]
build_inputs = ["package.json"]
```

The `globs` package provider reads three path forms.

| Form | Example | Result |
| --- | --- | --- |
| Folder | `services/api` | One unit contains all files below the folder. |
| File pattern with `**` | `libs/*/src/**` | One unit contains all matches. The part before the first wildcard gives `{path}`. |
| Folder pattern with `*` or `?`, without `**` | `services/*` | Each matching folder gives one unit with that folder name. |

The runner treats `[` as a literal character. Unit names must be unique.
The report lists units in name order.

- A change selects every unit that contains the file.
- Outside all units, a change to a `build_inputs` file selects all units.
- Otherwise, a change outside all units that matches `harness_inputs` selects the units in `harness_packages`.

A program step with `scope = "changed-units"` and `{packages}` in `args` runs once per selected unit.
The runner expands `{packages}` with `package_arg` from `[repo]`.
The quality rows for `<step>` apply to each `<step>@<unit>` row.
In other layouts, the step runs once with all selected units.

For a Rust root with units, `init` sets `packages = "cargo"` in `[repo]`.
Rust steps run by crate. Other units keep their own steps.

## Multi-repo workspace

Run `harness init --layout multi-repo` at the root, with or without Git.
Check the entries in `harness/workspace.toml` with `harness workspace list`.

The runner checks immediate subfolders for Git, a harness or files that a language pack recognizes.
Each path must stay below the root. The last folder name gives the default repository name.

```toml
version = 1

[[repo]]
path = "repo-a"
name = "repo-a"

[[repo]]
path = "services/repo-b"
```

Run `harness init` in each repository without a harness.
Each repository needs its own project settings, gates and quality rows.
A folder without a `.git` entry uses snapshots. Use UTF-8 file names in this folder.
After the upgrade to snapshot version 3, each tier checks all current paths again.
Version 2 paths still select checks for removed files. A successful complete run saves the new snapshot.

### Inheritance

For each item below, `harness workspace list` first looks in the repository and then at the root.

- `harness/policy.toml`
- `docs/standards/`
- `.agents/skills/`
- `AGENTS.md`

The report shows `repo`, `root` or `none`.
Use the root guidance when the repository has no copy.
This lookup does not copy files. Inside a repository, `harness sync` reads the local policy.
The runner also reads gates and quality rows locally.

### Commands at the root

| Task | Command |
| --- | --- |
| Check changed repositories | `harness verify fast` or `harness verify full` |
| Check one repository and its worktrees | `harness verify fast --repo <name>` |
| Check all checkouts | `harness verify fast --all-repos` |
| Start a change | `harness workon <repo> <type>/<name> [--from <ref>]` |
| List worktrees | `harness workon --list` |
| Remove a worktree | `harness workon --remove <repo> <branch>` |
| Check an edit location | `harness workspace check-edit <path>` |
| Reserve paths for a session | `harness lease take <paths...> --ttl 2h` |

For each selected checkout, the report shows `== repo <name> ==`.
A changed worktree has the name `<repo>@<branch>`.
The last line starts with `workspace: PASS` or `workspace: FAIL`.
Check the run count and the list of failures. A pass with zero runs gives no test evidence.

A Git checkout with local edits counts as changed.
With a merge base, a commit that differs from the default branch tip also counts as a change.
For a folder without Git, the workspace and the child use the snapshot of the requested tier.
The first run of each tier after an upgrade from shared history sees all current files.
Only a successful complete run updates that tier. A failed run or a run with `--step` leaves its history unchanged.
Use `--ci` only inside a repository.

### Worktrees

Edit each Git repository in its worktree under `<root>/.worktrees/<repo>/<branch-slug>`.
For a folder without Git, edit in place. The runner refuses `workon` for that folder.

Use `harness workspace check-edit <path>` to check the location.
Exit 0 permits the location. Exit 1 identifies a main checkout and gives the worktree command.
The command reports a decision. It cannot prevent an edit.

### Leases and `THEIRS`

A lease records the paths of one session and its expiry time.
Worktrees share `.harness/state/leases.jsonl` at the workspace root or the main checkout.
The runner takes the first available session ID from `HARNESS_SESSION`, `CLAUDE_CODE_SESSION_ID` and `CODEX_SESSION_ID`.

**Proposed** handling of local failures

| Condition | Result |
| --- | --- |
| One other session has a live lease on every finding path. | The row becomes `REPORT` and starts with `THEIRS <session>`. |
| A finding has no path or no lease, or different sessions hold the paths. | The row stays `FAIL`. |
| The run has no session ID or uses `--ci`. | The runner ignores leases. |

A `THEIRS` row does not fail your run. The summary counts it separately.
Report the unresolved failure and continue independent work.
