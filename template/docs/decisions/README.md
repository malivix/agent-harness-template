# Decisions

Status: **Proposed**
Owner: agent
Date: 2026-12-12

This folder contains the architecture decision records (ADRs). Each file records one decision.
Use the [ADR form](_template.md) for each record ([DOC-04](../standards/docs.md#doc-04-adrs-follow-one-template-and-name-their-confirmation)).

## Numbering

1. Find the highest ADR number in this folder.
2. Add one. Use four digits, as in `0007-short-title.md`.
3. Leave any gaps. Never reuse a number.

The [architecture](../architecture/architecture.md) can list decisions that need an ADR. It cannot reserve numbers.

## Lifecycle

1. Set the status to `Proposed`. Add the index row in the same commit.
2. Add the T3 decision to the [owner queue](../owner-queue.md). Only the owner sets `Accepted` ([HAR-05](../standards/harness.md#har-05-only-the-owner-accepts)).
3. If the owner rejects the ADR, keep the file with the status `Rejected`.

After acceptance, only the status line can change.
If the decision changes, write a new ADR. Give the old number in its header as `Supersedes NNNN`.
Set the old status to `Superseded by NNNN` with the new number.

## Index

| ADR | Title | Status | Records |
| --- | --- | --- | --- |
