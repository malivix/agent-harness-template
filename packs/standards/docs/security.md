# Security and dependencies

Status: **Decided**
Owner: the owner
Date: 2026-12-05

This standard covers the project's attack surface and supply chain. Only the owner changes a rule. See [quality-measures.md section 3.7](quality-measures.md#37-supply-chain-and-security) for limits. See the research index (`docs/research/README.md`, docs pack) for the source notes. For panics, unsafe code and allowlist rows, see the pack supplement for `code.md` and [CODE-40](code.md#code-40-a-dependency-needs-a-row). Each pack supplement names the tools and files that enforce these rules for its language.

## 1. Threat model and trust boundaries

`THREATS.md` at the root has one entry for each threat. Each entry has a stable `id` such as `T-05`, the asset, the attacker and the STRIDE class. It also gives the mitigation, the enforcing test and the last review date. The initial entries come from the threat section of `docs/architecture/architecture.md` (docs pack). `harness/trust-boundaries.toml` maps path globs to threat IDs.

### SEC-01 Each trust boundary has a threat entry

- Rule: Every trust-boundary path maps to a `THREATS.md` entry with all seven fields. A change in a mapped path updates its entry in the same pull request.
- Checked by: `review`.

## 2. Untrusted text

Outside text is any text that the project did not write. Examples include tool output, server errors and responses, external URLs, project config files, environment values, file contents and network requests.

### SEC-02 Outside text never becomes a command

- Rule: Give outside text a distinct untrusted type at the boundary. Keep it as data. It must never select a command, argv entry, write path, URL to fetch or policy outcome.
- Checked by: `review`.

Start child processes with an argv array. Never start a child process with a shell.

Remove terminal control sequences before text reaches a terminal. Escape text before you put it in generated code. Expand variables in project config only after the user agrees to run that project.

## 3. Secrets

### SEC-03 Secrets never reach logs, errors, argv or the repo

- Rule: The parent resolves a secret and passes a minimal environment. A secret can appear only in its redacting type, its intended store or its intended child environment. The type prints a fixed mask in every debug and display form.
- Checked by: `review`.

Never put secrets in logs, errors, traces, argv lists or committed files.

A canary test sends a fake secret through config, the environment and a tool call. It then searches logs, traces and error output for that secret ([QM-72](quality-measures.md#37-supply-chain-and-security)).

First rotate a leaked secret at its provider. Git history retains the secret.

## 4. Dependencies

Commit the lockfile. Use the locked set for every build and test command. The only exceptions are the SEC-05 update forms in the pack supplement. The pack's deny policy covers advisories, licences ([LIC-03](licensing.md#lic-03-every-dependency-licence-is-on-the-allow-list)), bans and sources. It permits sources only from the pack's registry ([QM-61](quality-measures.md#37-supply-chain-and-security)). The `deps-policy` step checks licences, bans and sources. A scheduled `audit` checks advisories with a fresh database. On the default branch, CI reports a new advisory in the failed run and opens an issue when enabled ([QM-64](quality-measures.md#37-supply-chain-and-security)).

### 4.1 The allowlist row

`harness/allowlist.toml` has one row for each direct dependency in any manifest. The row omits the version. The `build_time` list includes every locked package with build-time code. Examples include build or install scripts, code generators and compiler plugins. The file's header comment describes `name`, `tier`, `used_by`, `why`, `licence`, `build_script` and `proc_macro`. It also describes the optional keys `responsible` and `unsafe`.

### SEC-05 Every dependency passes the deny policy

- Rule: Every locked package comes from the pack's registry and passes the advisory, licence, ban and source policy. Each direct dependency has an allowlist row that matches the package manager's metadata.
- Checked by: `pack:deps-policy`, `review`.

Change the lockfile only with the update forms in the pack supplement. You can update one package to an exact version. You can also add an edge to a locked package that already has an allowlist row.

A package outside the lockfile is a new dependency. Get the owner's approval first (T3, [autonomy tiers](agent-conduct.md#autonomy-tiers)).

## 5. Cooldown

The pack's package manager config sets a minimum publish age per [QM-63](quality-measures.md#37-supply-chain-and-security). Versions already locked skip the wait.

### SEC-06 A new version waits out the cooldown

- Rule: No package version enters the lockfile before its cooldown ends, unless an SEC-08 exception names it. No committed file sets the package manager's override that skips the cooldown.
- Checked by: `review`.

## 6. Build-time code

### SEC-07 Build-time code needs an allowlist flag

- Rule: Include each package with build-time code in the allowlist `build_time` list. If the tool has a build-script allow list in its deny policy, include the package there too. For a direct dependency, also set the matching row flag.
- Checked by: `pack:deps-policy`, `review`.

A bypass entry is an SEC-08 exception.

## 7. Arithmetic and panics

See the pack supplement for the rules for each language.

## 8. Escape hatches in supply-chain config

Each pack supplement lists the escape hatches for its tools. Examples include ignore lists, skips, bypasses, exemptions, licence exceptions and extra sources. The following table applies to every pack.

| Tool | Hatch |
| --- | --- |
| Secret scanner | its allowlist of known findings |
| Workflow linter (such as zizmor) | an inline ignore, config ignores, a lower persona or severity |

Hatch files are [protected](harness.md#8-protected-files). Agents propose entries. Only the owner merges them. A missing field or an expiry date in the past fails the check. "Not reachable" alone never justifies an advisory ignore. Each tree skip specifies a depth.

### SEC-08 Every supply-chain exception has id, reason, owner and expiry

- Rule: Every ignore, skip, bypass, exemption and allowlisted finding carries an ID, a reason, an owner and an expiry date. The count never rises without the owner's approval.
- Checked by: `review`.

## 9. Workflows and publishing

See [harness.md section 12](harness.md#12-ci-layout) for the CI layout.

### SEC-09 Workflows are pinned, least-privilege and token-free

- Rule: Pin every action by full commit SHA. Include a version comment. Pin every image by digest.
- Checked by: `review`.

Grant no permissions by default. Only the release job gets `id-token: write` and `attestations: write`. Never run fork code under `pull_request_target` or `workflow_run`. A workflow must never hold a long-lived registry token. Use the registry's trusted publishing.

## 10. Tools as supply chain

### SEC-10 Tools are supply chain too

- Rule: Every outside tool has an exact version, a source repository URL and, for a binary, a SHA-256 in `harness/tools.toml`. The install refuses a mismatched source or hash.
- Checked by: `review`.

A tool outside the pack's own ecosystem runs in CI only. A tool that also has a same-named registry package installs as a pinned binary, never by its registry name.

## 11. Releases

### SEC-11 Releases are auditable and reproducible

- Rule: Each release artifact embeds or ships its dependency list (for example, with `cargo auditable` in the rust pack). Ship a CycloneDX SBOM and a verifying attestation with each artifact. Two builds must produce identical bytes.
- Checked by: `review`.

## 12. Reporting a vulnerability

### SEC-13 SECURITY.md says how to report a flaw

- Rule: The root `SECURITY.md` (docs pack) gives a private contact (`harness/project.toml` `[owner] contact`). List the forge's private vulnerability reporting option first. Give the scope and explain what happens after a report.
- Checked by: `review`.

The scope includes the project's binaries, libraries and release files. It excludes upstream services that the project calls. Do not promise a response time until the owner sets one.

## Rules in language packs

| ID | Pack |
| --- | --- |
| SEC-04 | rust (`packs/rust/standards/security.md`) |
| SEC-12 | rust (`packs/rust/standards/security.md`) |
