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
Each command has 15 seconds. The example checks downloads up to 16 MiB each and
expands up to 128 MiB per archive.

<details>
<summary>Copy the install commands</summary>

```sh
set -eu
tag=v0.3.0
target=x86_64-unknown-linux-musl
python3 -I - "$tag" "$target" <<'PY'
import gzip, hashlib, io, json, re, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

SECONDS, MAX_FILE, MAX_EXPANDED = 15, 16 << 20, 128 << 20
tag, target = sys.argv[1:]
repo = "malivix/agent-harness-template"
ref = "refs/tags/" + tag
image = f"harness-{tag}-{target}.gz"
folder = f"harness-{tag}-resources"
files = [image, folder + ".tar.gz", "manifest.json"]
proofs = [*files, "SHA256SUMS"]
downloads = [*proofs, "provenance.jsonl"]

def run(*args, check=True, **options):
    try:
        return subprocess.run(args, timeout=SECONDS, check=check, **options)
    except (OSError, subprocess.SubprocessError) as error:
        sys.exit(str(error))

line = run("git", "ls-remote", "--exit-code", f"https://github.com/{repo}.git",
           ref + "^{}", stdout=subprocess.PIPE, text=True).stdout
rev = line.partition("\t")[0]
if not re.fullmatch("[0-9a-f]{64}", rev):
    sys.exit("Expected the full SHA-256 commit of the annotated tag")
run("gh", "release", "download", tag, "-R", repo,
    *[arg for name in downloads for arg in ("-p", name)])
for name in downloads:
    if not Path(name).is_file() or not 0 < Path(name).stat().st_size <= MAX_FILE:
        sys.exit("Missing or oversized " + name)

def verify(name):
    return run("gh", "attestation", "verify", name, "-R", repo,
               "--bundle", "provenance.jsonl", "--source-ref", ref, "--source-digest", rev,
               "--signer-workflow", repo + "/.github/workflows/runner-bundles.yml",
               check=False).returncode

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

def expand(name):
    with gzip.GzipFile(fileobj=io.BytesIO(data[name])) as stream:
        result = stream.read(MAX_EXPANDED + 1)
    if not 0 < len(result) <= MAX_EXPANDED:
        sys.exit("Empty or oversized content in " + name)
    return result

rows = [r for r in json.loads(data["manifest.json"]) if r["target"] == target]
binary = expand(image)
if (len(rows) != 1 or rows[0]["version"] != tag[1:] or rows[0]["revision"] != rev
        or rows[0]["archive_sha256"] != hashlib.sha256(data[image]).hexdigest()
        or rows[0]["binary_sha256"] != hashlib.sha256(binary).hexdigest()):
    sys.exit("Release manifest mismatch for " + target)
archive = expand(folder + ".tar.gz")
version = run("tar", "-xOf", "-", folder + "/VERSION", input=archive, stdout=subprocess.PIPE)
if version.stdout.strip() != tag[1:].encode():
    sys.exit("Resource version mismatch")
run("tar", "-xf", "-", input=archive)
with open("harness", "xb") as out:
    out.write(binary)
Path("harness").chmod(0o755)
run("./harness", "--version")
PY
export HARNESS_TEMPLATE_DIR="$PWD/harness-$tag-resources"
export PATH="$PWD:$PATH"
```

</details>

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
Existing projects must follow the [upgrade procedure](https://github.com/malivix/agent-harness-template/blob/v0.3.0/docs/guide/README.md#7-upgrade-a-project).
A worker cache is optional. Keep private infrastructure and credentials in the adopting project.
