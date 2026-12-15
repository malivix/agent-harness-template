# Changelog

## 0.2.0 · 2026-12-15

First packaged release. Use a disposable project for the first trial.

| Area | Change |
| --- | --- |
| Distribution | Download the runner for Linux or macOS on x64 and ARM64, or Windows x64. Get all five packs in one resources archive. |
| CI | Use `release:SHA256` to restore the matching binary. Require both the archive digest and runner fingerprint. Opt out of source fallback. |
| Caching | Reuse verified downloads across jobs. A fresh, stable build path supports a worker's Rust compiler cache. |
| Verification | Run Go race tests in full. Compare gate results across PR and squash checkouts. |
| Agent setup | The template no longer installs agent command hooks. Review changed permissions and remove obsolete hooks during adoption. |

### Upgrade

Install the matching runner and resources together. Keep the old binary and pins until the upgrade passes.
Existing `file:` and `github:` pins keep their original meaning. Use the [upgrade procedure](docs/guide/README.md#5-the-owners-job) before activating new CI pins.

## 0.1.0

Initial source tag. No binary assets.
