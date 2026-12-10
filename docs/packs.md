# Language packs

A pack is the language half of the harness (design D-5). It lives in `packs/<name>/` beside a
`pack.toml`. `harness init` merges the chosen packs into the project's seed files and installs
the pack's files; `harness upgrade` keeps them current. The runner reads the manifest through
`runner/src/pack.rs` and merges it through `runner/src/pack/merge.rs`. Status: **Proposed**
schema, version 1.

The shipped packs: `core` (the language-neutral steps, always applied, last), `rust` (nexo's
setup, compared step by step with nexo by a runner test), `python`, `typescript` and `go`.

## Where a pack applies

- A pack applies at the root when one of its `detect` files is at the root.
- Else it applies to each folder one or two levels down that holds a
  `detect` file; each such folder becomes a `[[unit]]` of `harness/project.toml`. Hidden
  folders, `target`, `node_modules`, `.venv` and `__pycache__` are skipped.
- At the root, the rust pack (`per_unit = false`) covers every member of the root cargo
  workspace. With no `Cargo.toml` at the root, each outermost folder that has one is a unit: its
  steps run there on that whole workspace, and `test-integrity`, which reports only, is left out.
- `harness init --packs a,b` names the packs. A named pack that nothing detects applies at the
  root.

Merge order: the root packs, then the unit packs, then `core`. Two packs that define one step
ID in one tier must define the same step; a difference is a config error. The fast tier's
`timeout_s` values must sum to at most 480 s, so not every pack combination fits; such a
project lowers one pack's budgets by hand in `harness/gates.toml`.

## Add a pack later

```bash
harness upgrade --from ~/src/agent-harness-template --packs python
```

This adds the pack to `harness/project.toml` where `init` would put it, and its steps, quality
rows and tool pins to the seed files; what is there stays as it is. A pack that a person adds
to `packs` in `harness/project.toml` is added by the next `harness upgrade`. Until a project
that holds code has a step that checks it, `harness verify` prints an UNKNOWN row `code`, which
fails the run and names this command. A project with no code gets no such row.

## Code that was there before the harness

A pack's strict defaults are for new code. Where its `detect` file was there before `init`, or
the pack comes later, the project's own commands and settings lead:

- `[pack] new_only` files are not installed. `init` names them.
- A step with a `uses` entry `"new"` waits until the project uses its tool.

## Placeholders

| Placeholder | Where | Value |
| --- | --- | --- |
| `{{unit}}` | steps, quality rows, `ci_setup` | the unit folder; `{{unit}}/` is empty at the root |
| `{{unit_name}}` | the same | the unit name; the project name at the root |
| `{{<table>.<key>}}` | files under `files/` | the string, number or bool at that key of `harness/project.toml` |

## `pack.toml`

```toml
version = 1                      # manifest version

[pack]
name = "python"                  # equals the folder name
version = "0.1.0"
description = "One sentence."
detect = ["pyproject.toml"]      # files that mark the pack
per_unit = true                  # see "Where a pack applies"
# new_only = ["ruff.toml"]        # install paths left out where the project had code before init
build_inputs = ["pyproject.toml"]  # added to [scope] build_inputs, under the unit folder

[project]                        # keys merged into harness/project.toml
code_globs = ["src/**"]          # [commits] code_globs, under the unit folder
path_extensions = [".py"]        # [docs] path_extensions
doctor_probes = [["python3", "--version"]]   # [doctor] probes
ci_components = []               # [ci] rust_components (rust pack)
ci_setup = ["pip install ruff"]  # [ci] setup: CI lines before `harness tools install`

[test_list]                      # becomes a [[test_list]] row per unit (the `test-lists` step)
argv = ["pytest", "--collect-only", "-q"]
pattern = '^(?P<name>\S+::\S+)$' # optional; the group `name` is the test name

[files]                          # pack path = install path
"files/ruff.toml" = "ruff.toml"
"AGENTS.md" = { to = "crates/AGENTS.md", when_dir = "crates" }   # only when the folder exists

[merge]                          # fragment = project file; add-only merge
"files/.gitignore.fragment" = ".gitignore"      # missing lines
"files/Cargo.toml.fragment" = "Cargo.toml"      # missing tables and keys (a .toml target)

[standards]                      # installs under docs/standards/<pack>/ (ruling R-2)
dir = "standards"

[rules]                          # installs under .claude/rules/
dir = "rules"

[[gates.fast]]                   # the harness/gates.toml step schema, plus `note` and `requires`
id = "py-test"
program = "pytest"
args = ["-q", "--junitxml=.harness/out/pytest.xml"]
parser = "junit"
report = "{{unit}}/.harness/out/pytest.xml"
measure = "QM-38"
timeout_s = 75
# uses = ["pytest.ini", "pyproject.toml#tool.pytest", "new"]   # see "Steps a project may not use"
note = "Written as a comment above the step."
# requires = "test_list"         # kept only when some unit has a [[test_list]]

[[quality]]                      # the harness/quality.toml row schema
qm = "QM-38"
step = "py-test"
tier = "fast"
mode = "gate"
stage = "gate"
threshold = "0"
direction = "down"
tool = "pytest"

[[tools]]                        # the harness/tools.toml schema, with the key as `name`
name = "cargo-nextest"
version = "0.9.152"
source = "https://github.com/nextest-rs/nextest"

[[tools]]                        # ruling R-15: an install kind for npm, PyPI and Go tools
name = "tsc"                     # the program name; .harness/tools/bin/<name> runs it
version = "7.0.2"
source = "https://github.com/microsoft/TypeScript"
install = "npm"                  # cargo (default) | binary (needs url, sha256) | npm | pypi | go
package = "typescript"           # npm, pypi, go: the package, default the name
```

`harness tools install` installs each row under `.harness/tools/` of the main checkout:

| `install` | How | Source check |
| --- | --- | --- |
| `cargo` (default) | `cargo install --locked --version` | crates.io `repository` equals `source` |
| `binary` | download `url`, check `sha256` | the hash |
| `npm` | `npm install --save-exact --ignore-scripts` into `.harness/tools/npm/<name>`, linked into `bin/` | npm registry `repository` equals `source` |
| `pypi` | `uv tool install`, else `pipx install`, with the program linked into `bin/` | a PyPI project URL equals `source` |
| `go` | `go install <package>@v<version>` with `GOBIN` at `bin/` | the Go checksum database |

A step with no `tool` runs the project's own copy of pytest and mypy (from `.venv` or `venv`) and
of prettier, eslint, tsc and vitest (from `node_modules`), installed in the step's folder or a
parent up to the root; git must not track that folder. Any other program, or one the project has
not installed, is the pinned copy, then the one on `PATH`. A step that names `tool` runs only with the pinned copy installed; `HARNESS_ALLOW_UNPINNED_TOOLS=1`
lets a local run use the copy on the `PATH` and marks its row `UNPINNED`. Programs of a
language toolchain (`go`, `gofmt`, `npm`) are not pinned here; the project pins the toolchain.

A step that runs a test command whose runner the pack does not know uses `parser =
"test-output"`: `exit-code` that also reads the test count of `node --test`, vitest, jest and
mocha. A count of 0 is UNKNOWN. Output with no count it knows passes on the exit code alone, and
the run prints a note that says so.

`[gates.full]` and `[gates.scheduled]` take steps as `[gates.fast]` does. Every step needs at
least one quality row (HAR-10); a generic parser step needs `measure`.

## Steps a project may not use

`uses` lists what the step needs; the step runs when one entry holds, and is a SKIP row with
the reason when none does.

A change cannot turn a step off this way. When an entry held at the merge base and none holds
now, the row is UNKNOWN, which fails the run, and names what is gone; a script that does
nothing (empty, `true`, `exit 0`, `echo ...`, `... || true`) does not hold. To replace a tool or
drop a check, change the step in `harness/gates.toml`, which the owner approves. With no merge
base the step is skipped.

| Entry | Holds when |
| --- | --- |
| `eslint.config.*` | the step's folder has a file of that name |
| `package.json#scripts.lint` | that JSON or TOML file sets the key, and not to an empty list |
| `package.json#scripts.*=prettier` | a key there holds that text (`*` as the last part is any key) |
| `!<entry>` | never runs the step: when `<entry>` holds, another step covers it, and there is no row |
| `new`, `!new` | in a pack only, settled at `init`: the unit had no code of the language |

## A step on a unit outside the root

The step ID gets the suffix `-<unit name>`, a program step gets `dir = "<unit path>"` (it runs
in that folder), and `when_changed` globs move under the folder (`<unit path>/**` when the step
had none). Its quality rows follow the new ID.

## Owner classes of what a pack installs

| What | Class | Upgrade |
| --- | --- | --- |
| `[files]`, standards, rules | pack | replaced while unedited; else a `.harness-new` copy |
| `[merge]` targets | merged | missing lines or tables added |
| `gates.toml`, `quality.toml`, `tools.toml` | local (seeded) | never overwritten; a changed merge is written as `.harness-new` |

## Pack quality IDs

The packs reuse the generic measure IDs: QM-01 format, QM-05 lint and type errors, QM-38 failed
tests, QM-40 test integrity, QM-64 advisories. No pack row needed a new ID. The type-check use
of QM-05 is **Proposed** in [quality-measures.md section 1.6](../template/docs/standards/quality-measures.md#16-proposed-row-changes).
