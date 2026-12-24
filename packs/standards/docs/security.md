# Security and dependencies

Status: **Decided**
Owner: the owner
Date: 2026-12-05

[Section 3.7](quality-measures.md#37-supply-chain-and-security) of the measures holds the limits. The pack supplement names the tools and files for its language.

## 1. Threats

### SEC-01 Each trust boundary has a threat entry

- Rule: `harness/trust-boundaries.toml` maps every trust-boundary path to an entry in the root `THREATS.md`. A change in a mapped path updates its entry in the same pull request.

An entry has an `id` such as `T-05`, the asset, attacker, STRIDE class, mitigation, enforcing test and last review date.

## 2. Untrusted text

### SEC-02 Outside text never becomes a command

- Rule: Give text that the project did not write a distinct untrusted type at the boundary. It never selects a command, argv entry, write path, URL to fetch or policy outcome.

Start child processes with an argv array, never with a shell. Remove terminal control sequences before output and escape text in generated code. Expand variables in project config only after the user agrees to run that project.

## 3. Secrets

### SEC-03 Secrets never reach logs, errors, argv or the repo

- Rule: A secret appears only in its redacting type, its intended store or its intended child environment. The type prints a fixed mask. A canary test proves it (QM-72). The `secrets` step finds a known token form or a key file before it enters a commit (QM-214).

Rotate a leaked secret at its provider first, because Git history keeps it.

## 4. Dependencies

Commit the lockfile and use it for every build and test.

### 4.1 The allowlist row

`harness/allowlist.toml` has one row per direct dependency, without the version. Its header comment describes the keys. Its `build_time` list names every locked package with build-time code, such as build or install scripts, code generators and compiler plugins.

### SEC-05 Every dependency passes the deny policy

- Rule: Every locked package comes from the pack's registry and passes the advisory, licence, ban and source policy. Each direct dependency has an allowlist row that matches the package manager's metadata.
- Checked by: `pack:deps-policy`, `review`.

A package outside the lockfile needs the owner's approval first (T3). Change the lockfile only with the update forms in the pack supplement.

### SEC-06 A new version waits out the cooldown

- Rule: No package version enters the lockfile before its QM-63 cooldown ends, unless an SEC-08 exception names it. No committed file overrides the cooldown.

### SEC-07 Build-time code needs an allowlist flag

- Rule: Put each package with build-time code in the `build_time` list and in the deny policy's build-script list where one exists. For a direct dependency, also set the row flag.
- Checked by: `pack:deps-policy`, `review`.

## 5. Escape hatches in supply-chain config

An escape hatch is an ignore, skip, bypass, exemption, licence exception, extra source, allowlisted secret or lower linter level.

### SEC-08 Every supply-chain exception has id, reason, owner and expiry

- Rule: Every exception carries an ID, a reason, an owner and an expiry date. The count never rises without the owner's approval. "Not reachable" alone never justifies an advisory ignore, and each tree skip has a depth.

## 6. Workflows, tools and releases

### SEC-09 Workflows are pinned, least-privilege and token-free

- Rule: Pin every action by full commit SHA with a version comment, and every image by digest. Grant no permissions by default. Use the registry's trusted publishing, never a long-lived token.

Only the release job gets `id-token: write` and `attestations: write`. Never run fork code under `pull_request_target` or `workflow_run`.

### SEC-10 Tools are supply chain too

- Rule: Every outside tool has an exact version, a source repository URL and, for a binary, a SHA-256 in `harness/tools.toml`. A tool from outside the pack's ecosystem runs in CI only. A tool that also has a same-named registry package installs as a pinned binary, never by its registry name.

### SEC-11 Releases are auditable and reproducible

- Rule: Each release artifact has its dependency list, a CycloneDX SBOM and a verifying attestation. Two builds produce identical bytes.

### SEC-13 SECURITY.md says how to report a flaw

- Rule: The root `SECURITY.md` lists the forge's private vulnerability reporting, then the private contact (`[owner] contact`), the scope and what happens after a report. It promises no response time until the owner sets one.
