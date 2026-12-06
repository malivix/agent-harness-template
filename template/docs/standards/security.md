# Security and dependencies

Status: **Decided**
Owner: the owner
Date: 2026-12-05

Scope: the project's attack surface and supply chain. Only the owner changes a rule. Numbers: [quality-measures.md section 3.7](quality-measures.md#37-supply-chain-and-security). Background research: [quality-security.md](../research/background/quality-security.md). Panics, unsafe code and allowlist rows: the pack supplement for `code.md`, and [CODE-40](code.md#code-40-a-dependency-needs-a-row). Each pack supplement names the tools and files that enforce these rules for its language.

## 1. Threat model and trust boundaries

`THREATS.md` at the root holds one entry per threat: a stable `id` such as `T-05`, the asset, the attacker, the STRIDE class, the mitigation, the enforcing test and the last review date. Seed entries come from the architecture's threat section ([architecture.md](../architecture/architecture.md)). `harness/trust-boundaries.toml` maps path globs to threat IDs.

### SEC-01 Each trust boundary has a threat entry

- Rule: Every trust-boundary path maps to a `THREATS.md` entry with all seven fields. A change in a mapped path updates its entry in the same pull request.
- Checked by: `review`.

## 2. Untrusted text

Outside text is any text the project did not write: tool output, server errors and responses, URLs from outside, project config files, environment values, file contents, network requests.

### SEC-02 Outside text never becomes a command

- Rule: Outside text stays data in a distinct untrusted type from the edge. It never chooses a command, argv entry, write path, fetched URL or policy outcome. Child processes start from an argv array, never a shell. Terminal control sequences are stripped before a terminal; text is escaped before generated code. Variable expansion in project config happens only after the user consents to run that project.
- Checked by: `review`.

## 3. Secrets

### SEC-03 Secrets never reach logs, errors, argv or the repo

- Rule: The parent resolves a secret and passes a minimal environment. A secret appears only in its redacting type, which prints a fixed mask in every debug and display form, and in its intended store or child environment. Never in a log, error, trace, argv list or committed file. A canary test sends a fake secret through config, environment and a tool call, then searches logs, traces and error output ([QM-72](quality-measures.md#37-supply-chain-and-security)).
- Checked by: `review`.

Rotate a leaked secret at its provider first; git history keeps it.

## 4. Dependencies

The lockfile is committed, and every build and test command uses the locked set, except the narrow update forms of SEC-05 that the pack supplement names. The pack's deny policy holds the advisory, licence ([LIC-03](licensing.md#lic-03-every-dependency-licence-is-on-the-allow-list)), ban and source policy, with no source outside the pack's registry ([QM-61](quality-measures.md#37-supply-chain-and-security)). The `deps-policy` step runs licences, bans and sources. A scheduled `audit` run checks advisories with a fresh database and opens an issue for a new one on the default branch ([QM-64](quality-measures.md#37-supply-chain-and-security)).

### 4.1 The allowlist row

`harness/allowlist.toml` has one row per direct dependency in any manifest, with no version, and a `build_time` list of every locked package with build-time code (a build or install script, a code generator, a compiler plugin). The file's header comment documents the keys: `name`, `tier`, `used_by`, `why`, `licence`, `build_script`, `proc_macro`, and the optional `responsible` and `unsafe`.

### SEC-05 Every dependency passes the deny policy

- Rule: Every locked package comes from the pack's registry and passes the advisory, licence, ban and source policy. Each direct dependency has an allowlist row matching the package manager's metadata. The lockfile changes only by the narrow update forms the pack supplement lists: one package at an exact version, or an edge to a package that already has a row and is already locked. A package not yet in the lockfile is a new dependency and needs the owner's yes first (T3, [autonomy tiers](agent-conduct.md#autonomy-tiers)).
- Checked by: `pack:deps-policy`, `review`.

## 5. Cooldown

The pack's package manager config sets a minimum publish age per [QM-63](quality-measures.md#37-supply-chain-and-security). Versions already locked skip the wait.

### SEC-06 A new version waits out the cooldown

- Rule: No package version enters the lockfile before its cooldown ends, unless an SEC-08 exception names it. No committed file sets the package manager's override that skips the cooldown.
- Checked by: `review`.

## 6. Build-time code

### SEC-07 Build-time code needs an allowlist flag

- Rule: A package with build-time code is in the allowlist `build_time` list and in the deny policy's build-script allow list where the tool has one. A direct dependency also sets the matching row flag. A bypass entry is an SEC-08 exception.
- Checked by: `pack:deps-policy`, `review`.

## 7. Arithmetic and panics

Language-specific; see the pack supplement.

## 8. Escape hatches in supply-chain config

Each pack supplement lists its tools' hatches (ignore lists, skips, bypasses, exemptions, licence exceptions, extra sources). These apply to every pack:

| Tool | Hatch |
| --- | --- |
| Secret scanner | its allowlist of known findings |
| Workflow linter (such as zizmor) | an inline ignore, config ignores, a lower persona or severity |

Hatch files are [protected](harness.md#8-protected-files). Agents propose entries; only the owner merges them. A missing field or a past expiry fails. "Not reachable" alone never justifies an advisory ignore. A tree skip has a depth.

### SEC-08 Every supply-chain exception has id, reason, owner and expiry

- Rule: Every ignore, skip, bypass, exemption and allowlisted finding carries an ID, a reason, an owner and an expiry date. The count never rises without the owner's approval.
- Checked by: `review`.

## 9. Workflows and publishing

CI layout: [harness.md section 12](harness.md#12-ci-layout).

### SEC-09 Workflows are pinned, least-privilege and token-free

- Rule: Every action is pinned by full commit SHA with a version comment, and every image by digest. Default permissions are none; only the release job gets `id-token: write` and `attestations: write`. No workflow runs fork code under `pull_request_target` or `workflow_run`, or holds a long-lived registry token; publishing uses the registry's trusted publishing.
- Checked by: `review`.

## 10. Tools as supply chain

### SEC-10 Tools are supply chain too

- Rule: Every outside tool has an exact version, a source repository URL and, for a binary, a SHA-256 in `harness/tools.toml`. The install refuses a mismatched source or hash. A tool outside the pack's own ecosystem runs in CI only. A tool that also has a same-named registry package installs as a pinned binary, never by its registry name.
- Checked by: `review`.

## 11. Releases

### SEC-11 Releases are auditable and reproducible

- Rule: Every release artifact embeds or ships its dependency list (such as `cargo auditable` in the rust pack), ships with a CycloneDX SBOM and a verifying attestation, and builds to identical bytes twice.
- Checked by: `review`.

## 12. Reporting a vulnerability

### SEC-13 SECURITY.md says how to report a flaw

- Rule: [`SECURITY.md`](../../SECURITY.md) at the root gives a private contact (`harness/project.toml` `[owner] contact`, the forge's private vulnerability reporting first), the scope (the project's binaries, libraries and release files, not upstream services it calls) and what happens after a report. It promises no response time until the owner sets one.
- Checked by: `review`.

## Rules in language packs

| ID | Pack |
| --- | --- |
| SEC-04 | rust (`packs/rust/standards/security.md`) |
| SEC-12 | rust (`packs/rust/standards/security.md`) |
