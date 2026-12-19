# Layouts

Status: **Proposed**
Owner: agent
Date: 2026-12-13

See `[workspace]` in `harness/project.toml`. [Select a layout](runbooks/install-harness.md).

| Layout | Where to run `harness verify fast` |
| --- | --- |
| `folder` | In the folder. Each tier uses its own last successful snapshot. |
| `repo` | In the Git worktree. |
| `monorepo` | In the worktree. Check the rows for the affected units. |
| `multi-repo` | At the workspace root. Check which repositories ran. |

## Which rule wins

[Source order](standards/README.md#source-order) with **Proposed** item 2

1. Current owner instructions
2. Owner decisions in rulings or the [Answered table](owner-queue.md#answered)
3. Accepted architecture decision records in `docs/decisions/`
4. Standards in `docs/standards/`
5. Plans in `docs/plans/`
6. Research in `docs/research/`

## Monorepo

Example from `harness/project.toml`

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

The `globs` provider treats `[` literally. Use unique unit names. Reports sort by name.

| Path | Example | Coverage |
| --- | --- | --- |
| Folder | `services/api` | One unit for all files below it. |
| Pattern with `**` | `libs/*/src/**` | One unit for all matches. The prefix before the first wildcard gives `{path}`. |
| `*` or `?` without `**` | `services/*` | One unit per matching folder. Its name identifies the unit. |

Each changed file selects all units that contain it. Outside the units, a `build_inputs` match selects all units.
Otherwise, a `harness_inputs` match outside the units selects `harness_packages`.

With `scope = "changed-units"` and `{packages}` in `args`, a program runs once per selected unit.
One Cargo call per unit keeps the features of that unit. One call for all units can hide a missing feature.
Other layouts run it once for all selected units.
The runner expands `{packages}` with `[repo]` setting `package_arg`. Each `<step>@<unit>` uses the quality rows for `<step>`.
With `[repo] one_run_per_step = true`, the step runs once with every changed unit in `{packages}`, as in other layouts, so one cargo command builds the shared dependencies once (**Proposed**, R-332). The row is then `<step>`. One `timeout_s` then covers all units, and the setting applies to the `{packages}` steps of every pack.

For a Rust root with units, `init` sets `packages = "cargo"` in `[repo]`.
Rust steps run by crate. Other units keep their steps.

## Multi-repo workspace

1. Run `harness init --layout multi-repo` at the root. Git is optional.
2. Compare `harness workspace list` with `harness/workspace.toml`. Expect one entry per repository.
3. Run `harness init` in each repository without a harness. Confirm the layout in the installation report.

Discovery uses Git, a harness or recognized language files in immediate subfolders.
Paths must stay below the root. The last folder gives the default name.

```toml
version = 1

[[repo]]
path = "repo-a"
name = "repo-a"

[[repo]]
path = "services/repo-b"
```

### Inheritance

`harness workspace list` reports the first existing path in the repository (`repo`) or workspace (`root`).
`none` means neither has it. This applies to `harness/policy.toml`, `docs/standards/`, `.agents/skills/` and `AGENTS.md`.
An empty folder counts. The command copies nothing.

Use root guidance for absent instructions. Keep local standards and skills. Root guidance cannot repair local links.
Never use hard links for independent copies. An edit can change both.

Each repository needs local settings, gates and quality rows. `harness sync` reads local policy.
Run `harness check links` at the root and in each repository. Expect `harness: ok`.
Examine links outside `[docs] link_scope` separately. A pass cannot confirm independent copies.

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

Look for `== repo <name> ==` per checkout and `<repo>@<branch>` for changed worktrees.
Read the run count and failures after `workspace: PASS` or `workspace: FAIL`. Zero runs give no evidence.
Use `--ci` only inside a repository.

Git changes include local edits and, with a merge base, commits different from the default branch tip.
Without `.git`, use UTF-8 filenames. Workspace and child use the requested tier's snapshot.
After an upgrade from version 1 or 2 to 3, each tier examines all current paths.
Version 2 paths also select checks for removals. Only complete successful runs update that tier.
Failures and `--step` leave history unchanged.

### Worktrees

Edit Git files under `<root>/.worktrees/<repo>/<branch-slug>`.
Without Git, edit in place. The runner refuses `workon`.

`harness workspace check-edit <path>` reports permission (exit 0) or a main checkout and its worktree command (exit 1).
It cannot prevent edits.

### Leases and `THEIRS`

A lease records session paths and expiry in `.harness/state/leases.jsonl` at the workspace root or main checkout.
Worktrees share it. The first available ID wins in order of `HARNESS_SESSION`, `CLAUDE_CODE_SESSION_ID`, then `CODEX_SESSION_ID`.

**Proposed** handling of local failures

| Condition | Result |
| --- | --- |
| One other session has a live lease on every finding path. | The row becomes `REPORT` and starts with `THEIRS <session>`. |
| A finding has no path or no lease, or different sessions hold the paths. | The row stays `FAIL`. |
| The run has no session ID or uses `--ci`. | The runner ignores leases. |

A `THEIRS` row does not fail your run. The summary counts it separately.
Report the unresolved failure and continue independent work.
