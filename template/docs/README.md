# Docs

Status: **Proposed**
Owner: agent
Date: 2026-12-05

This page lists every folder under `docs/` and what it holds. The folder rules (DOC) are in the standards pack; add it with `harness upgrade --packs standards`. When two documents disagree, the [source order](layouts.md#which-rule-wins) decides.

| Folder or file | Holds |
| --- | --- |
| [standards/](standards/agent-conduct.md) | The rules, each with an ID: [agent-conduct.md](standards/agent-conduct.md), and the files of the standards pack |
| [decisions/](decisions/README.md) | ADRs, one decision per file. See [decisions/README.md](decisions/README.md) |
| [plans/](plans/_template.md) | `active/` and `done/` execution plans. Use [plans/_template.md](plans/_template.md) |
| [research/](research/README.md) | Topic notes, tool notes, spikes and [open-spikes.md](research/open-spikes.md) |
| [runbooks/](runbooks/README.md) | Numbered procedures. See [runbooks/README.md](runbooks/README.md) |
| [architecture/](architecture/architecture.md) | [architecture.md](architecture/architecture.md): parts, layers, data flow and contracts |
| [product/](product/vision.md) | [vision.md](product/vision.md), [features.md](product/features.md), [roadmap.md](product/roadmap.md) |
| `quality/` | `history.jsonl`, the quality history that the ratchet writes |
| [owner-queue.md](owner-queue.md) | Items that wait for the owner (tier T3), batched into one question |
| [layouts.md](layouts.md) | Monorepo units, multi-repo workspaces, inheritance, worktrees and leases |
| [improve.md](improve.md) | The ledger, failure classes, promotion ladder, proposals and measures |

Project values such as the owner and the default branch live in `harness/project.toml`, not in these docs.
