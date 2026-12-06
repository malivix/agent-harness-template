# cargo-deny recordings

These files are the HAR-08 E1 proof run of `deps-policy` (QM-61). Each file is the stderr of one real run. stdout was empty in all three runs. The `deps_policy` parser tests read them.

## Tool

The runs used cargo-deny 0.20.2, the copy on this machine's `PATH`. The pinned version in `harness/tools.toml` is 0.21.0. The owner installs it with `cargo xtask tools install`, then records these files again. Until then the proof is provisional.

## Command

Every run used the arguments of the `deps-policy` step in `harness/gates.toml`:

```text
cargo-deny --locked --offline --format json --color never --log-level info check licenses bans sources
```

## Files

| File | Where it ran | Exit |
| --- | --- | --- |
| `clean.jsonl` | the workspace root, with the root `deny.toml` | 0 |
| `banned-licence.jsonl` | a scratch workspace with one crate, `licence-fault`, licensed `GPL-3.0-only`, and a copy of the root `deny.toml` | 4 |
| `no-lockfile.jsonl` | the same scratch workspace with its `Cargo.lock` removed | 1 |

The scratch workspace lived outside the repository. Its lockfile came from `cargo generate-lockfile --offline`. Exit 4 is the licences bit of the cargo-deny exit code.

## Path stripping

The workspace root path became `<root>` and the scratch workspace path became `<fixture>`. No other text changed.
