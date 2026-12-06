# Owner queue

Status: **Proposed**
Owner: agent
Date: 2026-12-05

This page holds every item that waits for the owner. The tiers and the rules come from [agent-conduct.md](standards/agent-conduct.md#autonomy-tiers). Agents act alone at tiers T0 to T2. A tier T3 item, such as a threshold change, a protected path, a new dependency or an ADR to accept, goes here. A tier T4 act, such as a release or a forge setting, is the owner's alone and is never queued for an agent to do.

## How to add an item

1. Add one row to the Open table for each T3 item. The ID is the next free `OQ-NNN`; IDs are never reused.
2. Give your pick in the Proposed answer column, marked **Proposed**.
3. Name what the item blocks: a plan step, a pull request or `nothing`.
4. Keep working on other tasks.
5. Ask the owner one consolidated question, listing every open row, only when the queue blocks all remaining work. In a headless run, run `harness blocked "<reason>"` instead of asking.

An approved plan or an accepted ADR covers every step inside it. Do not queue those steps again.

When the owner answers, move the row to the Answered table with the date and the owner's words.

## Open

| ID | Date | Item | Tier | Why | Proposed answer | Blocks |
| --- | --- | --- | --- | --- | --- | --- |

## Answered

| ID | Date answered | Item | Owner's answer |
| --- | --- | --- | --- |
