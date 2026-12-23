# Compatibility

Status: **Decided**
Owner: the owner
Date: 2026-12-05

These rules define which contracts keep working across releases.

### COMPAT-01 Each public contract is listed with its snapshot

- Rule: Give each public contract a row below before its release, and list its ID in `harness/project.toml` under `[commits] api_surfaces`. Remove the rows that the project does not have.

Human terminal output is no contract.

| Surface ID | Snapshot | Breaking | Not breaking |
| --- | --- | --- | --- |
| `cli` | CLI help cases | remove or rename a command or flag, change a default, require an optional argument | add a command, flag or alias |
| `output` | golden file per command | remove or rename a field, change its type or meaning, remove a record kind | add an optional field |
| `exit-codes` | exit code test table | add or reuse a code, change its meaning or a cause's code | none |
| `error-codes` | `contracts/error-codes.toml` | change the kind or meaning of a code, reuse a retired code | add a code, retire one after deprecation |
| `config` | config JSON Schema | remove or rename a key, change its meaning or default, add a required key | add an optional key with a default |
| `state` | `harness/formats.toml` | remove a reader for a supported format version | add a format version with a migration |
| `api` | the pack's public API list | what the pack's semver reference calls major | what it calls minor |
| `targets` | `harness/targets.toml` | lower or remove a support tier | raise a tier, add a target |
| `telemetry` | `harness/telemetry.toml` | rename or remove a span, attribute or metric | add one |

### COMPAT-02 A break needs a major version, decided per surface

- Rule: A breaking change follows [GIT-12](git-review.md#git-12-versions-follow-semver-checked-by-tools), and its `Api-change:` trailer names the surface ID. An optional addition or a higher minimum toolchain version is a minor change.
- Checked by: `commits` (report), `review`.

### COMPAT-03 Deprecate before you remove

- Rule: Mark an item deprecated in the release that brings its replacement. Each use warns on stderr with the replacement and the removal version. Keep the item for at least one minor release, and after 1.0 also for at least 90 days.

Only a security fix with owner approval skips the wait. A config key stays as an alias with one warning per file. An error code gets `status = "deprecated"`.

### COMPAT-04 Every durable file carries a format version

- Rule: Each durable file that the project writes, such as a config, store or audit log, has an integer format version that `harness/formats.toml` lists. Reject a newer version with a configuration error and an upgrade hint, and never rewrite that file.

### COMPAT-05 Migrations go forward, write atomically and keep a backup

- Rule: Migrate one version at a time, with a fixture and golden output per old version under `tests/fixtures/formats/`. Copy a user or state file to `<file>.v<N>.bak`, write a temporary file and rename it.

Migrate a project file only in memory, unless the command writes that file. Support every version since 1.0. Before 1.0, support only the previous minor version.

### COMPAT-10 Paths join through Path, and text files use LF

- Rule (**Proposed**): Join paths only with the path type of the language. Set LF line endings in the root `.gitattributes`. Never track two paths that differ only by case.
- Checked by: `links`, `review`.

### COMPAT-06 Inputs and outputs evolve by fixed serde rules

- Rule: Follow the row for the direction of each serialized type. Never reuse a removed key or field name with a new meaning.

| Direction | Unknown field | Missing field | Rename | Unknown enum value |
| --- | --- | --- | --- | --- |
| Output, API results | readers ignore it | only as documented | never | readers accept it |
| Wire input | ignore | default or typed error | not ours | `Unknown` variant or fail closed |
| Config files | warn with file and key path | default | alias, COMPAT-03 | config error |
| Security policy | config error, deny every request | default | alias, COMPAT-03 | config error |
| State, same version | error | error | never | error |

### COMPAT-08 Updates follow a fixed cadence

- Rule: Update the toolchain within the pack's age limit (QM-137 in Rust). Update dependencies and tool pins weekly, one package per pull request. Apply an advisory fix at once under an SEC-08 exception.

### COMPAT-09 Each target's support tier promises only what CI proves

- Rule: List each target, its support tier and the CI job that proves it in `harness/targets.toml`.

| Support tier | Promise | CI proof |
| --- | --- | --- |
| 1 | Release artifact. A failure of the full tier blocks the release. | `test-all` on that OS and architecture |
| 2 | Release artifact. It builds, lints and runs `--version` and one real call. | a lint job and a smoke job |
| 3 | None | none |
