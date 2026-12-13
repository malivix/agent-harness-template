# Owner queue

Status: **Proposed**
Owner: agent
Date: 2026-12-12

Use this page for T3 decisions. For T0 to T2, work independently.
Only the owner can perform T4 actions. See the [autonomy tiers](standards/agent-conduct.md#autonomy-tiers).

## How to add an item

1. Check the current task, decisions, approved plans and accepted architecture decision records (ADRs).
2. If a decision already covers the work, use it. Check the project rules for any required review of the head commit.
3. For each new T3 decision, use the command below. Give one recommendation, its main cost and the work it blocks.

   ```sh
   harness owner-queue add --item "<decision>" --why "<effect>" --proposed "<choice and cost>" --blocks "<step or nothing>"
   ```

4. Check `harness owner-queue list`. Each item has a new ID and a **Proposed** answer. Never reuse an ID.
5. Continue independent work. Check other active branches for pending items. Different branches can have the same ID.
6. Only if the decisions block all remaining work, ask one question for all open items.
   With no person available, run `harness blocked "<reason>"`.
7. When the owner replies, move each resolved row to Answered. Record the date and the exact decision.

## Open

| ID | Date | Item | Tier | Why | Proposed answer | Blocks |
| --- | --- | --- | --- | --- | --- | --- |

## Answered

| ID | Date answered | Item | Owner's answer |
| --- | --- | --- | --- |
