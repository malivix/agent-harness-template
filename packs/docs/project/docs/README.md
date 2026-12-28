# Docs

Status: **Proposed**
Owner: agent
Date: 2026-12-05

This page lists the folders under `docs/`. The standards pack adds the rules with IDs and a page for owner decisions: `harness upgrade --packs standards`. When two documents disagree, the [source order](layouts.md#which-rule-wins) decides.

| Folder or file | Holds |
| --- | --- |
| [decisions/](decisions/README.md) | ADRs, one decision per file. See [decisions/README.md](decisions/README.md) |
| [plans/](plans/_template.md) | `active/` and `done/` execution plans. Use [plans/_template.md](plans/_template.md) |
| [research/](research/README.md) | Topic notes, tool notes, spikes and [open-spikes.md](research/open-spikes.md) |
| [runbooks/](runbooks/README.md) | Numbered procedures. See [runbooks/README.md](runbooks/README.md) |
| [architecture/](architecture/architecture.md) | [architecture.md](architecture/architecture.md): parts, layers, data flow and contracts |
| [product/](product/vision.md) | [vision.md](product/vision.md), [features.md](product/features.md), [roadmap.md](product/roadmap.md) |
| `quality/` | `history.jsonl`, the quality history of the project's own ratchet step |
| [layouts.md](layouts.md) | Monorepo units, multi-repo workspaces, inheritance and worktrees |
| [improve.md](improve.md) | The ledger, failure classes, short experiments and measures |

Project values such as the owner and the default branch live in `harness/project.toml`, not in these docs.
