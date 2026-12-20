# Architecture map

List the layers in the order in `harness/architecture.toml`. Start with the lowest layer.
Describe each part in the [architecture document](docs/architecture/architecture.md).

| Layer | Purpose | Parts |
| --- | --- | --- |
| <layer> | <what this layer holds> | <parts in it> |

A part can depend on parts in its own layer or a lower layer.
Keep dependencies free of cycles. Dependencies point down (CODE-12).
