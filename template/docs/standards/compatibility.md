# Compatibility

Status: **Decided**
Owner: the owner
Date: 2026-12-05

These rules define which contracts must continue to work across releases. Only the owner changes a rule. A rule marked **Proposed** is not in force. See [GIT-12](git-review.md#git-12-versions-follow-semver-checked-by-tools) for versions and `Api-change:` and [GIT-13](git-review.md#git-13-the-changelog-is-generated-from-commits) for the changelog. Related topics include [API design](api-design.md), dependencies under [SEC-05](security.md#sec-05-every-dependency-passes-the-deny-policy) and [toolchain versions](harness.md#71-version-policy).

## 1. The public contracts

### COMPAT-01 Each public contract is listed with its snapshot

- Rule: Give each public contract a table row with its surface ID, owner document and snapshot file. Add a row for each new surface before release. List the IDs in `harness/project.toml` under `[commits] api_surfaces` so an `Api-change:` trailer can identify a surface.
- Checked by: `review`.

Human terminal output is outside the contract. Scripts use a machine-readable output mode.

Complete the table for the project. Remove rows for surfaces that the project does not have.

| Surface ID | Contract | Owner document | Snapshot |
| --- | --- | --- | --- |
| `cli` | command names, flags, argument words, defaults | architecture | CLI help cases |
| `output` | the machine-readable output of each command | architecture | golden file per command |
| `exit-codes` | the exit code table | architecture | the exit code test table |
| `error-codes` | the error code strings and their kinds | [API-10](api-design.md#api-10-one-registry-holds-every-error-code-and-a-code-is-never-reused) | `contracts/error-codes.toml` |
| `config` | keys and meaning of each config file | architecture | the config JSON Schema |
| `state` | durable files the project writes | architecture | `harness/formats.toml` |
| `api` | the public library or network API | [api-design.md](api-design.md) | the pack's public API list |
| `targets` | the support tier of each target platform | section 6 | `harness/targets.toml` |
| `telemetry` | span names, attribute names and OTel metric names | [observability.md](observability.md) | `harness/telemetry.toml` |

### COMPAT-02 A break needs a major version, decided per surface

- Rule: For each breaking change below, follow [GIT-12](git-review.md#git-12-versions-follow-semver-checked-by-tools) for the version increase, `!` header and `Api-change:` trailer. Name the surface ID in the trailer. An optional addition or an increase in the minimum supported toolchain version is a minor change.
- Checked by: `check:commits` (report), `review`.

| Surface ID | Breaking | Not breaking |
| --- | --- | --- |
| `cli` | remove or rename a command or flag, change a default, or require a previously optional argument | add a command, flag or alias |
| `output` | remove or rename a field, change its type or meaning, or remove a record kind | add an optional field |
| `exit-codes` | change the meaning of a code, reuse a code or assign a different code to a cause | None. A new code requires a new failure mode and a major version increase. |
| `error-codes` | change the kind or meaning of a code, or reuse a retired code | add a code or retire one after deprecation |
| `config` | remove or rename a key, change its meaning or default, or add a required key | add an optional key with a default |
| `state` | remove a reader for a format version within the support window | add a format version with a migration |
| `api` | what the pack's semver reference calls major | what it calls minor |
| `targets` | lower or remove a target's support tier | raise a support tier or add a target |
| `telemetry` | rename or remove a span, attribute or OTel metric | add one |

## 2. Deprecation

### COMPAT-03 Deprecate before you remove

- Rule: If removal breaks a contract, mark the item deprecated in the release that introduces its replacement. On each use, warn on stderr. Name the replacement and the removal version.
- Checked by: `review`.

Keep the item functional for at least one minor release. After 1.0, also allow at least 90 days. Remove it only in the release that COMPAT-02 requires. Only a security fix with owner approval can bypass the wait.

| Item | How to deprecate |
| --- | --- |
| library item | the language's deprecation marker, with the version and a note (the pack supplement gives the form) |
| config key | read under the old name as an alias, warn once per file |
| error code | `status = "deprecated"` in the registry |

## 3. Files on disk

Durable files include configuration files, lockfiles, stores, audit logs, credential files and saved user files. Caches and run files are disposable. Delete and rebuild a cache with an unknown version.

### COMPAT-04 Every durable file carries a format version

- Rule: Include an integer format version in each durable file that the project writes. Use a top-level key in TOML and JSON and a field in each JSONL record. List each format name and version in `harness/formats.toml`.
- Checked by: `review`.

Reject a file with a version newer than the build supports. Give a configuration error and an upgrade hint. Never rewrite that file.

### COMPAT-05 Migrations go forward, write atomically and keep a backup

- Rule: Migrate from version N to N plus 1. Repeat until you reach the current version. Keep a fixture and golden output for each old version under `tests/fixtures/formats/`.
- Checked by: `review`.

Before you migrate a user-layer or state file, copy it to `<file>.v<N>.bak`. Write the result atomically with a temporary file and a rename.

Migrate a project file in memory only. Only a command that writes the project file can rewrite it.

Support every version since 1.0. Before 1.0, support only the previous minor version.

### COMPAT-10 Paths join through Path, and text files use LF

- Rule (**Proposed**): Join paths only with the path type of the language, never by string concatenation. Set LF line endings in the root `.gitattributes`. Never track two paths that differ only by case.
- Checked by: `check:links`, `review`.

## 4. Serialization evolution

### COMPAT-06 Inputs and outputs evolve by fixed serde rules

- Rule: For each serialized type, follow the row for its direction. Never reuse a removed key or field name with a new meaning.
- Checked by: `review`.

The Rust pack uses serde. Other packs use a schema library.

| Direction | Unknown field | Missing field | Rename | Unknown enum value |
| --- | --- | --- | --- | --- |
| Machine output and API results | Readers ignore it. The project adds only optional fields. | Fields must occur exactly as documented, including any permitted omissions. | never | readers accept it as unknown |
| Wire input from servers and clients | ignore it | default or a typed error | not ours to choose | an `Unknown` variant, or a fail-closed path |
| Config files | warn with the file and key path | default | old name kept as an alias, deprecated under COMPAT-03 | config error |
| Security policy config | Configuration error. The policy denies every request. | default | as config | config error |
| Durable state of the same version | error due to a corrupt file | error | never inside one version | error |

## 5. Updates

### COMPAT-08 Updates follow a fixed cadence

- Rule: Update to a new stable toolchain within the age limit of the pack (QM-137 in the Rust pack). Update dependencies in a weekly batch with one package per pull request. Apply an advisory fix immediately under an [SEC-08](security.md#sec-08-every-supply-chain-exception-has-id-reason-owner-and-expiry) exception.
- Checked by: `review`.

Follow the same procedure for tool pins in `harness/tools.toml`.

## 6. Support tiers for target platforms

### COMPAT-09 Each target's support tier promises only what CI proves

- Rule: List each target and its support tier in `harness/targets.toml`. Name the CI job that proves each tier. Claim only the support that those jobs demonstrate.
- Checked by: `review`.

A lower support tier is a breaking change under COMPAT-02.

| Support tier | Promise | CI proof |
| --- | --- | --- |
| 1 | Release artifact. The full tier passes on that platform. A failure blocks the release. | `test-all` on that OS and architecture |
| 2 | Release artifact. The build and lint checks pass. The smoke test runs `--version` and one real call. | a lint job for the target plus a smoke job |
| 3 | No artifact, no CI, no promise. May build from source. | none |

The project's target assignment lives in `harness/targets.toml`.

## Rules in language packs

| ID | Pack |
| --- | --- |
| COMPAT-07 | rust (`packs/rust/standards/compatibility.md`) |
