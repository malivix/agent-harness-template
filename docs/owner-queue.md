# Owner queue

Every item that waits for the owner (design D-6). Agents add T3 items with `harness owner-queue add` and ask one consolidated question with `harness owner-queue ask`.

## Open

| ID | Date | Item | Tier | Why | Proposed answer | Blocks |
| --- | --- | --- | --- | --- | --- | --- |
| OQ-001 | 2026-12-12 | Review the protected changes on codex/pack-integration | T3 | The branch includes PR 32, feedback fixes, tool and pack selection, upgrades and link retention. It also changes test reports, unit retries, verification speed, evidence, concurrency, snapshots and ledger recovery. | **Proposed.** Review the final commit after local checks. Keep the current thresholds and permissions. | Merge only |
| OQ-002 | 2026-12-12 | Review the recovery change on codex/evidence-recovery | T3 | The runner saves verification results and replaces snapshots after interrupted writes. | **Proposed.** Review the final commit after PR 33. Keep the current thresholds and permissions. | Merge only |

## Answered

| ID | Date answered | Item | Owner's answer |
| --- | --- | --- | --- |
