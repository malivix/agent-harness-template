# Decisions

Status: **Proposed**
Owner: agent
Date: 2026-12-05

This folder holds the architecture decision records (ADRs) of the project, one decision per file. Each ADR follows [_template.md](_template.md), whose parts come from [docs.md](../standards/docs.md) (DOC-04).

## Numbering

A new ADR takes the next number: the highest file number in this folder plus one, written with four digits, as in `0007-short-title.md`. Numbers are never reused, and a gap stays a gap. The [architecture](../architecture/architecture.md) can list decisions that need an ADR, but it never reserves numbers.

## Lifecycle

- An agent writes each ADR with the status `Proposed` and adds its row below in the same commit.
- Only the owner sets `Accepted` ([HAR-05](../standards/harness.md#har-05-only-the-owner-accepts)). Accepting an ADR is a tier T3 act, so the agent adds it to the [owner queue](../owner-queue.md).
- An Accepted ADR changes only its status line. A changed decision is a new ADR whose header says `Supersedes NNNN`; the old one becomes `Superseded by NNNN`.
- A rejected ADR keeps its file with the status `Rejected`.

## Index

| ADR | Title | Status | Records |
| --- | --- | --- | --- |
