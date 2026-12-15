# Install a packaged release

Download the runner, resources, `manifest.json`, `SHA256SUMS` and `provenance.jsonl` from one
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

Use Git, GitHub CLI and Python 3.11 or later. Start in an empty, trusted folder.
Set `target` for your host. Run the entire block in one shell. Stop on any error.
The four attestations run in parallel. All must pass before the checksum and build checks.

```sh
set -eu
tag=v0.2.2
target=x86_64-unknown-linux-musl
image=harness-$tag-$target.gz
resources=harness-$tag-resources
repo=malivix/agent-harness-template
ref=$(git ls-remote --exit-code "https://github.com/$repo.git" "refs/tags/$tag^{}")
rev=$(printf '%s\n' "$ref" | cut -f1)
gh release download "$tag" -R "$repo" \
  -p "$image" -p "$resources.tar.gz" -p SHA256SUMS -p manifest.json -p provenance.jsonl
python3 -I - "$repo" "$tag" "$rev" "$target" <<'PY'
import gzip, hashlib, json, re, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

repo, tag, rev, target = sys.argv[1:]
if not re.fullmatch("[0-9a-f]{64}", rev):
    sys.exit("Expected the full SHA-256 commit of the annotated tag")
image = f"harness-{tag}-{target}.gz"
folder = f"harness-{tag}-resources"
files = [image, folder + ".tar.gz", "manifest.json"]

def verify(name):
    return subprocess.call(["gh", "attestation", "verify", name, "-R", repo,
        "--bundle", "provenance.jsonl", "--source-ref", "refs/tags/" + tag,
        "--source-digest", rev, "--signer-workflow",
        repo + "/.github/workflows/runner-bundles.yml"])

proofs = [*files, "SHA256SUMS"]
with ThreadPoolExecutor(max_workers=4) as pool:
    failed = [name for name, code in zip(proofs, pool.map(verify, proofs)) if code]
if failed:
    sys.exit("Attestation failed for " + ", ".join(failed))

sums = [line.split() for line in Path("SHA256SUMS").read_text().splitlines()]
data = {name: Path(name).read_bytes() for name in files}
for name, content in data.items():
    expected = [hashlib.sha256(content).hexdigest(), name]
    if [row for row in sums if row and row[-1] == name] != [expected]:
        sys.exit("Missing, duplicate or wrong checksum for " + name)

rows = [r for r in json.loads(data["manifest.json"]) if r["target"] == target]
binary = gzip.decompress(data[image])
if (len(rows) != 1 or rows[0]["version"] != tag[1:] or rows[0]["revision"] != rev
        or rows[0]["archive_sha256"] != hashlib.sha256(data[image]).hexdigest()
        or rows[0]["binary_sha256"] != hashlib.sha256(binary).hexdigest()):
    sys.exit("Release manifest mismatch for " + target)
archive = data[folder + ".tar.gz"]
version = subprocess.check_output(["tar", "-xzOf", "-", folder + "/VERSION"], input=archive)
if version.strip() != tag[1:].encode():
    sys.exit("Resource version mismatch")
subprocess.run(["tar", "-xzf", "-"], input=archive, check=True)
with open("harness", "xb") as out:
    out.write(binary)
PY
chmod 755 harness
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
