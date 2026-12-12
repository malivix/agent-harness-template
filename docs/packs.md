# Language packs

Status: **Proposed** schema, version 1.

A pack adds the checks, files and tool settings for a language (design D-5).
Each pack has a manifest at `packs/<name>/pack.toml`.
The [reader](../runner/src/pack.rs) loads the manifest. The [merge code](../runner/src/pack/merge.rs) combines the selected packs.
The runner supports Rust, Python, TypeScript and Go. Every installation includes the core pack.

## Where a pack applies

1. If a detection file exists at the root, the pack applies there.
2. Otherwise, a pack with `per_unit = true` checks folders one or two levels below the root.
   Each match becomes a unit in `harness/project.toml`.
   The search skips hidden folders, `target`, `node_modules`, `.venv` and `__pycache__`.
3. For Rust, a root Cargo workspace covers its members.
   Without a root `Cargo.toml`, each outermost folder with a manifest becomes a unit.
   Its steps cover that workspace. These units omit the report-only `test-integrity` check.
4. To select packs directly, use `harness init --packs a,b`. A named pack without a match applies at the root.

The runner merges root packs first, then unit packs, then core.
If two packs define the same step ID in one tier, their definitions must agree.
The fast tier has a 480 s deadline. Installation warns if the sum of step limits exceeds that time.
Check the steps that the runner selects for a change. Only the owner can change a time limit.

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
| `{{unit}}` | steps, quality rows, `ci_setup` | the unit folder. At the root, `{{unit}}/` is empty |
| `{{unit_name}}` | the same | the unit name, or the project name at the root |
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

Without a `tool` field, the runner looks for pytest and mypy in `.venv` or `venv`.
It looks for Prettier, ESLint, tsc and Vitest in `node_modules`.
The search starts in the step folder and stops at the project root.
Git must not track the tool folder. Otherwise the runner uses a pinned copy or a program on `PATH`.

A step with a `tool` field requires the pinned copy.
A local override with `HARNESS_ALLOW_UNPINNED_TOOLS=1` uses the copy on `PATH`.
The row shows `UNPINNED`. Programs of a language toolchain (`go`, `gofmt`, `npm`) are not pinned here. The project pins the toolchain.

A step that runs a test command whose runner the pack does not know uses `parser =
"test-output"`: `exit-code` that also reads the test count of `node --test`, vitest, jest and
mocha. A count of 0 is UNKNOWN. Output with no count it knows passes on the exit code alone, and
the run prints a note that says so.

`[gates.full]` and `[gates.scheduled]` take steps as `[gates.fast]` does. Every step needs at
least one quality row (HAR-10). A generic parser step needs `measure`.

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
| `[files]`, standards, rules | pack | Replace unchanged files. Supply a `.harness-new` copy for a local edit. |
| `[merge]` targets | merged | missing lines or tables added |
| `gates.toml`, `quality.toml`, `tools.toml` | local (seeded) | Keep local files. Write changes to a `.harness-new` copy. |

## Pack quality IDs

The packs reuse the generic measure IDs: QM-01 format, QM-05 lint and type errors, QM-38 failed
tests, QM-40 test integrity, QM-64 advisories. No pack row needed a new ID. The type-check use
of QM-05 is **Proposed** in [quality-measures.md section 1.6](../template/docs/standards/quality-measures.md#16-proposed-row-changes).
