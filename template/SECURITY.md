# Security policy

Status: draft
Owner: the owner
Date: YYYY-MM-DD

This file says how to report a vulnerability in the project (SEC-13). The rules behind it are in [security.md](docs/standards/security.md), and the threat model is in [THREATS.md](THREATS.md).

## Scope

<In scope: the project's released binaries, packages and release files. Out of scope: outside services and dependencies. Report those flaws to their own maintainers.>

## How to report

Use the contact that `harness/project.toml` names in `[owner] contact`. By default that is the forge's private vulnerability reporting: open the Security tab of the repository and choose Report a vulnerability. Do not open a public issue for a flaw.

## What happens next

1. The maintainers acknowledge the report.
2. The maintainers prepare a fix on a private branch.
3. A release ships the fix.
4. A public advisory follows and credits the reporter.

This policy promises no response time until the owner sets one.
