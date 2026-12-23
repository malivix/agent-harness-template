# Language packs

Status: **Proposed** schema, version 1.

A pack adds the checks, files and tool settings for a language (design D-5).
Each pack has a manifest at `packs/<name>/pack.toml`.
The [reader](../runner/src/pack.rs) loads the manifest. The [merge code](../runner/src/pack/merge.rs) combines the selected packs.
The runner supports Rust, Python, TypeScript and Go. Every installation includes the core pack.
The `standards` pack holds the rule files of `docs/standards/` other than `agent-conduct.md`. Nothing detects it: name it, as in `harness init --packs rust,standards`, because `--packs` replaces detection (R-342).
The `docs` pack holds the project documentation scaffolding at the paths the template used: `docs/` other than the owner queue and `agent-conduct.md`, and the root `ARCHITECTURE.md`, `SECURITY.md`, `THREATS.md` and `.worktreeinclude`. Name it the same way, as in `harness init --packs rust,docs`. A file at a path that `local` of `harness-template.toml` lists stays the project's own, as it was in the template (R-343).

## Where a pack applies

1. If a detection file exists at the root, the pack applies there.
2. The search also checks folders one or two levels below the root.
   The Go pack selects each matching folder, even below another Go module.
   Other packs select the outermost matches. Each selected folder becomes a unit in `harness/project.toml`.
   The search skips hidden folders, `vendor`, `third_party`, `target`, `node_modules`, `.venv` and `__pycache__`.
3. For Rust, a root Cargo workspace covers its members.
   Without a root `Cargo.toml`, each outermost folder with a manifest becomes a unit.
   Its steps cover that workspace. These units omit the report-only `test-integrity` check.
4. To select packs directly, use `harness init --packs a,b`. A named pack without a match applies at the root.

The runner merges root packs first, then unit packs, then core.
If two packs define the same step ID in one tier, their definitions must agree.
The [fast deadline](guide/ci-tools.md#set-the-fast-deadline) defaults to 480 seconds. Installation warns if the sum of step limits exceeds that time.
Check the steps that the runner selects for a change. Only the owner can change a time limit.

## Add a pack later

```bash
harness upgrade --from ~/src/agent-harness-template --packs python
```

The command adds the pack to `harness/project.toml` at the location that `init` selects.
It adds missing steps, quality rows and tool pins. It keeps existing entries.
You can also add a name to `packs` in the project file. The next upgrade installs that pack.

1. Check the names and folders of new units. A new unit keeps its folder name if that name is available.
2. Check any `.harness-new` files. An installed pack can change its defaults without a change to the template version.
3. Run `harness tools install`. Then run `harness verify fast`.

Look for an `UNKNOWN` row with the ID `code`.
This row identifies code without a configured program check and gives a possible correction.
A project with only documents needs no program check.

## Code that was there before the harness

For an existing project, the runner uses the project's own tool settings.

- The runner omits files that appear in `[pack] new_only`. The installation report identifies them.
- The entry `"new"` in `uses` applies only to a new unit with no code in that language.
- If the root uses the Rust pack and other units exist, Cargo supplies the package names.
  An explicit `[repo] packages` setting takes precedence.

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

### Tool selection

| Command | Selection |
| --- | --- |
| `harness tools install` | Install all pins. Use this command for a complete installation. |
| `harness tools install --skip-scheduled` | Omit pins that only scheduled steps name. Pull request jobs use this option by default. See [job setup](guide/ci-tools.md#select-setup-and-tools-by-job). |
| `harness tools install --tier fast` | Defer pins assigned to other tiers when the fast steps have no known use for them. You can also select `full` or `scheduled`. |

For `--tier`, the current checkout supplies the steps. The main checkout supplies the installer settings and installed programs.
Verification checks these programs against the versions in the current checkout's `harness/tools.toml`.
If the worktree requires a new tool or a different version, use a separate clone with those settings.
Install the tools in that clone and repeat the check. The original checkout keeps its tools.
The installer checks all steps in the selected tier, even if a file filter could skip one.
It keeps unassigned pins. It also checks program names, arguments, Cargo subcommands and the test inventory.
For test lists and common shells, it keeps all pins.
For `npm test` and `npm run`, it keeps the tools that pull request jobs install.
If a script needs a scheduled tool, declare it in the step's `tool` field.

For a custom script, set `tool` on each step that needs a pin.
If the script needs several pins, use the complete installation.
The installer cannot identify every program that a script calls.
The option changes only installation. Verification and version checks stay in effect.

Without a `tool` field, the runner looks for pytest and mypy in `.venv` or `venv`.
It looks for Prettier, ESLint, tsc, svelte-check and Vitest in `node_modules`.
The search starts in the step folder and stops at the project root.
Git must not track the tool folder. Otherwise the runner uses a pinned copy or a program on `PATH`.

A step with a `tool` field requires the pinned copy.
A local override with `HARNESS_ALLOW_UNPINNED_TOOLS=1` uses the copy on `PATH`.
The row shows `UNPINNED`. Programs of a language toolchain (`go`, `gofmt`, `npm`) are not pinned here. The project pins the toolchain.

Use `parser = "test-output"` for a test command that can run different test programs.
The parser reads counts from Node.js, Vitest, Jest and Mocha.

| Result | Report |
| --- | --- |
| The command fails. | The step fails. |
| A recognized summary includes a failed test, suite or file. | The step fails even if the command returns zero. Check the exit code of each program in a pipeline. |
| The command succeeds with a known count of zero tests. | The step reports `UNKNOWN`. |
| The command succeeds and the parser cannot identify a count. | The step uses the exit code. A note explains that the count is unknown. |

Use the same step format for `[[gates.fast]]`, `[[gates.full]]` and `[[gates.scheduled]]`.
Give each step at least one quality row (HAR-10). Set `measure` for a generic parser.

## Set a program value for CI

Update the runner before you add `ci_env`. An older runner rejects the field.
For a Cargo test on a fresh worker, add this line to the program step.

```toml
ci_env = { CARGO_INCREMENTAL = "0" }
```

With `verify --ci`, the runner applies `ci_env` after `env`. The runner keeps the same tool search order.
Without `--ci`, the program keeps its usual values, even if the shell sets `CI`.
Other steps keep their settings. Child processes can inherit the values.

Use [exact names](#pass-a-test-service-address-to-one-program). Omit `GH_TOKEN`.
Avoid names that differ only by case. Values cannot contain an opening brace or a null character.
Keep secrets out of both tables. Measure a [fresh build and a repeat](https://github.com/malivix/agent-harness-template/blob/719c3d4/docs/plans/active/production-readiness.md#can-a-fresh-worker-write-less-test-data).

## Pass a test service address to one program

Start the service on an isolated worker. Check that it answers.
Set a temporary, nonsecret address in the parent environment.
In `harness/gates.toml`, add this line to the program step that uses the service.

```toml
env_passthrough = ["TEST_SERVICE_URL"]
```

- Use exact names. Start with a letter or underscore. Use ASCII letters, digits and underscores.
- An absent variable stays absent. The program must check the address before it connects.
- Fixed step `env` values take precedence. Built-in checks do not accept this option.
- Project `[repo] env_passthrough` and built-in variables still apply to all programs.
  Remove any project rule that already shares this address, including prefix rules.
- The runner withholds the parent `GH_TOKEN` from program steps and test list commands.
  Built-in checks can inherit other variables. Programs can pass values to their children.
  Use public test data only. See [T-01](../THREATS.md#t-01).

Stop the service after the job. Discard the worker after cancellation.
A service in another job cannot supply a loopback address to this job.

## Check staged files

Use `harness verify fast --staged`. Git supplies the paths and the staged tree.
The pre-commit hook adds `--pre-commit`, so it runs only the in-process checks except `commits` and the steps with `pre_commit = true`.
A matching checkout can use ignored build folders. Other edits can trigger a private copy.
The copy has the staged files, history and access to pinned tools. It has no local build folders.
If a dependency is missing, repeat in a prepared checkout with matching files. Keep unrelated edits.
An index change during a gate can give `UNKNOWN`. Check the files and retry.
Use a clean committed run for delivery.

## Steps a project may not use

Use `uses` to specify when a step applies. One positive match is sufficient.
Without a match, the runner usually reports `SKIP` and gives the reason.

If the merge base had a match and the current branch has none, the runner reports `UNKNOWN`.
Before the first branch commit, a local run can compare with the [matching default tip](https://github.com/malivix/agent-harness-template/blob/719c3d4/docs/plans/active/production-readiness.md#can-the-first-change-remove-a-check-input).
This includes a root commit. See [staged checks](#check-staged-files) for partial edits.
The message identifies the missing input. The check rejects an empty script and common commands that do no work.
Examples include `true`, `exit 0`, `echo ...` and `... || true`.

To replace or remove a check, change the step in `harness/gates.toml`. A gate or threshold decision needs owner approval.
Without either reference, the runner cannot identify a deleted input from history.
It can still report a unit that has code and has lost its last configured program check.

| Entry | Holds when |
| --- | --- |
| `eslint.config.*` | the step's folder has a file of that name |
| `package.json#scripts.lint` | that JSON or TOML file sets the key, and not to an empty list |
| `package.json#scripts.*=prettier` | a key there holds that text (`*` as the last part is any key) |
| `!<entry>` | Another step covers a match. The runner omits this row. |
| `new`, `!new` | Used in a pack. At installation, `new` means the unit has no code in that language. |

## A step on a unit outside the root

The runner adds `-<unit name>` to the step ID and updates its quality rows.
A program runs in `dir = "<unit path>"`. The runner prefixes the `when_changed` patterns with that path.
If the pack omits `when_changed`, the runner uses `<unit path>/**`.
An explicit `when_changed = []` removes the path filter. Other conditions still apply.

If a shared file affects all units, include it in `[scope] build_inputs`.
For example, add `"shared/**"` to the list for a common library outside the unit folders.
A change there selects the programs in all unit folders. An edit within one unit still uses its path filters.
With `packages = "cargo"`, a listed file inside a unit selects all crates only if its `[[unit]]` entry contains a workspace member crate.
A glob entry such as `apps/*` always selects all crates.
If a crate outside the entry reads such a file, also list the file in `harness_inputs` and the crate in `harness_packages`.
The TypeScript compiler steps include `.mts`, `.cts` and JavaScript inputs for projects that use `checkJs`.

### Check Svelte components

The TypeScript pack uses a unit's own [svelte-check](https://github.com/sveltejs/language-tools/tree/master/packages/svelte-check) when its package declares that tool.
Install the locked dependencies first. Generate the types that the unit imports before verification.
For example, if the unit has an API generator, run its script after installation in CI and locally.
A test script that generates types can run too late.

| Unit | Type checks |
| --- | --- |
| Standard TypeScript | `tsc --noEmit` |
| Svelte with TypeScript | `tsc --noEmit` and `svelte-check --tsconfig ./tsconfig.json --output machine-verbose` |
| TypeScript references | `tsc --build` first, then the Svelte check if declared |

Keep [both tools](research/measurement/2026-12-14-svelte.md). Each can catch errors the other misses.
Use a config that includes both components and code. Check each component project in a reference tree.
For a JavaScript unit, set the config argument to its `jsconfig.json` in the local gate.
The default requires `tsconfig.json`. Without a config the tool can miss a broken TypeScript file.
A checker installed only at the workspace root needs an explicit gate in a child that does not declare it.

On upgrade, merge the three type steps and the new QM-05 row together. Keep local settings.
Run `harness verify fast --step ts-svelte`. Append the unit suffix if needed.
Check that a bad component and a bad TypeScript file each fail. Repair both and repeat.
An empty, repeated or cut final report cannot prove a pass.

## Owner classes of what a pack installs

| What | Class | Upgrade |
| --- | --- | --- |
| `[files]`, standards, rules | pack | Replace unchanged files. Supply a `.harness-new` copy for a local edit. |
| `[merge]` targets | merged | missing lines or tables added |
| `gates.toml`, `quality.toml`, `tools.toml` | local (seeded) | Keep local files. Write changes to a `.harness-new` copy. |

## Pack quality IDs

The packs use QM-01 for format and QM-05 for lint and type errors.
They use QM-38 for failed tests, QM-40 for test integrity and QM-64 for advisories.
The type check for QM-05 is **Proposed** in [quality-measures.md section 1.6](../packs/standards/docs/quality-measures.md#16-proposed-row-changes).

## Check Go tests for data races

**Proposed (R-273).** A new Go pack keeps `go-test` in the fast tier.
The full tier runs `go-race` for each configured Go module, including modules outside the change.
It uses the same pinned `gotestsum` and QM-38 gate. Each run has its own JUnit path.

1. Use a [supported system](https://go.dev/doc/articles/race_detector#Requirements) with cgo and a C compiler where required.
   Run `go env CGO_ENABLED`. Expect `1`.
2. For an existing installation, [upgrade the runner and review the new defaults](guide/README.md#7-upgrade-a-project).
   Merge the matching gate and quality row from the two `.harness-new` files.
   Keep an equivalent local gate if the project already has one.
3. Compare the project modules with the `go-race` entries in `harness/gates.toml`.
   In Git, run `git ls-files -- go.mod '*/go.mod'`. Expect a path for each tracked module.
   Check for one gate per intended module. The root gate has no `dir`. Each other gate needs the correct `dir`.
   Check deeper folders and existing installations manually. Automatic detection stops at depth two.
   Move reviewed `.harness-new` files aside before another upgrade.
   Add any missing Go units in `harness/project.toml` and review the new defaults during upgrade.
4. Run `harness verify full --step go-race` for a root module.
   For a unit named `api`, run `harness verify full --step go-race-api`.
   Expect `1 passed, 0 failed, 0 unknown, 0 deferred, 0 skipped.`
5. On failure, check the step log for `WARNING: DATA RACE` and both access locations.
   Repair the synchronization and repeat step 4. A missing compiler can also stop the test.

### Run independent Go race checks in pairs

**Proposed (R-275).** Full verification is serial by default. Try pairing on Linux or macOS with sibling modules.
Use separate checkouts for separate jobs. Within a job, both modules share the checkout.
Keep serial execution if they share writable fixtures, ports, services or generated files.

1. Choose a worker with capacity for two concurrent commands. Use the same revision, pins and build caches for both runs.
2. Run `harness verify full --all-units`. Expect zero failed and unknown rows. Record the totals and log folder.
3. Run `HARNESS_GO_RACE_PAIRS=1 harness verify full --all-units`. Expect the same totals and step order.
   Compare each test and finding in the two runs. Check `timing.json` for the total `wall_ms`.
   The sum of overlapping step times can exceed the total.
4. Plant a race in a disposable module. Repeat both commands. Expect the same `FAIL` row and test name.
   Repair the race. Repeat steps 2 and 3. Remove the variable to return to serial execution.

A pair requires two pinned `go-race-<unit>` commands with separate JUnit paths in distinct sibling module folders.
Between them, the first module can have its usual `go-vuln` step and the second can have its usual `go-lint` step.
Each module keeps its own order. Other intervening steps prevent pairing.
Root and nested modules cannot pair with one another. Custom arguments or step environment settings prevent a match.
The runner cannot tell if tests share external resources. Check this before enabling the option in CI.

## Isolate JUnit reports

Update the runner first. Use `parser = "junit"` and omit `report`.
Replace the fixed filename with a separate argument. Keep the other flags.

| Exporter | Argument pair |
| --- | --- |
| pytest | `"--junitxml", "{junit}"` |
| gotestsum | `"--junitfile", "{junit}"` |

Use unit names without slashes, colons or control characters.
The runner passes one absolute path under the current run folder.
Look in `.junit-<step>/report.xml`. Keep the XML free of secrets.
Normal log retention applies. Hidden folders can be absent from CI uploads.

An absent file or a link cannot prove success. A nonzero exit still fails a gate.
Test a failing case and a repair. Check the expected IDs and counts separately.
A program can copy old content into a new file. Use isolated workers.
The Python test step and fast Go test still use fixed paths. Isolate their outputs before a retry.

## Isolate nextest reports

Use a runner that supports `{nextest-junit}`. Keep the Rust step's flags.
Add `"--tool-config-file", "{nextest-junit}"` before any `--` separator.
For example, the full step can use these arguments in `harness/gates.toml`.

```toml
args = ["nextest", "run", "--locked", "--profile", "default",
        "--tool-config-file", "{nextest-junit}", "--retries", "0",
        "--no-tests=fail", "--workspace"]
```

- Use the `test` or `test-all` parser. Each uses QM-38. Omit `measure` and `report`.
- Give one `--profile NAME` pair. Use ASCII letters, digits, underscores or hyphens. Do not start with a hyphen.
- Keep [JUnit output](https://nexte.st/docs/machine-readable/junit/) at `junit.xml` for that profile.
  Leave `store.dir` unset. Keep any existing `--config-file` argument.

The runner writes a [tool configuration](https://nexte.st/docs/running/) with only the store directory.
The project takes precedence. If it redirects the file, nextest can still write to the old location.
The runner reads only `.junit-<step>/<profile>/junit.xml` in this run.
A missing report after a successful exit gives `UNKNOWN`. A nonzero exit still fails the gate.
The same retention and upload limits apply as for [JUnit](#isolate-junit-reports).
