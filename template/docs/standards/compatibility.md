# Compatibility

Status: **Decided**
Owner: the owner
Date: 2026-12-05

What the project keeps working across releases. Only the owner changes a rule. A rule marked **Proposed** is not in force. Owned elsewhere: version bumps and `Api-change:` ([GIT-12](git-review.md#git-12-versions-follow-semver-checked-by-tools)), the changelog ([GIT-13](git-review.md#git-13-the-changelog-is-generated-from-commits)), API shape ([api-design.md](api-design.md)), dependencies ([SEC-05](security.md#sec-05-every-dependency-passes-the-deny-policy)), the toolchain pin ([harness.md section 7.1](harness.md#71-version-policy)).

## 1. The public contracts

### COMPAT-01 Each public contract is listed with its snapshot

- Rule: Every public contract has a row below with its surface ID, owner document and snapshot file. A new surface adds a row before it ships. Human terminal output is not a contract; scripts use a machine-readable output mode. The surface IDs are also in `harness/project.toml` `[commits] api_surfaces`, so an `Api-change:` trailer can name them.
- Checked by: `review`.

The project fills this table. The rows below are common surfaces; delete the ones the project lacks.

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

- Rule: A change listed as breaking below follows [GIT-12](git-review.md#git-12-versions-follow-semver-checked-by-tools) for the bump, the `!` header and the `Api-change:` trailer, which names the surface ID. An added optional item is minor. Raising the minimum supported toolchain is minor.
- Checked by: `check:commits` (report), `review`.

| Surface ID | Breaking | Not breaking |
| --- | --- | --- |
| `cli` | remove or rename a command or flag; change a default; make an optional argument required | add a command, flag or alias |
| `output` | remove or rename a field; change its type or meaning; drop a record kind | add an optional field |
| `exit-codes` | change a code's meaning; reuse a code; map a cause to another code | none; a new code needs a new failure mode and a major bump |
| `error-codes` | change a code's kind or meaning; reuse a retired code | add a code; retire one after deprecation |
| `config` | remove or rename a key; change its meaning or default; add a required key | add an optional key with a default |
| `state` | drop a reader for a format version the support window covers | add a format version with a migration |
| `api` | what the pack's semver reference calls major | what it calls minor |
| `targets` | lower or drop a target's support tier | raise a support tier; add a target |
| `telemetry` | rename or remove a span, attribute or OTel metric | add one |

## 2. Deprecation

### COMPAT-03 Deprecate before you remove

- Rule: A breaking removal is marked deprecated in the release that adds its replacement, warns on stderr with the replacement and the removal version on each use, keeps working for at least one minor release (and 90 days after 1.0), and goes only in the release COMPAT-02 requires. Only an owner-approved security fix skips the wait.
- Checked by: `review`.

| Item | How to deprecate |
| --- | --- |
| library item | the language's deprecation marker, with the version and a note (the pack supplement gives the form) |
| config key | read under the old name as an alias, warn once per file |
| error code | `status = "deprecated"` in the registry |

## 3. Files on disk

Durable: config files, lockfiles, stores, audit logs, credential files, saved user files. Caches and run files are disposable; an unknown cache version is deleted and rebuilt.

### COMPAT-04 Every durable file carries a format version

- Rule: Each durable file the project writes holds an integer format version: a top-level key in TOML and JSON, a field on each JSONL record. `harness/formats.toml` lists every format name and version. A file newer than the build knows is refused with a config error and an upgrade hint, and never rewritten.
- Checked by: `review`.

### COMPAT-05 Migrations go forward, write atomically and keep a backup

- Rule: A migration reads version N and returns N plus 1, chained to the current version. A user-layer or state file is copied to `<file>.v<N>.bak`, then migrated and written back atomically (write a temporary file, then rename). A project file is migrated in memory only and rewritten only by a command that writes it. Each old version keeps a fixture and golden output under `tests/fixtures/formats/`.
- Checked by: `review`.

Support window: every version since 1.0; before 1.0, the previous minor only.

### COMPAT-10 Paths join through Path, and text files use LF

- Rule (**Proposed**): Code joins paths with the language's path type, never by string concatenation. The root `.gitattributes` fixes LF line endings. No two tracked paths differ only by case.
- Checked by: `check:links`, `review`.

## 4. Serialization evolution

### COMPAT-06 Inputs and outputs evolve by fixed serde rules

- Rule: Each serialized type (serde in the rust pack, a schema library elsewhere) follows the row for its direction. A removed key or field name is never reused with a new meaning.
- Checked by: `review`.

| Direction | Unknown field | Missing field | Rename | Unknown enum value |
| --- | --- | --- | --- | --- |
| Output: machine output, API results | readers ignore it; the project adds only optional fields | never; present or left out as documented | never | readers accept it as unknown |
| Wire input from servers and clients | ignore it | default or a typed error | not ours to choose | an `Unknown` variant, or a fail-closed path |
| Config files | warn with the file and key path | default | old name kept as an alias, deprecated under COMPAT-03 | config error |
| Security policy config | config error; the policy denies every request | default | as config | config error |
| Durable state of the same version | error: the file is corrupt | error | never inside one version | error |

## 5. Updates

### COMPAT-08 Updates follow a fixed cadence

- Rule: The toolchain moves to a new stable within the lag limit of the pack's toolchain-age row (QM-137 in the rust pack). Dependencies move one package per pull request, in a weekly batch; an advisory fix moves at once under an [SEC-08](security.md#sec-08-every-supply-chain-exception-has-id-reason-owner-and-expiry) exception. Tool pins in `harness/tools.toml` follow the same steps.
- Checked by: `review`.

## 6. Support tiers for target platforms

### COMPAT-09 Each target's support tier promises only what CI proves

- Rule: `harness/targets.toml` lists each target with its support tier, and each tier names the CI job that proves its promise. A target never claims more than its jobs run. Lowering a target's tier is a breaking change under COMPAT-02.
- Checked by: `review`.

| Support tier | Promise | CI proof |
| --- | --- | --- |
| 1 | Release artifact. The full tier passes on that platform; a failure blocks the release. | `test-all` on that OS and architecture |
| 2 | Release artifact. Builds and lints clean. Smoke test: `--version` and one real call. | a lint job for the target plus a smoke job |
| 3 | No artifact, no CI, no promise. May build from source. | none |

The project's target assignment lives in `harness/targets.toml`.

## Rules in language packs

| ID | Pack |
| --- | --- |
| COMPAT-07 | rust (`packs/rust/standards/compatibility.md`) |
