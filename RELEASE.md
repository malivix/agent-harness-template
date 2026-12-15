# Install a packaged release

Download the runner for your host, the resources archive and `SHA256SUMS` from the same
[GitHub release](https://github.com/malivix/agent-harness-template/releases).
Use `provenance.jsonl` to verify the tag, source commit and release workflow for each file.
Compare the source commit with `manifest.json`. The CycloneDX dependency list is in `sbom.cdx.json`.

| Host | Target |
| --- | --- |
| Linux x64 | `x86_64-unknown-linux-musl` |
| Linux ARM64 | `aarch64-unknown-linux-musl` |
| macOS Intel | `x86_64-apple-darwin` |
| macOS Apple Silicon | `aarch64-apple-darwin` |
| Windows x64 | `x86_64-pc-windows-msvc` |

All five targets have Tier 2 support. CI builds each target, runs Clippy, checks the restored version and runs `harness doctor`.
The full test suite runs separately on Linux.

## Linux and macOS

Use an empty folder. This example uses Linux x64 and GitHub CLI. Change the target for your host.
Use `shasum -a 256 -c` in place of `sha256sum -c` on macOS.

```sh
set -eu
tag=v0.2.2
target=x86_64-unknown-linux-musl
image=harness-$tag-$target.gz
resources=harness-$tag-resources
repo=malivix/agent-harness-template
rev=$(git ls-remote "https://github.com/$repo.git" "refs/tags/$tag^{}" | cut -f1)
test -n "$rev"
gh release download "$tag" -R "$repo" \
  -p "$image" -p "$resources.tar.gz" -p SHA256SUMS -p manifest.json -p provenance.jsonl
for file in "$image" "$resources.tar.gz" manifest.json SHA256SUMS; do
  gh attestation verify "$file" -R "$repo" --bundle provenance.jsonl \
    --source-ref "refs/tags/$tag" --source-digest "$rev" \
    --signer-workflow "$repo/.github/workflows/runner-bundles.yml"
done
for file in "$image" "$resources.tar.gz" manifest.json; do
  awk -v file="$file" '$2 == file { print }' SHA256SUMS | sha256sum -c -
done
gzip -dc "$image" > harness
chmod 755 harness
tar -xzf "$resources.tar.gz"
./harness --version
export HARNESS_TEMPLATE_DIR="$PWD/$resources"
export PATH="$PWD:$PATH"
```

Keep these files in a trusted directory. Use the same environment in the project.
Run `harness init` in a new project or inspect `harness upgrade --check` in an existing one.
The resources include the template, core, Go, Python, Rust and TypeScript packs, migrations and CI helpers.
Project compilers and third-party tools remain separate.

## Windows

Download the matching `.exe`, resources and provenance. Verify each file with the same GitHub CLI flags as above. Use `Get-FileHash -Algorithm SHA256` on each file.
Compare both results with `SHA256SUMS`. Rename the program to `harness.exe`.
Extract the resources. Set `HARNESS_TEMPLATE_DIR` to the extracted folder.
Use the executable for local commands. The generated CI installer requires Unix.
The resources use symbolic links. Use a Unix environment for initialization and upgrades that create these links.

## CI without a runner build

1. Download the `.toml` asset for the **CI worker**. Verify its provenance and digest before use.
2. Merge its keys into the existing sections in `harness/project.toml`. Preserve the other keys. Clear any custom `install_harness`.
3. Run `harness sync`. Inspect the generated workflows and run `harness verify fast`.
4. Look for `restored the pinned runner` in each install log. A missing or mismatched binary stops setup.

Use one platform per pin. The resources archive has no Git remote. Set the repository and revision from the pin file.
Existing projects must follow the [upgrade procedure](https://github.com/malivix/agent-harness-template/blob/v0.2.2/docs/guide/README.md#5-the-owners-job).
A worker cache is optional. Keep private infrastructure and credentials in the adopting project.
