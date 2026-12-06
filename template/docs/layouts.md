# Layouts

Status: **Proposed**
Owner: agent
Date: 2026-12-05

How the harness reads a project that is not one plain git repo: a monorepo with units, or a workspace root that holds several repos. The setting is `[workspace] layout` in `harness/project.toml` (design D-4). The folder layout (`vcs = "none"`) is described in the runbooks.

## Which rule wins

When two sources disagree, the higher one wins. This order is the [source order](standards/README.md#source-order) with one step added (**Proposed**): owner decisions that were recorded.

1. The owner, in the current task.
2. Decisions the owner gave and that were recorded (rulings, the owner queue's Done table).
3. Accepted ADRs (`docs/decisions/`).
4. Standards (`docs/standards/`).
5. Plans (`docs/plans/`).
6. Research notes (`docs/research/`).

Inside a workspace, a repo's own copy of a file wins over the root's copy (see below). A repo never weakens a root rule by leaving it out: a missing file falls back to the root.

## Monorepo

```toml
[workspace]
layout = "monorepo"

[[unit]]
name = "web"
path = "apps/web/**"   # a folder, a file glob (with **), or a folder glob (services/*)
packs = ["node"]

[[unit]]
name = "api"
path = "services/api"

[scope]
build_inputs = ["package.json"]   # a change here marks every unit
```

- A unit `path` takes one of three forms. A folder (`services/api`) is one unit that owns the files below it. A file glob, any glob with `**` (`apps/web/**`, `libs/*/src/**`), is one unit that owns the files it matches; `{path}` renders its folder part. A folder glob, with `*` or `?` but no `**` (`services/*`), is one unit per folder it matches, named after that folder, that owns the files below it. `[` is a literal character. Two units with one name are a config error.
- A changed file maps to every unit that owns it.
- A change to a `build_inputs` file marks every unit. A change to a `harness_inputs` file marks the units in `harness_packages`.
- A program step with `scope = "changed-units"` and `{packages}` in its `args` runs once per changed unit. Its row is `<step>@<unit>`, so a failure names its unit. `{packages}` renders the one unit through `[repo] package_arg`. The quality rows of `<step>` judge every `<step>@<unit>` row.
- A rust root with units keeps cargo crates as its packages: `harness init` writes `[repo] packages = "cargo"`, so the rust steps run per changed crate (`clippy@<crate>`) and the units keep their own steps.
- Units are listed by name, so reports keep one order.
- Any other layout runs such a step once with every changed unit in `{packages}`.

## Multi-repo workspace

The root holds `harness/workspace.toml`. The root may have no git. `harness init --layout multi-repo` at the root writes it, with one `[[repo]]` per folder that has `.git`, a `harness/` folder or a file a pack detects; then run `harness init` inside each repo.

```toml
[[repo]]
path = "repo-a"            # relative to the root, no `..`
name = "repo-a"            # optional; defaults to the last path part

[[repo]]
path = "services/repo-b"
```

Each repo has its own `harness/project.toml`, `gates.toml` and `quality.toml`. A repo is a git repo when it has a `.git` entry; otherwise it is a no-VCS repo and uses snapshots.

### Inheritance

For each of these, a repo uses its own copy when it has one, else the root's:

| Item | Resolution order |
| --- | --- |
| `harness/policy.toml` | repo, then root |
| `docs/standards/` | repo, then root |
| `.agents/skills/` | repo, then root |
| `AGENTS.md` | repo, then root |

`harness workspace list` prints, for each repo, where each item comes from (`repo`, `root` or `none`). `harness sync` is meant to use the same order when it writes a repo's agent files (stage S4). `harness verify` reads only the repo's own `harness/` files, so a repo that inherits its policy has no `[core]` additions of its own. Gates and quality rows are never inherited: each repo states its own.

### Commands at the root

| Need | Command |
| --- | --- |
| Check every changed repo | `harness verify [fast\|full]` |
| Check one repo | `harness verify fast --repo <name>` |
| Check every repo, changed or not | `harness verify fast --all-repos` |
| Start a change in a repo | `harness workon <repo> <type>/<name> [--from <ref>]` |
| List or remove worktrees | `harness workon --list`, `harness workon --remove <repo> <branch>` |
| Ask whether a path may be edited | `harness workspace check-edit <path>` |
| Lease paths for this session | `harness lease take <paths...> [--ttl 2h]` |

`verify` at the root prints one section per repo checkout, headed `== repo <name> ==`, and a last line `workspace: PASS|FAIL; <n> of <m> repos ran; failed: ...`. A linked worktree with changes gets its own section, `<repo>@<branch>`, so a failure is attributed to the change that caused it. A git repo is changed when its branch is not at the base tip or its working tree has changes; a no-VCS repo is changed when its snapshot change set is not empty. `--ci` is refused at the root: CI runs inside each repo.

### Worktrees

**Proposed:** worktrees live at `<root>/.worktrees/<repo>/<branch-slug>`, so every session of the workspace finds them in one place. `harness workon` refuses a repo without git, because it has no worktrees.

The policy rule `multi-repo-outside-worktree` denies agent edits to a git repo's main checkout. The policy hook, which `harness sync` registers for edit tools while the policy has this rule, runs the logic of `harness workspace check-edit <path>`: exit 0 allows, exit 1 denies with the reason. Files of a no-VCS repo stay editable in place.

### Leases and `THEIRS`

Several sessions can share one workspace. A lease says "session S works on these paths until T"; it lives in `.harness/state/leases.jsonl` at the workspace root (or the main checkout), so every worktree sees it. The session ID is `HARNESS_SESSION`, else `CLAUDE_CODE_SESSION_ID`, else `CODEX_SESSION_ID`.

**Proposed:** a `FAIL` row whose every finding names a path that another live session leases becomes a `REPORT` row starting `THEIRS <session>: was FAIL: ...`. It is never green, it does not fail this session's run, and the verdict line counts it. A row with any finding on an unleased path, or with no finding path (an exit-code step), stays `FAIL`. A run with no session ID, and every `--ci` run, reads no leases.

Why: a session should not stop on a failure that another session is fixing, but it must not hide one either. Rows without paths stay `FAIL` because the runner cannot tell whose they are.
