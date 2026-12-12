# Security and supply-chain measures for the agent harness

Background research from the nexo project, dated 2026-11-28; kept unchanged. Links to nexo files may not resolve.

Status: research notes, 2026-11-28
Scope: machine checks for security and supply chain, run through `cargo xtask`, strict enough for code that AI agents write.
Builds on: `rust-quality.md` (section 6 covers deny, audit, vet, crev and geiger in brief). This note verifies, corrects and extends it.

## How to read this

- **[V]** means verified today in a primary source: the tool's repository, crates.io API, GitHub releases API, official docs, or a local `--help` run. The source is named.
- **[V local X]** means confirmed on the locally installed version X, which can be older than the latest release. Re-check flags on the pinned version.
- **UNVERIFIED** means I could not confirm it in a primary source. Treat it as an open question.
- Versions and dates come from the crates.io API (`/api/v1/crates/<name>/<version>`) and the GitHub releases API, queried 2026-11-28.
- "Start value" marks my own proposal. It is not taken from a study.
- Tiers: **fast** runs on every edit, under about 30 s, offline. **full** runs before a commit or PR. **scheduled** runs nightly or weekly, and on release tags.
- Gate means the step fails the build. Report means the step writes JSON and never fails the build.

Terms used below:

- **SARIF**: Static Analysis Results Interchange Format, a JSON standard for tool findings.
- **SLSA**: Supply-chain Levels for Software Artifacts, a spec of build integrity levels.
- **OIDC**: OpenID Connect; here, a CI job proves its identity to a registry with a short-lived signed token.
- **Yanked**: a crate version its author marked as not for new use; it stays downloadable for existing lockfiles.
- **Trust boundary**: a place where data or control passes between parties with different privileges, for example network input reaching the gateway.
- **Homoglyph**: a character that looks like another, for example Cyrillic `а` and Latin `a`.
- **Sparse index**: the HTTP form of the crates.io index that Cargo reads; one small file per crate.
- **purl**: package URL, a standard string that names a package, for example `pkg:cargo/serde@1.0.0`.

## 1. Decisions in one screen

1. `cargo-deny` is the core supply-chain gate: advisories, licenses, bans, sources and build-script policy in one config. It runs offline in fast tier and online in full tier.
2. Cargo 1.100 ships a native dependency cooldown (`registry.global-min-publish-age`). Turn it on at 7 days. Cargo skips the check for versions already in `Cargo.lock`, so the gate is an xtask check on the age of every new lockfile entry.
3. Allow-list build scripts and proc macros. Any new crate that runs code at build time needs a human-approved entry.
4. `zizmor` (Rust, on crates.io) gates every workflow change. All action references are pinned to full commit SHAs.
5. Secret scanning gates every commit. Use `ripsecrets` (Rust) in the fast tier and `betterleaks` or `gitleaks` (Go, CI-only) in full tier.
6. `cargo-vet` starts report-only and becomes a gate before the first public binary release.
7. Release builds embed the dependency list (`cargo-auditable`), ship a CycloneDX SBOM, carry a GitHub artifact attestation, and pass a build-twice reproducibility check.
8. Panic and overflow policy: `overflow-checks = true` in release, clippy panic lints denied in non-test code, and a counted budget for every `#[expect]` that bypasses them.
9. A threat-model file is a gated artifact: the xtask fails when a trust-boundary crate changes without a matching `THREATS.md` update.
10. Every suppression (ignore, skip, bypass, exemption, allow comment) counts against a ratcheted budget with an owner and an expiry. Agents cannot raise the budget.

## 2. Corrections to `rust-quality.md`

Corrections:
- cargo-deny and cargo-audit both emit **SARIF** as well as JSON (`cargo deny --format sarif`, `cargo audit --format sarif`) [V local cargo-deny 0.20.2, cargo-audit 0.22.1].
- cargo-vet's latest GitHub release is **v0.10.4 (2026-11-18)**. crates.io still shows 0.10.3 (2026-10-22) [V: GitHub releases API, crates.io API]. Pin the crates.io version or install the GitHub binary; do not mix.
- cargo-geiger's repository moved to **`geiger-rs/cargo-geiger`**. The old `rust-secure-code` URL redirects [V: GitHub API]. What it counts is now confirmed (section 4.10).
- **gitleaks is feature complete.** Its README says only security fixes will follow, and points to **betterleaks** [V: gitleaks README]. Plan on betterleaks.
- Cargo 1.100 adds `registry.global-min-publish-age`. `rust-quality.md` does not mention it. It changes the dependency-update policy (section 4.15).

Confirmations (no change needed):

- cargo-deny `confidence-threshold` defaults to 0.8 [V: licenses config page]. The `0.93` in `rust-quality.md` is a stricter choice; I did not re-confirm that the docs example uses it.
- `cargo-crev` adoption stays low: 113k downloads against 769k for cargo-vet [V crates.io].

## 3. Cross-cutting rules for the harness

### 3.1 How xtask calls each tool

- One file, `tools.toml`, lists every external tool with: name, exact version, install source (`cargo`, `binstall`, or `binary`), and SHA-256 of the binary for `binary` installs.
- `cargo xtask tools check` runs `<tool> --version` and compares it with `tools.toml`. A mismatch fails the step with the exact install command.
- Each check step runs the tool as a child process with `std::process::Command`, asks for JSON or SARIF, writes it to `target/xtask/<step>.json`, and parses it with `serde_json`.
- The step decides pass or fail from the parsed output plus the exit code. It never relies on the exit code alone, because several tools mix error and finding codes.
- CI-only tools (Go or Python binaries) are marked `ci_only = true`. Locally the step prints `deferred to CI` and exits 0 in fast tier. In full tier on a machine without the tool, it fails unless `--allow-deferred` is passed. CI never passes that flag.
- In CI, CI-only tools come from a release asset whose SHA-256 is in `tools.toml`, or from an action pinned to a commit SHA.
- The fast tier never touches the network. Steps that need it use `--offline`, `--frozen`, or a cached database with a staleness limit.

### 3.2 Suppression budget: the main anti-gaming control

Every tool in this note has an escape hatch. An agent that wants a green build will find it. Known hatches:

| Tool | Escape hatch |
|---|---|
| cargo-deny | `[advisories] ignore`, `[bans] skip` and `skip-tree`, `[[bans.build.bypass]]`, `[licenses] exceptions` and `clarify`, `[sources] allow-git` |
| cargo-audit | `--ignore <ID>` [V local help]; a config-file ignore list (file name UNVERIFIED) |
| cargo-vet | `cargo vet regenerate exemptions`, `add-exemption`, `trust`, new `imports` |
| cargo-geiger | none in tool; the hatch is editing the threshold |
| gitleaks or betterleaks | `gitleaks:allow` comment, `.gitleaksignore`, `--baseline-path` |
| zizmor | `# zizmor: ignore[rule]`, `zizmor.yml` `rules.<id>.ignore`, `--persona`, `--min-severity` |
| clippy | `#[expect(...)]`, `#[allow(...)]`, crate-level attributes, `clippy.toml` thresholds |
| Any step | editing `xtask` source, `tools.toml`, thresholds, or CI YAML |

Rules:

1. `cargo xtask suppressions` counts every hatch above by parsing the config files and grepping source for the comment forms. It writes `target/xtask/suppressions.json`.
2. The counts are compared with `quality/suppressions.lock`, a committed file. Any increase fails the full tier. A decrease rewrites the lock (the ratchet only goes down).
3. Each suppression needs four fields, as codex does for advisory ignores [V via `rust-quality.md`]: id, reason, owner, and expiry date. The xtask fails on a missing field or a past expiry. cargo-deny supports `reason` and `expiry` on advisory ignores natively [V: advisories config page].
4. `CODEOWNERS` assigns `deny.toml`, `supply-chain/`, `zizmor.yml`, `.gitleaksignore`, `quality/`, `tools.toml`, `xtask/` and `.github/` to a human. Branch protection requires that owner's review. This is the only control an agent cannot route around from inside the repo.
5. A PR that changes both a gated file and a suppression file gets a `needs-human-security-review` label from CI.

### 3.3 Tool-provenance rule

Tools themselves are supply-chain inputs. A security tool installed from the wrong crate is an attack. Example found today: the crates.io crate named `kingfisher` (0.1.2, 2023, repo `mongrov/kingfisher`) is **not** MongoDB's secret scanner of the same name [V: crates.io API, GitHub API]. `tools.toml` therefore records the expected repository URL, and `xtask tools check` compares it with crates.io metadata before install.

## 4. Measures

Each measure uses the same eight fields:
**(1) Definition. (2) Evidence and weaknesses. (3) Tool. (4) xtask call and output. (5) Threshold. (6) Tier. (7) Gate or report. (8) Gaming and counter-measure.**

### 4.1 Known vulnerabilities in dependencies (RustSec advisories)

1. **Definition.** Count of packages in `Cargo.lock` whose resolved version matches a RustSec advisory of kind vulnerability, unsound, unmaintained, or a yanked version. An advisory is a database entry with an id (`RUSTSEC-YYYY-NNNN`), affected version ranges, and a kind.
2. **Evidence.** Known-vulnerable dependencies are a top attack vector in Ladisa et al., "SoK: Taxonomy of Attacks on Open-Source Software Supply Chains", IEEE S&P 2023. The taxonomy covers 107 attack vectors, 94 incidents and 33 safeguards [V: arXiv 2204.04008 abstract via search]. Weaknesses: the database only knows reported issues; it reports a vulnerable crate even if the vulnerable function is never called (false positives); it misses unreported bugs (false negatives).
3. **Tool.** `cargo-deny` 0.22.2, released 2026-11-27, https://github.com/EmbarkStudios/cargo-deny, active (pushed 2026-11-27) [V]. `cargo-audit` 0.23.0, 2026-11-10, https://github.com/rustsec/rustsec, active [V]. Use cargo-deny as the gate; cargo-audit only for binaries (4.2).
4. **xtask call.** Fast: `cargo deny --offline --format json check advisories`. Full: `cargo deny --locked --format json check advisories` (fetches the database). Output: JSON diagnostics (stream layout UNVERIFIED; local help says audit-compatible JSON goes to stdout). The exit code is a bitset: advisories `0x1`, bans `0x2`, licenses `0x4`, sources `0x8` [V: cargo-deny check docs; flags V local 0.20.2]. Offline mode enforces `maximum-db-staleness`, default `P90D` [V]. Set it to `P7D`. `cargo xtask setup` runs `cargo deny fetch` once a day, and every full-tier run refreshes it. If the cache is stale, the fast tier prints the fetch command and fails; the agent runs it and retries.
5. **Threshold.** Zero unignored advisories. Config: `unmaintained = "all"`, `unsound = "all"`, `yanked = "deny"` [V keys and values: advisories config page; defaults are `workspace`, `workspace`, `warn`]. Basis: policy, not a study. Every surveyed project with cargo-deny runs it at zero [V via `rust-quality.md`].
6. **Tier.** Fast (offline, cached DB) and full (online).
7. **Gate.** A new advisory on `main` is not caused by the PR, so the scheduled job opens an issue instead of blocking unrelated PRs. PRs that touch `Cargo.lock` are always blocked.
8. **Gaming.** Agent adds an `ignore` entry, or downgrades `unmaintained` to `none`. Counter: suppression budget (3.2); xtask also asserts the four `[advisories]` levels equal the committed values.

### 4.2 Vulnerabilities in shipped binaries

1. **Definition.** Advisory matches against the dependency list embedded in a release binary, rather than against the lockfile. `cargo-auditable` writes a zlib-compressed JSON dependency list into a linker section named `.dep-v0`, under 4 kB even for 400 dependencies [V: cargo-auditable README].
2. **Evidence.** Lets anyone audit a deployed binary years later, which a lockfile scan cannot do. Readers: cargo-audit 0.17.3+, trivy 0.31.0+, grype 0.83.0+, osv-scanner 2.0.1+ for container images, syft 1.15.0+ [V: README]. Weaknesses: statically linked C libraries are not listed; it does nothing against malicious code [V: README]. An RFC to upstream this into Cargo (rust-lang/rfcs#2801) is postponed [V].
3. **Tool.** `cargo-auditable` 0.7.8, 2026-11-25, https://github.com/rust-secure-code/cargo-auditable, active [V]. Reader: `cargo audit bin` [V local 0.22.1].
4. **xtask call.** Release build: `cargo auditable build --release --locked`. Then `cargo audit --format json bin target/release/<bin>`. Also assert the `.dep-v0` section exists, by reading the binary with the `object` crate in xtask.
5. **Threshold.** Zero advisories; section present in every release binary. Policy.
6. **Tier.** Scheduled (on release tags and nightly against the last release).
7. **Gate** on release. A missing section means the release used the wrong build command.
8. **Gaming.** Agent changes the release workflow back to plain `cargo build`. Counter: the release job runs `cargo xtask release-verify`, which fails if the section is absent; `.github/` is human-owned.

### 4.3 Reachability-filtered advisories

1. **Definition.** For each advisory, whether the vulnerable function is reachable from the workspace call graph. Output splits findings into "called" and "uncalled".
2. **Evidence.** Reachability cuts false positives in Go's ecosystem tooling, which is the model here. Weakness: static call graphs miss dynamic dispatch and macros, so "uncalled" is not proof. No paper measured this for Rust. UNVERIFIED for accuracy on Rust.
3. **Tool.** No Rust-native tool found. Best CI-only option: `osv-scanner` v2.7.1, 2026-11-09, https://github.com/google/osv-scanner, Go, active [V]. It reads `Cargo.lock` and offers `--call-analysis=rust`; JSON gains an `experimentalAnalysis` field [V: osv-scanner output docs]. Formats: table, markdown, json, sarif, spdx-2-3, cyclonedx 1.4 to 1.7 [V]. Exit codes: 0 clean, 1 findings, 127 error, 128 no packages [V].
4. **xtask call.** CI-only: `osv-scanner scan source --format json --call-analysis=rust -L Cargo.lock` [V local 2.6.0 help]. The help warns that Rust call analysis "will run build scripts", so run it only in an isolated CI job. Parse the JSON; record called and uncalled counts.
5. **Threshold.** No evidence-based threshold. Start report-only and ratchet.
6. **Tier.** Scheduled.
7. **Report.** It is a second opinion on 4.1. It must never downgrade a cargo-deny finding.
8. **Gaming.** Agent cites "uncalled" to justify an ignore in `deny.toml`. Counter: ignore reasons may not reference reachability alone; a human must approve (3.2).

### 4.4 License policy

1. **Definition.** Each dependency's SPDX license expression must satisfy an allow list. SPDX is a standard set of license identifiers and an expression grammar (`MIT OR Apache-2.0`).
2. **Evidence.** Legal, not security. Weakness: license text detection is heuristic; cargo-deny scores text matches with a confidence value, default 0.8 [V].
3. **Tool.** `cargo-deny` 0.22.2 [V].
4. **xtask call.** `cargo deny --offline --format json check licenses`. Exit bit `0x4`.
5. **Threshold.** Zero violations; `confidence-threshold = 0.93` (start value, from `rust-quality.md`); `unused-allowed-license = "deny"` so the allow list cannot grow silently [V keys]. Policy.
6. **Tier.** Fast.
7. **Gate.** Cheap and deterministic.
8. **Gaming.** Agent adds a license to `allow` or an `exceptions` entry. Counter: `allow` list is pinned by xtask against `quality/licenses.lock`; exceptions count against the budget.

### 4.5 Banned crates, duplicate versions, wildcards

1. **Definition.** (a) any crate on the deny list; (b) count of crates present in more than one version; (c) any `*` version requirement.
2. **Evidence.** Duplicates raise build time and attack surface; no study gives a safe number. Wildcards let the resolver pick any version, which defeats review.
3. **Tool.** `cargo-deny` 0.22.2 `[bans]`. Keys: `multiple-versions` (default `warn`), `wildcards` (default `warn`), `deny` with `wrappers`, `reason`, `use-instead`, `skip`, `skip-tree` [V: bans config page].
4. **xtask call.** `cargo deny --offline --format json check bans`. Exit bit `0x2`.
5. **Threshold.** Banned and wildcards: zero, `deny`. Duplicates: `multiple-versions = "deny"` with a counted `skip` list. Start value: duplicates may not rise above the count at adoption.
6. **Tier.** Fast.
7. **Gate.**
8. **Gaming.** Agent adds `skip-tree` with infinite depth, which hides a whole subtree. Counter: xtask rejects `skip-tree` entries without `depth`, and every `skip` counts against the budget.

### 4.6 Source policy

1. **Definition.** Every dependency comes from an allowed registry or git URL. `unknown-registry` and `unknown-git` default to `warn` [V: sources config page].
2. **Evidence.** Git dependencies bypass crates.io yanking and RustSec coverage. Weakness: none known beyond config drift.
3. **Tool.** `cargo-deny` 0.22.2 `[sources]` [V].
4. **xtask call.** `cargo deny --offline --format json check sources`. Exit bit `0x8`.
5. **Threshold.** `unknown-registry = "deny"`, `unknown-git = "deny"`, `required-git-spec = "rev"`, zero `allow-git` entries. Policy.
6. **Tier.** Fast.
7. **Gate.**
8. **Gaming.** Agent adds `allow-git` or `allow-org`. Counter: budget; `unused-allowed-source = "deny"` [V key].

### 4.7 Build scripts, proc macros and shipped executables

1. **Definition.** (a) set of crates with a `build.rs`; (b) set of proc-macro crates; (c) native executables, scripts or archives inside crate sources. Build scripts and proc macros run arbitrary code at compile time, on the developer's and CI's machine.
2. **Evidence.** The August 2026 crates.io incident used exactly this path. Compromised releases of `arrayref`, `internment` and `append-only-vec` added a typosquatted dependency, `proc-macro1`. Its `build.rs` downloaded and launched a binary during `cargo build` or `cargo check` [V: JFrog research post]. Weakness of an allow list: a trusted crate can be compromised, as here. Pair it with the cooldown (4.15).
3. **Tool.** `cargo-deny` 0.22.2 `[bans.build]`: `allow-build-scripts` (list; empty list means none), `executables` (default `deny`), `interpreted` (default `allow`), `script-extensions`, `enable-builtin-globs`, `include-dependencies` (default `false`), `include-workspace`, `include-archives`, and `[[bans.build.bypass]]` keyed by SHA-256 of the build script [V: bans config page]. Proc-macro list: no tool; compute in xtask.
4. **xtask call.** cargo-deny as in 4.5. Proc macros: `cargo metadata --format-version 1 --locked`, collect packages with a target of kind `proc-macro`, compare with `quality/proc-macros.lock`. Same for packages with a `custom-build` target versus `allow-build-scripts`. Output JSON: added, removed.
5. **Threshold.** Zero unlisted build scripts or proc macros. `include-dependencies = true`, `executables = "deny"`, `interpreted = "deny"`, `include-archives = true`. Policy.
6. **Tier.** Fast.
7. **Gate.** A new compile-time code runner is the highest-risk dependency change.
8. **Gaming.** Agent adds a `bypass` with a fresh checksum, or appends to the allow list. Counter: both files are human-owned; the checksum bypass makes later changes visible, since a mismatch re-enables scanning [V].

### 4.8 Third-party audit coverage (cargo-vet)

1. **Definition.** Share of dependency versions covered by an audit record that meets a criterion. Built-in criteria: `safe-to-run` (no harm when built, run or tested locally) and `safe-to-deploy` (no serious vulnerability when it handles untrusted input); `safe-to-deploy` implies `safe-to-run` [V: cargo-vet built-in criteria page]. Audits can be imported from peers and can cover a version delta [V: book intro].
2. **Evidence.** Human review of dependency code is the direct control against malicious crates. Mozilla and Google publish audit sets [V via `rust-quality.md`]. Weaknesses: audit quality is unmeasured; imports transfer trust; `regenerate exemptions` makes `check` pass without any review [V: commands page].
3. **Tool.** `cargo-vet` 0.10.3 on crates.io (2026-10-22); 0.10.4 on GitHub (2026-11-18). https://github.com/mozilla/cargo-vet, active [V].
4. **xtask call.** Full: `cargo vet --locked --output-format json check` [V flags: commands page]. Fast: `cargo vet --frozen --output-format json check`, which needs a populated cache [V]. Exit status on failure is not documented. UNVERIFIED; test it and parse the JSON instead.
5. **Threshold.** Phase 1: report the exemption count. Phase 2 (before first public binary): gate on `check`, and the exemption count may only fall. No evidence-based number.
6. **Tier.** Full; scheduled `cargo vet suggest` for the backlog.
7. **Report** first, then **gate**. Reason: the first audit backlog is large and would block all work.
8. **Gaming.** Agent runs `cargo vet regenerate exemptions` or `certify` itself. Counter: `supply-chain/` is human-owned. xtask fails if `audits.toml` gains an entry whose auditor is not in `quality/auditors.toml`; agents are never listed there. The auditor field name (`who`) is UNVERIFIED.

### 4.9 Web-of-trust reviews (cargo-crev)

1. **Definition.** Signed review proofs published by individuals, aggregated through a trust graph.
2. **Evidence.** Low adoption: 113k downloads, no surveyed project uses it [V crates.io; `rust-quality.md`]. Weakness: sparse coverage means most crates have no review.
3. **Tool.** `cargo-crev` 0.27.1, 2026-04-12, https://github.com/crev-dev/cargo-crev, maintained at a slow cadence (pushed 2026-11-06) [V].
4. **xtask call.** None.
5. **Threshold.** Not used.
6. **Tier.** None.
7. **Neither.** cargo-vet covers the same need with better tooling.
8. **Gaming.** Not applicable.

### 4.10 Unsafe code in the dependency tree

1. **Definition.** Per package, counts of `unsafe` versus safe items in five classes: functions, expressions, impl blocks, traits and methods. Each class is split into used (compiled for the selected features and target) and unused. A flag records `#![forbid(unsafe_code)]` [V: `cargo-geiger-serde/src/report.rs`, structs `CounterBlock`, `Count`, `UnsafeInfo`].
2. **Evidence.** Evans, Campbell and Soffa, "Is Rust Used Safely by Software Developers?", ICSE 2020. Under 30 percent of crates use `unsafe` directly. Over half cannot be fully checked by the compiler, because unsafe sits in their dependency chain [V: arXiv 2007.00752 abstract]. Xu et al., "Memory-Safety Challenge Considered Solved? An In-Depth Study with All Rust CVEs", TOSEM, found memory-safety CVEs inside unsafe code [UNVERIFIED: title confirmed by search, numbers not read]. Weaknesses: counts are not risk; one wrong unsafe line outweighs a thousand correct ones. The README says it is not meant to judge whether code is insecure [V].
3. **Tool.** `cargo-geiger` 0.14.0, 2026-10-12, https://github.com/geiger-rs/cargo-geiger, active [V]. Our own crates: rustc lint `unsafe_code = "forbid"` (see `rust-quality.md` section 3).
4. **xtask call.** `cargo geiger --output-format Json --all-features --locked` [V local 0.13.0]. Fast variant: `--forbid-only` scans entry files for the forbid attribute only [V local]. Parse to a per-package `used.unsafe_` sum.
5. **Threshold.** Own crates: zero unsafe outside the one allowed crate (gate via rustc lint). Dependencies: no evidence-based threshold; start report-only and ratchet the total used-unsafe count, and flag any new dependency with non-zero used unsafe for human review.
6. **Tier.** Fast for the rustc lint; scheduled for geiger (it compiles the tree).
7. **Gate** for own code. **Report** for dependencies, because counts do not predict bugs.
8. **Gaming.** Agent moves unsafe into a new helper crate to escape the lint. Counter: the xtask arch check lists which crates may relax `unsafe_code`; a new crate defaults to `forbid`.

### 4.11 Capability use by dependencies (side effects)

1. **Definition.** For each dependency, the set of sensitive APIs it can reach: filesystem, network, process spawn, environment, FFI, unsafe. A per-PR diff shows newly gained capabilities.
2. **Evidence.** Zoghbi et al., "Auditing Rust Crates Effectively", arXiv 2602.06466, 2026. Effect-based auditing needs a median 0.2 percent of lines, compared with whole crates. About 3.5k of the top 10k crates classify as safe [V: arXiv abstract]. A 2025 PriSC workshop abstract gave 13.2 percent, so the number moved between versions [V via search, not reconciled]. Weakness: proc macros can detect the analyzer and behave differently; config-dependent code can hide [V: cackle README].
3. **Tool.** `cargo-acl` (cackle) 0.9.0 on crates.io, v0.9.1 on GitHub (2026-05-07), https://github.com/cackle-rs/cackle, Linux only, sandboxes build scripts with bubblewrap [V]. `cargo-scan` 0.3.0 on crates.io (2026-10-29), GitHub release v0.2.0, https://github.com/PLSysSec/cargo-scan, research tool [V].
4. **xtask call.** Scheduled, Linux CI only: `cargo acl` in non-interactive mode. The exact non-interactive flag and output format are UNVERIFIED. Wrap behind xtask so the tool can be swapped.
5. **Threshold.** No evidence-based threshold. Start report-only; flag any dependency that gains a network or process capability.
6. **Tier.** Scheduled.
7. **Report.** Both tools are young and Linux-bound.
8. **Gaming.** Agent edits `cackle.toml` to grant the API. Counter: human-owned file; budget entry per grant.

### 4.12 Unmaintained dependencies

1. **Definition.** cargo-unmaintained flags a package in three cases [V: README]. Its repo is archived. Or it is missing from its named repo. Or it depends on an incompatible version that is over a year old, and its repo has no commit for a year. Both thresholds are 365 days and configurable. cargo-deny covers only crates that have a RustSec "unmaintained" advisory.
2. **Evidence.** Abandoned packages do not get fixes. Zahan et al. found "Maintained" among the four Scorecard practices most linked to vulnerability counts [V: arXiv 2210.14884 abstract]. Weaknesses: renamed packages false-positive; old pinned versions false-negative [V: README].
3. **Tool.** `cargo-unmaintained` 2.1.0, 2026-08-04, https://github.com/trailofbits/cargo-unmaintained, active [V].
4. **xtask call.** `cargo unmaintained --json` (JSON is experimental) [V]. Exit 0 clean, 1 found, 2 error [V]. Needs network and a GitHub token for the archive check.
5. **Threshold.** No evidence-based threshold. Report count; gate only on direct dependencies (start value).
6. **Tier.** Scheduled.
7. **Report** for transitive, **gate** for direct dependencies added in a PR (run in full tier on PRs that touch `Cargo.toml`).
8. **Gaming.** Agent adds `[workspace.metadata.unmaintained] ignore`. Counter: budget.

### 4.13 Dependency freshness (libyear and versions behind)

1. **Definition.** Libyear: for each dependency, the time between the release of the version in use and the release of the newest version; summed over dependencies. Two dependencies one and three years stale give 4 libyears [V via search: libyear PyPI page excerpt]. Versions behind: count of newer semver-compatible and incompatible releases.
2. **Evidence.** Cox, Bouwers, van Eekelen and Visser, "Measuring Dependency Freshness in Software Systems", ICSE 2015, pp. 109 to 118 [V via search; formula details in the paper not read]. Weakness: stale is not vulnerable; chasing freshness conflicts with the cooldown (4.15).
3. **Tool.** `cargo-outdated` 0.20.0, 2026-11-23, https://github.com/kbknapp/cargo-outdated, active [V]. Flags `--format json`, `--exit-code <N>`, `--workspace`, `--root-deps-only` [V local help; local version not checked]. `cargo-libyear` 0.1.1, 2025-09-13, about 1.9k downloads [V]; flags UNVERIFIED; do not adopt.
4. **xtask call.** `cargo outdated --workspace --root-deps-only --format json`. For libyear, xtask reads publish times from the sparse index field `pubtime`. Cargo's min-publish-age feature uses the same field [V: Cargo config reference implies registry support; field name from RFC 3923 via search]. Fall back to the crates.io API with a generic user agent. Sum the differences.
5. **Threshold.** No evidence-based threshold. Start report-only and ratchet total libyears down.
6. **Tier.** Scheduled.
7. **Report.** Freshness is a trend, not a defect.
8. **Gaming.** Agent bumps everything to latest to improve the number, which defeats the cooldown. Counter: the cooldown blocks too-new versions at resolve time; uv's rule "never update all dependencies" applies [V via `rust-quality.md`].

### 4.14 Dependency count budget

1. **Definition.** Five counts from `cargo metadata` for the shipped binaries' normal-dependency graph: direct dependencies, unique transitive packages, unique publishers, build-time code runners (4.7), and the per-PR delta of each.
2. **Evidence.** Zimmermann et al., "Small World with High Risks: A Study of Security Threats in the npm Ecosystem", USENIX Security 2019. It showed that a few maintainer accounts can reach most packages [UNVERIFIED: from recall, not re-read today]. Weakness: count is a proxy; one bad crate matters more than ten good ones.
3. **Tool.** No single Rust tool computes a budget. `cargo-supply-chain` 0.3.8, 2026-10-15, https://github.com/rust-secure-code/cargo-supply-chain, lists publishers [V version]; its JSON flag is UNVERIFIED. Recommend a small xtask step: parse `cargo metadata --locked --filter-platform <target>`, walk normal edges from workspace members, count, and diff with `quality/deps.lock`.
4. **xtask call.** `cargo xtask deps-budget`. Output JSON with the five counts and the added and removed package names.
5. **Threshold.** No evidence-based threshold. Start value: freeze counts at first milestone; any increase in direct dependencies needs a `deps.lock` update with a one-line reason per crate, reviewed by a human.
6. **Tier.** Fast (metadata is local).
7. **Gate** on increase without a reason line. The number itself is not judged.
8. **Gaming.** Agent vendors code from a crate into the workspace to avoid a new dependency. Counter: duplication check (jscpd, `rust-quality.md` section 9) and license headers; reviewers see a large added file.

### 4.15 Dependency cooldown (minimum publish age)

1. **Definition.** The resolver ignores any version published less than N time ago, unless it is already in `Cargo.lock`. Cargo keys: `registry.global-min-publish-age` (string, default `"0"`), `registries.<name>.min-publish-age`, and `resolver.incompatible-publish-age` (`allow` or `deny`, default `deny`); all marked "Respected as of 1.100+" [V: Cargo config reference]. One-off override: `CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE=allow` [V: Socket blog; env name matches config reference].
2. **Evidence.** Incident data: the August 2026 malicious releases were removed in 86 to 107 minutes [V via search summary of incident reports]. The `faster_log` and `async_println` crates stayed live from 2025-05-25 to 2025-09-24, so a cooldown does not catch slow attacks [V: Rust blog]. Weakness: delays security fixes too; does not apply to `cargo install`, git or path dependencies [V: Socket blog].
3. **Tool.** Cargo itself, 1.100+ [V]. Pinned toolchain is 1.100.1 per `rust-quality.md`.
4. **xtask call.** Config lives in `.cargo/config.toml`. `cargo xtask check-cooldown` does two things. It fails if the configured age is below policy. It then diffs `Cargo.lock` against the base branch, reads `pubtime` for every added or changed registry entry, and fails on any entry younger than the policy. Output JSON lists each new entry with its age.
5. **Threshold.** Start value: `"7 days"`. Socket's example uses 7 days; RFC 3923's example uses 14 days [V via search]. No study fixes a best value. Security fixes get an entry in `quality/cooldown-exceptions.toml` in a human-approved PR.
6. **Tier.** Fast (config check), full (lockfile age check, needs the index).
7. **Gate.** The lockfile age check is the gate. The Cargo setting alone is not enough, because Cargo accepts any version already in `Cargo.lock` [V: config reference].
8. **Gaming.** Agent runs `cargo update` locally with `CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE=allow`, then commits the lockfile; CI with `--locked` would accept it. Counter: the lockfile age check above, which ignores how the lockfile was made. xtask also fails if the override variable appears in any committed file. Exceptions file is human-owned.

### 4.16 Name confusion and typosquatting

1. **Definition.** For each newly added crate name, the minimum edit distance to any crate in a reference set (top N by downloads plus our own crates), after normalizing `-` and `_`. Flag when distance is 1 or 2 and the new crate is not itself in the reference set. Also flag known confusion forms: added or dropped suffix (`-rs`, `-sdk`, `s`), digit swaps (`2` to `1`), and homoglyphs.
2. **Evidence.** Neupane et al., "Beyond Typosquatting: An In-depth Look at Package Confusion", USENIX Security 2023, pp. 3439 to 3456, define 13 confusion categories [V via search: USENIX page]. Real Rust cases: `proc-macro1` for `proc-macro2` (2026), `polymarket-clients-sdk` (2026), `finch-rst` (2025) [V via search]. Weakness: high false-positive rate for short names; ConfuGuard reports 28 percent false positives even after tuning [V via search, arXiv 2502.20528].
3. **Tool.** No Rust CLI. Library: `typomania` 0.2.0, 2026-06-12, https://github.com/rustfoundation/typomania, a Rust port of `typogard` [V]. Its algorithm list is UNVERIFIED. zizmor's `typosquat-uses` covers GitHub Actions only [V].
4. **xtask call.** `cargo xtask check-names`: diff `Cargo.lock` against the base branch, take added names, compute distance against a committed reference list (`quality/popular-crates.txt`, refreshed weekly from the crates.io database dump). Output JSON per flagged name.
5. **Threshold.** No evidence-based threshold. Start value: flag distance 2 or less; require a human approval label to merge a flagged addition.
6. **Tier.** Fast.
7. **Gate** with human override. False positives are cheap to clear; a missed typosquat runs code at build time.
8. **Gaming.** Agent adds the suspicious name to the reference list. Counter: the list is generated by a scheduled job, and xtask rejects manual edits by checking its generator hash header.

### 4.17 Lockfile integrity

1. **Definition.** (a) every CI cargo call uses `--locked`; (b) `Cargo.lock` checksums match the registry; (c) a lockfile diff summary (added, removed, changed versions, changed sources) is attached to the PR.
2. **Evidence.** Lockfiles pin exact versions and checksums so review sees what runs. Weakness: lockfile changes are large and reviewers skim them.
3. **Tool.** Cargo `--locked` [V: standard flag]. Diff: `lockdiff` 2.2.0, 2026-11-12 [V version only]; or an xtask step using the `cargo-lock` crate 11.1.0 (rustsec) [V version].
4. **xtask call.** `cargo xtask lock-diff --base origin/main` writes JSON and a short Markdown table for the PR comment.
5. **Threshold.** Zero CI cargo invocations without `--locked` (xtask greps workflow files). Policy.
6. **Tier.** Fast.
7. **Gate** for `--locked`; **report** for the diff.
8. **Gaming.** Agent calls cargo through a shell script that drops `--locked`. Counter: CI calls only `cargo xtask`, and xtask itself appends `--locked` to every cargo child process.

### 4.18 SBOM (software bill of materials)

1. **Definition.** A machine-readable list of every component in a shipped artifact, with version, license, hash and package URL. Two standards: CycloneDX (OWASP) and SPDX (Linux Foundation; its ISO status is UNVERIFIED today).
2. **Evidence.** Required by many procurement rules; Scorecard has an SBOM check [V: Scorecard checks]. Weakness: SBOMs from different tools disagree, and an SBOM says nothing about malice [V: cargo-auditable README says SBOMs cannot assess supply-chain attacks]. Studies on SBOM accuracy across tools exist; none read today. UNVERIFIED.
3. **Tool.** `cargo-cyclonedx` 0.5.10, 2026-11-06, https://github.com/CycloneDX/cyclonedx-rust-cargo, active [V]. Flags: `--format json|xml`, `--spec-version 1.3|1.4|1.5` (default 1.3), `--describe crate|binaries|all-cargo-targets`, `--target`, `--all-features`, `--license-strict` [V: README]. For SPDX: `cargo-sbom` 0.10.0, last release 2025-06-17, outputs `spdx_json_2_3` and CycloneDX 1.4 to 1.6 [V local help]; slow release cadence. Future: Cargo `-Z sbom` writes a `<artifact>.cargo-sbom.json` precursor; unstable [V: Cargo unstable docs].
4. **xtask call.** Release: `cargo cyclonedx --format json --spec-version 1.5 --describe binaries --target <triple>`. xtask then validates: component count equals the normal-dependency count from 4.14 for that target; every component has a purl and a license. Output: the SBOM file and a check JSON.
5. **Threshold.** SBOM present for every release binary; zero components missing license or purl. Policy.
6. **Tier.** Scheduled (release).
7. **Gate** on release.
8. **Gaming.** Agent edits the SBOM after generation. Counter: SBOM is generated in the release job and attested (4.19), never committed.

### 4.19 Build provenance and artifact attestation (SLSA)

1. **Definition.** SLSA v1.2 is the current spec, with a Build track and a Source track [V: slsa.dev/spec]. Build L1: provenance exists. L2: a hosted platform generates and signs it. L3: runs are isolated from each other and signing keys are out of reach of user build steps [V: build-track basics]. Provenance is a signed statement of what source, builder and inputs produced an artifact.
2. **Evidence.** L1 provenance "is trivial to bypass or forge"; L2 stops post-build tampering; L3 stops tampering during the build [V: SLSA build-track basics]. GitHub states artifact attestations give Build L2, and Build L3 when the build runs in a shared reusable workflow [V: GitHub artifact-attestations concept page]. Weakness: provenance proves where a build ran, not that the source is safe.
3. **Tool.** No Rust tool. CI-only: `actions/attest` v4.2.2 (2026-08-04), https://github.com/actions/attest, active [V]. Verify with `gh attestation verify <file> -R <org>/<repo>` [V: GitHub docs]. `slsa-github-generator` v2.1.0 (2025-02-24) is slower moving [V].
4. **xtask call.** Release job, after build: the attest action runs with `id-token: write`, `attestations: write`, `contents: read` [V]. Then `cargo xtask release-verify` calls `gh attestation verify <file> --repo <org>/<repo> --signer-workflow <path> --format json` for every artifact. Default predicate type is `https://slsa.dev/provenance/v1` [V local `gh attestation verify --help`].
5. **Threshold.** Target Build L3: reusable workflow plus attestation for every artifact. Policy based on the SLSA definitions.
6. **Tier.** Scheduled (release).
7. **Gate** on release.
8. **Gaming.** Agent moves the build out of the reusable workflow, which silently drops to L2. Counter: verification pins the expected signer workflow path with `--signer-workflow` [V local help], so the wrong builder fails.

### 4.20 Reproducible builds

1. **Definition.** Two independent builds from the same source, toolchain and flags produce bit-identical artifacts. Metric: SHA-256 equal or not, per artifact.
2. **Evidence.** Lamb and Zacchiroli, "Reproducible Builds: Increasing the Integrity of Software Supply Chains", IEEE Software 39(2), 2022, pp. 62 to 70: reproducibility lets anyone check that a binary matches its source [V via search: IEEE and arXiv 2104.06020]. Weakness: proves consistency, not correctness; a compromised toolchain reproduces fine.
3. **Tool.** No maintained Rust checker. `cargo-repro` on crates.io is a 0.0.0 placeholder from 2019 [V]. rustc's `--remap-path-prefix` rewrites absolute paths in output [V: rustc CLI docs]. Cargo's `trim-paths` profile option (`"object"` strips paths from binaries) is still unstable [V: Cargo unstable docs].
4. **xtask call.** `cargo xtask repro`. Algorithm in words:
   1. Check out the commit into two directories with different absolute paths.
   2. In each, build the release target with the pinned toolchain and `--locked`.
   3. Add `--remap-path-prefix=<dir>=/build` to `RUSTFLAGS` [V: rustc docs]. Also set `SOURCE_DATE_EPOCH` to the commit time for any tool that reads it; whether rustc or Cargo reads it is UNVERIFIED.
   4. Hash every artifact with SHA-256 and compare.
   5. On mismatch, write both hashes and the first differing byte offset to JSON. A second CI runner image gives a stronger check. `diffoscope` (Python, CI-only) can explain diffs; version UNVERIFIED.
5. **Threshold.** All release artifacts identical across two builds on the same runner image. Policy.
6. **Tier.** Scheduled (nightly and release).
7. **Gate** on release, **report** nightly.
8. **Gaming.** Agent removes non-deterministic parts from the check list. Counter: xtask hashes every file in the release archive, not a chosen list.

### 4.21 Trusted publishing (no long-lived registry tokens)

1. **Definition.** crates.io accepts a short-lived token minted from the CI provider's OIDC identity, so no API token is stored as a secret. Launched July 2025; `pull_request_target` and `workflow_run` triggers were blocked from it in January 2026 [V via search: Rust blog excerpts].
2. **Evidence.** Removes the stolen-token path. Weakness: a compromised workflow can still publish; this is why zizmor (4.23) matters.
3. **Tool.** crates.io plus the `rust-lang/crates-io-auth-action` [UNVERIFIED: action name from search summary]. zizmor has a `use-trusted-publishing` audit [V].
4. **xtask call.** `cargo xtask check-release-config`: fail if any workflow references a `CARGO_REGISTRY_TOKEN` secret.
5. **Threshold.** Zero stored registry tokens. Policy.
6. **Tier.** Fast.
7. **Gate.**
8. **Gaming.** Agent adds a token secret "temporarily". Counter: the grep plus zizmor; secrets are set by humans only.

### 4.22 Secret scanning

1. **Definition.** Count of strings in the working tree and git history that match a credential pattern (provider-specific regex, often with an entropy floor). Shannon entropy here is bits per character of the matched string; gitleaks examples use 3.5 [V: gitleaks README]. Some tools verify matches against the provider's API.
2. **Evidence.** Meli, McNiece and Reaves, "How Bad Can It Git?", NDSS 2019, found leaks in over 100k repos and thousands of new secrets per day. Deleting a secret in a later commit does not remove it from history [V via search: NDSS page]. Basak et al., "A Comparative Study of Software Secrets Reporting by Secret Detection Tools", ESEM 2023, measured the tools. Gitleaks had 46 percent precision and 88 percent recall. TruffleHog had 52 percent recall. GitHub's scanner had 75 percent precision [V: arXiv 2307.00714 abstract]. Weakness: high false positives; regex misses custom formats.
3. **Tool.**
   - `ripsecrets` 0.1.11, 2025-05-27, https://github.com/sirwart/ripsecrets, Rust, `cargo install`, last push 2025-12-15 [V]. Verdict: low-activity maintenance, no release for 18 months. Acceptable for a pre-commit hint only because full tier runs a maintained scanner. Output format and exit code UNVERIFIED.
   - `betterleaks` v1.10.1, 2026-11-12, https://github.com/betterleaks/betterleaks, Go, MIT, active; successor named by gitleaks [V]. CLI compatibility with gitleaks is UNVERIFIED.
   - `gitleaks` v8.30.1, 2026-03-21, https://github.com/gitleaks/gitleaks, Go, feature complete [V]. Commands `git`, `dir`, `stdin`. Flags `-f/--report-format` (json, csv, junit, sarif, template), `-r/--report-path`, `--exit-code` (default 1), `-b/--baseline-path`, `--ignore-gitleaks-allow` [V: README and local 8.30.1 help].
   - `kingfisher` v2.20.0, 2026-11-22, https://github.com/mongodb/kingfisher, Rust, Apache-2.0, 503 rules, live validation, JSON and SARIF output; not on crates.io under that name (see 3.3) [V]. Exit codes undocumented.
   - `trufflehog` v3.100.1, 2026-11-23, https://github.com/trufflesecurity/trufflehog, Go, AGPL-3.0, 700 plus detectors, `--results=verified`, `--fail` exits 183 [V].
   - `noseyparker` is archived [V: GitHub API]. Do not use.
4. **xtask call.** Fast: `ripsecrets --strict-ignore .` on staged files (flag UNVERIFIED). Full (CI-only): `betterleaks git --report-format sarif --report-path target/xtask/secrets.sarif` (flags assumed gitleaks-compatible, UNVERIFIED). Scheduled: `trufflehog git file://. --results=verified --json --fail`, which needs network for verification.
5. **Threshold.** Zero findings outside the baseline. Policy; the precision data means the baseline will be non-empty.
6. **Tier.** Fast (ripsecrets), full (betterleaks over the PR's commits), scheduled (trufflehog verified, full history).
7. **Gate** for fast and full. **Report** plus an urgent issue for verified scheduled findings, since the secret must be rotated, not just removed.
8. **Gaming.** Agent adds `gitleaks:allow`, edits `.gitleaksignore`, or splits a secret across string concatenation. Counter: budget (3.2); `--ignore-gitleaks-allow` in CI [V flag]; Kingfisher or TruffleHog validation catches live keys regardless of format.

### 4.23 GitHub Actions security lint

1. **Definition.** Count of findings by severity from static analysis of workflow files. zizmor ships 42 audits, including `template-injection`, `dangerous-triggers`, `excessive-permissions`, `unpinned-uses`, `impostor-commit`, `cache-poisoning`, `artipacked`, `known-vulnerable-actions`, `typosquat-uses`, `dependabot-cooldown`, `use-trusted-publishing` [V: zizmor audits page].
2. **Evidence.** Koishybayev et al., "Characterizing the Security of GitHub CI Workflows", USENIX Security 2022. They analyzed 447,238 workflows in 213,854 repos against four CI security properties [V via search: USENIX page]. Weakness: static; cannot see repository settings or secrets.
3. **Tool.** `zizmor` 1.33.1, 2026-11-22, https://github.com/zizmorcore/zizmor, Rust, `cargo install zizmor`, active [V]. Local is 1.30.1.
4. **xtask call.** `zizmor --format json --offline .github/` in fast tier. Full tier runs online with a GitHub token, since offline mode disables all online actions [V: usage page]. Which audits need online mode is UNVERIFIED; `known-vulnerable-actions` and `impostor-commit` likely do. Exit codes: 0 clean, 11 to 14 highest finding informational to high, 1 to 3 errors [V: usage page]. SARIF suppresses finding exit codes [V], so request JSON for gating.
5. **Threshold.** Zero findings at `--persona regular`; report `pedantic` findings. Policy.
6. **Tier.** Fast (offline), full (online).
7. **Gate.** Workflows hold the release keys.
8. **Gaming.** Agent adds `# zizmor: ignore[...]` or lowers `--min-severity`. Counter: budget; xtask passes `--no-ignores` [V flag] and compares results with the lock of approved ignores itself.

### 4.24 Workflow syntax and expression lint

1. **Definition.** Count of schema, expression type, and embedded shell script errors in workflow files.
2. **Evidence.** Catches broken workflows before they run; overlaps with zizmor only on security. Weakness: needs shellcheck for script checks.
3. **Tool.** No Rust equivalent. CI-only `actionlint` v1.7.12, 2026-03-30, https://github.com/rhysd/actionlint, Go, last push 2026-07-16 [V]. JSON via `-format '{{json .}}'`; shellcheck and pyflakes integration; `-ignore` regex [V local 1.7.12 help]. Exit code: 1 with findings, 0 clean; findings print as a JSON array with `message`, `filepath`, `line`, `column`, `kind` [V: local run on a broken and a clean workflow].
4. **xtask call.** CI-only: `actionlint -format '{{json .}}'`. Exit 0 and an empty array mean pass.
5. **Threshold.** Zero errors. Policy.
6. **Tier.** Full.
7. **Gate.**
8. **Gaming.** Agent adds `-ignore` patterns. Counter: xtask builds the command; no ignore flags allowed.

### 4.25 Pinned action references

1. **Definition.** Share of `uses:` references pinned to a full 40-character commit SHA, plus a version comment. Docker images pinned by digest.
2. **Evidence.** Tags are mutable; a moved tag runs new code. Scorecard's Pinned-Dependencies check measures this [V: Scorecard checks]. Weakness: SHA pins go stale, so pair with Dependabot or Renovate using a cooldown (zizmor `dependabot-cooldown` [V]).
3. **Tool.** zizmor `unpinned-uses`, `unpinned-images`, `ref-version-mismatch`, `stale-action-refs` [V]. Auto-pinning: `pinact` v5.0.2 (https://github.com/suzuki-shunsuke/pinact, Go) or `frizbee` v0.1.12 (https://github.com/stacklok/frizbee, Go) [V versions]. Both CI-only; optional.
4. **xtask call.** Covered by 4.23. xtask adds a check that every `uses:` line matches `@[0-9a-f]{40}`.
5. **Threshold.** 100 percent pinned. Policy, matching uv, jj, ruff, zed and monty [V via `rust-quality.md`].
6. **Tier.** Fast.
7. **Gate.**
8. **Gaming.** Agent pins to a SHA from a fork (impostor commit). Counter: zizmor `impostor-commit` online audit in full tier [V].

### 4.26 OpenSSF Scorecard

1. **Definition.** 20 checks, each scored 0 to 10. Aggregate is a weighted average: Critical 10, High 7.5, Medium 5, Low 2.5 [V: Scorecard README, Scoring section]. Critical checks: Dangerous-Workflow, Webhooks [V: checks.md].
2. **Evidence.** Zahan et al. (arXiv 2210.14884) ranked four practices as most important for vulnerability counts: Maintained, Code-Review, Branch-Protection and Security-Policy. Their models explained only 9 to 12 percent of variance. Reported vulnerabilities rose with the aggregate score [V: abstract]. The docs say Signed-Releases checks only filenames and Dependency-Update-Tool only checks that the tool is enabled [V: checks.md]. So the aggregate is a weak predictor.
3. **Tool.** `scorecard` v5.7.0, 2026-11-19, https://github.com/ossf/scorecard, Go, active; `scorecard-action` v2.6.0 [V]. Output `--format=json` [V: README].
4. **xtask call.** CI-only scheduled: `scorecard --repo=<url> --format=json`, needs a GitHub token. Store per-check scores.
5. **Threshold.** No evidence-based threshold for the aggregate. Start report-only. Gate-worthy sub-checks are already covered directly: 4.23 (Dangerous-Workflow, Token-Permissions), 4.25 (Pinned-Dependencies).
6. **Tier.** Scheduled (weekly).
7. **Report.** Evidence does not support gating on the aggregate.
8. **Gaming.** Adding filename-only artifacts (a `.sig` file) raises Signed-Releases. Counter: we gate on 4.19 verification instead of the Scorecard number.

### 4.27 SAST for Rust (static application security testing)

1. **Definition.** Count of findings from pattern or dataflow rules that target security bugs: injection into `Command`, path traversal, weak crypto, TLS verification turned off, deserialization of untrusted data.
2. **Evidence.** Lipp et al., "An Empirical Study on the Effectiveness of Static C Code Analyzers for Vulnerability Detection", ISSTA 2022. It found that single tools miss most real vulnerabilities [UNVERIFIED: from recall, about C, not Rust]. No Rust-specific SAST benchmark found. Weakness: low recall; rules are only as good as their authors.
3. **Tool.**
   - Primary: clippy with `disallowed_methods` for dangerous APIs (see `rust-quality.md` section 4), plus `dylint` 6.4.0 (2026-11-10, https://github.com/trailofbits/dylint, active) for custom lints written in Rust [V version].
   - CI-only second opinion: Semgrep v1.187.0 (2026-11-24, https://github.com/semgrep/semgrep) lists Rust as generally available with cross-function dataflow and 40 plus Pro rules [V: Semgrep supported-languages page]. Opengrep v2.1.0 (2026-11-25, https://github.com/opengrep/opengrep) is an open fork [V version]. Rule licensing terms UNVERIFIED.
   - CodeQL: whether it supports Rust today is UNVERIFIED (spike 13).
4. **xtask call.** clippy JSON via `--message-format=json`. CI-only: `opengrep scan --config quality/semgrep/ --sarif` (flags UNVERIFIED).
5. **Threshold.** Clippy security lints: zero (gate). Semgrep or Opengrep: no evidence-based threshold; start report-only with our own rules, and promote a rule to gate after 4 weeks with zero false positives (start value).
6. **Tier.** Fast (clippy), full (Opengrep).
7. **Gate** for clippy, **report** for pattern tools until rules are proven.
8. **Gaming.** Agent wraps the banned call in a helper in an allowed crate. Counter: `disallowed_methods` applies workspace-wide; only the adapter crate holds an `#[expect]`, and those count against the budget.

### 4.28 Panic paths

1. **Definition.** Count of panic sites in non-test code: `unwrap`, `expect`, `panic!`, `todo!`, `unimplemented!`, `unreachable!`, slice indexing, and integer division. A clippy restriction lint detects each one [V lint groups via `rust-quality.md` section 2.4]. Add the count of `#[expect]` attributes that suppress them.
2. **Evidence.** Cloudflare's outage of 2025-11-18: an oversized feature file exceeded a 200-feature limit, and the Rust proxy panicked with "called `Result::unwrap()` on an `Err` value" [V: Cloudflare postmortem]. Weakness: lints see syntax, not reachability; panics inside dependencies remain.
3. **Tool.** clippy lints `unwrap_used`, `expect_used`, `panic`, `indexing_slicing`, `panic_in_result_fn` (see `rust-quality.md` section 3). For critical functions, use `no-panic` (https://github.com/dtolnay/no-panic, latest tag 0.1.37, repo active 2026-11-16). It fails the link when the compiler cannot prove a function never panics [V: GitHub API; mechanism from recall, UNVERIFIED in docs today]. No maintained whole-program panic-reachability tool found; `rustig` was last pushed 2021 [V].
4. **xtask call.** Clippy as in the code standard. `cargo xtask panic-budget` counts `#[expect(clippy::unwrap_used` and siblings outside `#[cfg(test)]` with `syn`, writes JSON per crate.
5. **Threshold.** Zero unsuppressed panic sites in non-test code (gate). Suppressions: ratchet down from the count at first milestone. Policy.
6. **Tier.** Fast.
7. **Gate.**
8. **Gaming.** Agent replaces `unwrap()` with `unwrap_or_default()`, which hides the error instead of handling it. Counter: review rule plus a dylint lint for `unwrap_or_default` on `Result` in core crates (spike); mutation testing exposes untested error branches.

### 4.29 Integer overflow and lossy casts

1. **Definition.** (a) whether release builds trap on overflow; (b) count of unchecked arithmetic and `as` casts in crates that handle untrusted sizes or counts.
2. **Evidence.** Cargo's `overflow-checks` default is `true` for dev and test, `false` for release and bench [V: Cargo profiles reference]. So release builds wrap silently by default. Dietz et al., "Understanding Integer Overflow in C/C++", ICSE 2012, found overflow widespread in real code [UNVERIFIED: from recall]. Weakness: checks cost some speed; lints are noisy.
3. **Tool.** Cargo profile setting; clippy `arithmetic_side_effects`, `as_conversions`, `cast_possible_truncation`, `cast_sign_loss` [V names via `rust-quality.md`]. Kani 0.68.0 proves absence of overflow in small functions [V via `rust-quality.md`].
4. **xtask call.** `cargo xtask check-profiles` parses `Cargo.toml` and fails unless `[profile.release] overflow-checks = true`. Clippy as usual.
5. **Threshold.** `overflow-checks = true` in release (gate). Lints at `deny` in parser and protocol crates, `warn` elsewhere. Policy.
6. **Tier.** Fast.
7. **Gate.**
8. **Gaming.** Agent switches to `wrapping_add` everywhere to silence the lint. Counter: `wrapping_*` and `saturating_*` calls count toward a reviewed budget in protocol crates (xtask grep); prefer `checked_*` returning an error.

### 4.30 Threat-model review as a gated artifact

1. **Definition.** Threat modeling is "analyzing representations of a system to highlight concerns about security and privacy characteristics" [V: Threat Modeling Manifesto]. It asks four questions. What are we working on? What can go wrong? What are we going to do about it? Did we do a good enough job? The measure: whether each trust boundary in the code has a current entry in `THREATS.md`.
2. **Evidence.** Shostack, "Threat Modeling: Designing for Security", Wiley 2014, is the standard text [UNVERIFIED: from recall]. No study ties a threat-model file to fewer bugs. Weakness: a file can be updated without thought.
3. **Tool.** None exists. Small xtask step.
4. **xtask call.** `cargo xtask check-threats`. Algorithm: `quality/trust-boundaries.toml` maps crates and modules to threat ids (for example the gateway listener, credential store, sandbox, MCP transport). If a PR changes files in a mapped path and `THREATS.md` has no change to a matching id section, fail. Each threat entry carries id, asset, attacker, STRIDE category, mitigation, test or check that enforces it, and last review date. STRIDE is Microsoft's threat list: spoofing, tampering, repudiation, information disclosure, denial of service, elevation of privilege. The xtask also fails if any entry's review date is older than 180 days (start value) or if a named enforcing test does not exist.
5. **Threshold.** No evidence-based threshold. Start values: every trust-boundary change touches the file; review date under 180 days.
6. **Tier.** Full.
7. **Gate.** It forces the conversation; humans judge the content.
8. **Gaming.** Agent bumps the review date or adds filler text. Counter: `THREATS.md` is human-owned; the mapped "enforcing test" must exist and pass, which ties claims to code.

## 5. Beyond the obvious list: ideas from other ecosystems

The "where it comes from" column is from recall and is UNVERIFIED. The "Rust status" column is verified where marked.

| Idea | Where it comes from | Rust status | Worth building? |
|---|---|---|---|
| Release cooldown | pnpm, uv, Renovate, Dependabot | Native in Cargo 1.100 [V] | Adopt now (4.15) |
| Block install scripts by default | npm `--ignore-scripts`, pnpm build allow list | cargo-deny `allow-build-scripts` [V] | Adopt now (4.7) |
| Reachability-filtered advisories | Go vulnerability tooling | osv-scanner `--call-analysis=rust` [V] | Report now; spike accuracy |
| Capability diff per dependency bump | Socket alerts (network access added, install script added) | cackle, cargo-scan exist, no PR diff mode found | Yes: xtask that diffs cargo-scan effect sets between lockfile versions. Medium effort |
| Publisher change alert | Socket "new maintainer" alerts | `cargo-supply-chain` lists publishers [V version] | Yes, cheap: diff publisher sets per PR. Note: the August 2026 attack used the existing owner account, so this alone would miss it |
| Build-script sandbox | Bazel and Nix hermetic builds | cackle uses bubblewrap, Linux only [V] | Spike on CI Linux runners only |
| Reproducible build check | Debian reproducible builds | No Rust checker [V] | Yes: xtask in 4.20 |
| Lockfile-to-time pin | uv `exclude-newer` | Cargo unstable `--publish-time` on `generate-lockfile` [V] | Track; cooldown covers most of it |
| Dependency diff review | Mozilla vet diff, `go mod` review | `cargo vet diff` [V] | Yes, part of 4.8 |
| Signed commits and tags | Git and Sigstore gitsign | Not Rust-specific | Policy in git standard, not a metric |
| Suppression budget | No single source; seen piecemeal in codex reason rules | None | Yes: 3.2, highest value for agents |

## 6. Sources

Primary sources read today:

- cargo-deny docs: https://embarkstudios.github.io/cargo-deny/checks/advisories/cfg.html, `.../bans/cfg.html`, `.../sources/cfg.html`, `.../licenses/cfg.html`, `.../cli/check.html`
- cargo-vet book: https://mozilla.github.io/cargo-vet/, `built-in-criteria.html`, `commands.html`
- https://github.com/rust-secure-code/cargo-auditable
- https://github.com/geiger-rs/cargo-geiger (README and `cargo-geiger-serde/src/report.rs`)
- https://github.com/CycloneDX/cyclonedx-rust-cargo (`cargo-cyclonedx/README.md`)
- https://google.github.io/osv-scanner/supported-languages-and-lockfiles/ and `/output/`
- https://github.com/ossf/scorecard (`README.md` Scoring, `docs/checks.md`)
- https://slsa.dev/spec/ and https://slsa.dev/spec/v1.2/build-track-basics
- https://docs.github.com/en/actions/concepts/security/artifact-attestations and the use-artifact-attestations how-to
- https://docs.zizmor.sh/audits/ and https://docs.zizmor.sh/usage/
- https://github.com/gitleaks/gitleaks, https://github.com/trufflesecurity/trufflehog, https://github.com/mongodb/kingfisher, https://github.com/cackle-rs/cackle, https://github.com/trailofbits/cargo-unmaintained, https://github.com/rustfoundation/typomania
- https://docs.semgrep.dev/supported-languages
- https://doc.rust-lang.org/cargo/reference/unstable.html, `.../config.html`, `.../profiles.html`; https://doc.rust-lang.org/rustc/command-line-arguments.html
- https://blog.cloudflare.com/18-november-2025-outage/
- https://research.jfrog.com/post/arrayref-proc-macro1-crates-io/
- https://socket.dev/blog/rust-cargo-cooldowns
- https://www.threatmodelingmanifesto.org/
- arXiv abstracts: 2210.14884 (Zahan et al.), 2307.00714 (Basak et al.), 2007.00752 (Evans et al.), 2602.06466 (Zoghbi et al.)
- crates.io API and GitHub releases API for every version and date in this note
- Local `--help`: cargo-deny 0.20.2, cargo-audit 0.22.1, cargo-geiger 0.13.0, actionlint 1.7.12, cargo-outdated, cargo-sbom 0.10.0

Confirmed through search results only (title, venue, headline numbers): Ladisa et al. S&P 2023; Meli et al. NDSS 2019; Koishybayev et al. USENIX Security 2022; Neupane et al. USENIX Security 2023; Cox et al. ICSE 2015; Lamb and Zacchiroli IEEE Software 2022; Rust blog posts on trusted publishing (2025-07-11, 2026-01-21) and malicious crates (2025-09-24, 2026-02-13); RFC 3923.
## 7. Summary table

| # | Measure | Aspect | Tool | Version | Tier | Gate or report | Threshold | Verified |
|---|---|---|---|---|---|---|---|---|
| 4.1 | Dependency advisories | vulnerability | cargo-deny | 0.22.2 | fast, full | gate | 0 unignored; unmaintained, unsound all; yanked deny | partly |
| 4.2 | Binary advisories | vulnerability | cargo-auditable + cargo-audit | 0.7.8 / 0.23.0 | scheduled | gate on release | 0; `.dep-v0` present | yes |
| 4.3 | Reachable advisories | vulnerability | osv-scanner (Go, CI-only) | 2.7.1 | scheduled | report | none; ratchet | partly |
| 4.4 | License policy | legal | cargo-deny | 0.22.2 | fast | gate | 0; confidence 0.93 | yes |
| 4.5 | Bans, duplicates, wildcards | dependency hygiene | cargo-deny | 0.22.2 | fast | gate | 0 bans, 0 wildcards, duplicates frozen | yes |
| 4.6 | Source policy | provenance | cargo-deny | 0.22.2 | fast | gate | unknown registry and git deny | yes |
| 4.7 | Build scripts and proc macros | compile-time code | cargo-deny + xtask | 0.22.2 | fast | gate | 0 unlisted | yes |
| 4.8 | Audit coverage | review | cargo-vet | 0.10.3 (GH 0.10.4) | full | report, then gate | exemptions only fall | partly (exit code) |
| 4.9 | Web-of-trust reviews | review | cargo-crev | 0.27.1 | none | not used | n/a | yes |
| 4.10 | Unsafe counts | memory safety | rustc lint + cargo-geiger | 0.14.0 | fast, scheduled | gate own, report deps | 0 own; ratchet deps | partly |
| 4.11 | Capability use | side effects | cargo-acl, cargo-scan | 0.9.0, 0.3.0 | scheduled | report | none; ratchet | partly |
| 4.12 | Unmaintained deps | maintenance | cargo-unmaintained | 2.1.0 | scheduled, full | report; gate on new direct | 365 days | yes |
| 4.13 | Freshness (libyear) | maintenance | cargo-outdated + xtask | 0.20.0 | scheduled | report | none; ratchet | partly |
| 4.14 | Dependency count budget | attack surface | xtask over cargo metadata | n/a | fast | gate on unexplained increase | frozen at milestone | partly |
| 4.15 | Cooldown | malware window | Cargo + xtask lockfile age check | 1.100+ | fast, full | gate | 7 days for new lockfile entries | partly |
| 4.16 | Name confusion | typosquatting | xtask (+ typomania lib) | 0.2.0 | fast | gate with override | edit distance 2 or less | partly |
| 4.17 | Lockfile integrity | reproducibility | Cargo `--locked` + xtask | n/a | fast | gate | 0 calls without `--locked` | yes |
| 4.18 | SBOM | inventory | cargo-cyclonedx | 0.5.10 | scheduled | gate on release | present, complete | partly |
| 4.19 | Provenance | build integrity | actions/attest (CI-only) | 4.2.2 | scheduled | gate on release | SLSA Build L3 | yes |
| 4.20 | Reproducible build | build integrity | xtask | n/a | scheduled | gate on release | identical hashes | partly |
| 4.21 | Trusted publishing | credential exposure | crates.io + xtask | n/a | fast | gate | 0 stored tokens | partly |
| 4.22 | Secret scanning | credential exposure | ripsecrets; betterleaks (CI-only); trufflehog (scheduled) | 0.1.11; 1.10.1; 3.100.1 | fast, full, scheduled | gate | 0 outside baseline | partly (flags) |
| 4.23 | Actions security lint | CI integrity | zizmor | 1.33.1 | fast, full | gate | 0 at regular persona | partly |
| 4.24 | Actions syntax lint | CI correctness | actionlint (CI-only) | 1.7.12 | full | gate | 0 | yes |
| 4.25 | Pinned actions | CI integrity | zizmor + xtask | 1.33.1 | fast | gate | 100 percent SHA | yes |
| 4.26 | OpenSSF Scorecard | project hygiene | scorecard (CI-only) | 5.7.0 | scheduled | report | none | yes |
| 4.27 | SAST | code security | clippy + dylint; opengrep (CI-only) | 6.4.0; 2.1.0 | fast, full | gate clippy, report opengrep | 0 clippy | partly |
| 4.28 | Panic paths | availability | clippy + xtask; no-panic | 0.1.37 | fast | gate | 0 unsuppressed; ratchet expects | partly |
| 4.29 | Integer overflow | correctness | Cargo profile + clippy | n/a | fast | gate | `overflow-checks = true` | partly |
| 4.30 | Threat-model currency | design review | xtask | n/a | full | gate | change touches file; 180 days | partly |
| 3.2 | Suppression budget | anti-gaming | xtask | n/a | full | gate | count may only fall | partly |

"yes" means every tool, version, flag and number in the measure text was confirmed today. "partly" means the tool and version are verified but at least one flag, exit code or number is UNVERIFIED in the measure text.

## 8. Open spikes

1. Run `cargo vet check` against a failing fixture and record its exit status and JSON shape.
2. Measure osv-scanner `--call-analysis=rust` accuracy on a crate with a known uncalled advisory. Run it in a throwaway CI job, since it runs build scripts.
3. Confirm betterleaks flags and exit codes, and whether its config reads `.gitleaks.toml`.
4. Confirm ripsecrets output format and exit code; decide between ripsecrets and a Kingfisher binary for the fast tier.
5. Confirm cargo-deny JSON stream layout (stdout or stderr) on 0.22.2.
6. Find the cackle non-interactive CI flag and output format; test on a Linux runner.
7. Confirm the cargo-vet auditor field name and the cargo-audit config file name for the suppression counter.
8. Build the reproducible-build xtask on a hello-world binary; measure whether `--remap-path-prefix` alone is enough on stable 1.100.1, without `trim-paths`.
9. Confirm the crates.io sparse index `pubtime` field name and coverage for old versions; needed by 4.13 and 4.15.
10. Read `typomania` source to list its algorithms; decide whether to depend on it or write 40 lines of edit distance.
11. Write a dylint lint for `unwrap_or_default` on `Result` in core crates; measure false positives.
12. Re-read Zimmermann 2019, Xu (Rust CVEs), Lipp 2022, Dietz 2012 and Shostack 2014 to replace the UNVERIFIED citations with checked numbers.
13. Check whether CodeQL supports Rust and whether it adds findings beyond clippy and Opengrep.

