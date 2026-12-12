---
paths:
  - "crates/**"
---

# Crates

Layers and crate flags live in `harness/architecture.toml`; `deny.toml` and each pure crate's clippy configuration enforce the layer and I/O bans.

- CODE-12: use the layers in `harness/architecture.toml`, lowest first (for example: types, core, ports, adapters, faces, bin). Depend only on your own layer or lower; no cycles.
- CODE-03, CODE-21: decide in core code with no I/O; filesystem, network, process, env and clock calls only in adapter, face and bin crates.
- CODE-20: a port trait lives in the crate that calls it and is implemented in an adapter crate.
- CODE-22: the bin crate wires adapters into the core and holds no other logic.
- CODE-24, ASYNC-10: pure crates name no async runtime; they spawn and wait only through port traits.
- ASYNC-01, ASYNC-03: every spawned task has a holder (`JoinSet`/`TaskTracker`) and stops on its `CancellationToken`.
- ASYNC-05, ASYNC-06: every outside wait has a deadline; every channel is bounded by a named constant.
- CODE-18: an error a user or agent sees has a stable code, what went wrong, and the fix.
- CODE-41: each face crate writes stdout and stderr from one module; stdout carries data only.
- API-07: IDs, units and checked values are newtypes with a private field and a checked constructor or `TryFrom`.
- API-09: a public error implements `Error + Send + Sync + 'static` and keeps its source; `Result` functions document `# Errors`.
- SEC-03, OBS-07: secrets and payloads never reach logs, errors, traces, argv or the repo.
