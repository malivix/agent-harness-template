# Language packs

Status: **Proposed** schema, version 1
Owner: agent
Date: 2026-12-23

A pack adds the checks, files and tool settings of one language or topic. [pack.rs](../runner/src/pack.rs) reads its manifest, `packs/<name>/pack.toml`, and refuses an unknown key. R numbers are [rulings](rulings.md).

## Which packs apply

| Pack | Applies |
| --- | --- |
| `core` | Always. |
| `rust`, `python`, `typescript`, `go` | When a file in `detect` exists at the root or in a folder one or two levels down. |
| `standards`, `docs` | Only by name: the standards except `agent-conduct.md` (R-342), and the scaffolding for project documents (R-343). |

- `harness init --packs a,b` replaces detection. A named pack without a match applies at the root.
- A match below the root becomes a `[[unit]]` in `harness/project.toml`. The outermost folder wins, but Go takes every module.
- Detection skips hidden folders, `vendor`, `third_party`, `target`, `node_modules` and `__pycache__`.
- Two packs with the same step ID in one tier must define the same step.
- `init` warns when the `timeout_s` values of the fast tier add up to more than its [deadline](guide/ci-tools.md) (default 480 s).

## Add a pack later

1. Run `harness upgrade --from ~/src/agent-harness-template --packs python`.
2. Check the name and folder of each new unit, and merge each `.harness-new` file.
3. Run `harness tools install`, then `harness verify`.

A result `error[code]` names code that no gating program step checks.

## Write `pack.toml`

```toml
version = 1

[pack]
name = "python"                    # equals the folder name
version = "0.4.0"
description = "One sentence."
detect = ["pyproject.toml"]        # marks the folder of a unit
per_unit = true

[project]                          # added to harness/project.toml
code_globs = ["src/**"]

[test_list]                        # the group `name` is the test name
argv = ["pytest", "--collect-only", "-q"]
pattern = '^(?P<name>\S+::\S+)$'

[files]                            # pack path = install path
"files/ruff.toml" = "ruff.toml"

[merge]                            # fragment = project file
"files/.gitignore.fragment" = ".gitignore"

[[gates.fast]]                     # in harness/gates.toml
id = "py-test"
program = "pytest"
args = ["-v", "--junitxml", "{junit}"]
parser = "junit"
measure = "QM-38"
timeout_s = 75

[[quality]]                        # in harness/quality.toml
qm = "QM-38"
step = "py-test"
tier = "fast"
mode = "gate"
stage = "gate"
threshold = "0"
direction = "down"
tool = "pytest"

[[tools]]                          # in harness/tools.toml
name = "ruff"
version = "0.17.6"
source = "https://github.com/astral-sh/ruff"
install = "pypi"
```

| Key | Meaning | Default |
| --- | --- | --- |
| `version` | Schema version, `1` | required |
| `[pack] name`, `version`, `description` | Identity | required |
| `[pack] detect` | Files that mark the pack | `[]` |
| `[pack] per_unit` | `true`: one setup per unit. `false`: one setup at the root covers all units | `false` |
| `[pack] build_inputs` | Added to `[scope] build_inputs`, under the unit folder | `[]` |
| `[pack] new_only` | Install paths to leave out where a `detect` file existed before `init` | `[]` |
| `[project] code_globs`, `path_extensions` | Added to `[commits] code_globs` (under the unit folder) and `[docs] path_extensions`. The extensions also decide whether a unit is new. | `[]` |
| `[project] doctor_probes`, `ci_components`, `ci_setup` | Added to `[doctor] probes`, `[ci] rust_components` and `[ci] setup` | `[]` |
| `[test_list] argv`, `pattern` | One `[[test_list]]` row per unit, for `test-lists` | none; `pattern` is optional |
| `[files]` | Pack path = install path, or `{ to, when_dir }` to install only when that folder exists | empty |
| `[merge]` | Fragment = project file. Adds missing tables and keys (`.toml`) or missing lines | empty |
| `[standards] dir` | Installs under `docs/standards/<pack>/` (R-2) | none |
| `[rules] dir` | Installs under `.claude/rules/` | none |
| `[hooks]` | Retired and ignored (R-93) | none |
| `[[gates.fast]]`, `[[gates.full]]`, `[[gates.scheduled]]` | A step, plus `note` (a comment above it) and `requires = "test_list"` (kept only with a test list) | empty |
| `[[quality]]` | `qm`, `step`, `tier`, `mode` (`gate`, `report`), `stage` (`gate`, `report`, `baseline`, `ratchet`, `planned`), `threshold`, `direction` (`up`, `down`), `tool` | all required |
| `[[tools]]` | See [tools](#pin-a-tool) | empty |

Give each step a quality row (HAR-10): QM-01 for format, QM-05 for lint and type errors (types are **Proposed**), QM-38 for failed tests, QM-40 for test integrity or QM-64 for advisories.

### Step keys that packs need

The other step keys are in [harness.md section 5](../packs/standards/docs/harness.md#5-harnessgatestoml).

| Key | Meaning |
| --- | --- |
| `measure` | The QM ID of the findings. Required for a generic parser, and only for it. |
| `report` | The file that `junit` (required without `{junit}`) or `sarif` reads |
| `pattern` | The regex of `lines` (required), `exit-code` or `test-output`, with the group `msg` and optionally `path` and `line` |
| `dir` | The folder the program runs in, relative to the root |
| `uses` | [When the step applies](#when-a-step-applies-uses). Default: always |

For a test step, choose an output that names each test when it starts, such as `pytest -v`. After a time limit there is no report, and only this text says which test never ended. `verify` reads the text of `cargo test`, `cargo nextest`, pytest, `unittest`, `go test` and vitest without a `pattern`.

### Placeholders

| Placeholder | Where | Value |
| --- | --- | --- |
| `{{unit}}` | Steps, quality rows, `ci_setup` | The unit folder. At the root, `{{unit}}/` is empty. |
| `{{unit_name}}` | The same | The unit name, or the project name at the root |
| `{{crate_dir}}` | `when_changed` | `[harness] crate_dir` (R-18) |
| `{{<table>.<key>}}` | Files under `files/` | That value of `harness/project.toml` |

### When a step applies: `uses`

One entry that holds is enough. Without one, the check does not run, or gives no result when an entry held at the merge base (R-242).

| Entry | Holds when |
| --- | --- |
| `eslint.config.*` | The step's folder has such a file. |
| `package.json#scripts.lint` | That JSON or TOML file sets the key. An empty list, or a script that does nothing (`true`, `exit 0`, `echo ...`, `... \|\| true`), does not count. |
| `package.json#scripts.*=prettier` | A key there holds that text. |
| `!<entry>` | Another step covers the match, so this row is left out. |
| `new`, `!new` | In a pack only: the unit had no code in this language at installation. |

### Units outside the root

- The step ID and its quality rows get the suffix `-<unit name>`. A program runs in `dir = "<unit path>"`.
- `when_changed` gets the unit path as a prefix. The default is `<unit path>/**`; `[]` removes the filter.
- The steps of a Rust unit cover its whole Cargo workspace.
- List a file that several units read in `[scope] build_inputs`, so that a change selects all units.

### Steps that overlap

`parallel = true` on a program step says that it writes nothing that another step reads. It then runs beside the marked steps next to it, at most four at once. Leave it out for a build whose output others read, for a script that can do anything, and for a tool that refuses a second copy of itself. Built-in checks take no such key.

### What an upgrade does

[Design D-3](design.md#d-3-upgrades-use-a-lock-file-not-copier) has the actions. `[merge]` targets get what they lack.

Gates, quality rows and tools are local: new defaults arrive as `.harness-new`. A path in `local` of `harness-template.toml` also stays the project's own.

## Pin a tool

| Key of `[[tools]]` | Meaning | Default |
| --- | --- | --- |
| `name` | Program name: `a-z`, `0-9`, `-`, `_` | required |
| `version` | Exact `major.minor.patch` | required |
| `source` | Repository or project URL | required |
| `install` | `cargo`, `binary`, `npm`, `pypi` or `go`. A `url` means `binary`. | `cargo` |
| `package` | Package for `npm`, `pypi` and `go` | `name` |
| `url`, `sha256` | HTTPS address and hash; required for `binary` | none |
| `ci_only` | Only CI needs it, so `doctor` accepts its absence. Its step needs `defer_to_ci = true`. | `false` |
| `version_args` | Arguments that print the version | `["--version"]` |

| `install` | Runs | Checks |
| --- | --- | --- |
| `cargo` | `cargo install --locked --version` | crates.io repository = `source` |
| `binary` | a download | `sha256` |
| `npm` | `npm install --save-exact --ignore-scripts` | npm registry repository = `source` |
| `pypi` | `uv tool install`, else `pipx install` | a PyPI project URL = `source` |
| `go` | `go install <package>@v<version>` | the Go checksum database |

### Tool selection

| Command | Installs |
| --- | --- |
| `harness tools install` | All pins |
| `harness tools install --skip-scheduled` | All but the pins that only scheduled steps name |
| `harness tools install --tier fast` (or `full`, `scheduled`) | The pins of that tier, and pins that no step names |

- The installer cannot see which tools a script calls. Set `tool` on its step, or install all pins.
- A step with `tool` runs the pinned copy. `HARNESS_ALLOW_UNPINNED_TOOLS=1` uses `PATH` in a local run, and the row says `UNPINNED`.
- A step without `tool` runs the project's own copy: pytest and mypy from `.venv` or `venv`; Prettier, ESLint, tsc, svelte-check and Vitest from `node_modules`. Git must not track that folder. Else it runs the pinned copy, then `PATH`.
- Tools install in `.harness/tools/` of the main checkout, and linked worktrees use them. A branch with other pins needs a separate clone (R-113).

## Set a program value for CI

```toml
ci_env = { CARGO_INCREMENTAL = "0" }
env_passthrough = ["TEST_SERVICE_URL"]
```

- `ci_env` applies after `env`, only with `verify --ci` (R-238).
- `env_passthrough` gives one step a variable of the parent, such as a test service address; `[repo] env_passthrough` gives it to every step. A value in `env` wins, and an absent variable stays absent.
- Use exact names, without `GH_TOKEN` or two names that differ only by case. A value cannot contain `{`.
- Keep secrets out of both ([T-01](../THREATS.md#t-01)).

## Parse test output

`parser = "test-output"` reads the counts of Node.js, Vitest, Jest and Mocha.

- A failed command, or a failure in the summary, fails.
- Success with zero tests gives no result. Without a known count, the exit code decides and a note says so.

### Isolate JUnit reports

Use `parser = "junit"`, omit `report` and pass `{junit}` as its own argument: `"--junitxml", "{junit}"` for pytest, `"--junitfile", "{junit}"` for gotestsum. Each run then has its own `.junit-<step>/report.xml`, and a missing report never passes.
The shipped `py-test` and `go-test` use a fixed path, where a retry can read an old report (OQ-010).

### Isolate nextest reports

Add `"--tool-config-file", "{nextest-junit}"` before any `--`, with the parser `test` or `test-all`.

- Pass one `--profile NAME`. Omit `measure` and `report`.
- Keep the JUnit path of that profile at `junit.xml`, and leave `store.dir` unset.
- The runner reads only `.junit-<step>/<profile>/junit.xml`. A missing report after a successful exit gives no result.

## Check Svelte components

- TypeScript runs `tsc --noEmit`, and a project with references runs `tsc --build`.
- A unit whose own `package.json` declares `svelte-check` also gets the step `ts-svelte`. A checker at the workspace root needs its own step.
- Keep both tools. Each finds errors that the other misses.
- Install the dependencies and generate imported types before verification.
- For a JavaScript unit, replace `tsconfig.json` in the step's arguments with `jsconfig.json`.

## Check Go tests for data races

**Proposed (R-273).** `go-race` runs in the full tier for every configured module. It needs a [supported system](https://go.dev/doc/articles/race_detector#Requirements), a C compiler and `go env CGO_ENABLED` = `1`.

1. Compare `git ls-files -- go.mod '*/go.mod'` with the `go-race` steps. Add modules deeper than two levels as units.
2. Run `harness verify go-race`, or `harness verify go-race-api` for the unit `api`.
3. On a failure, look for `WARNING: DATA RACE` in the step log.
