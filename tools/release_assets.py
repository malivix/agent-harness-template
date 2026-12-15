"""Assemble the five artifacts of one trusted tag run. No network or execution of downloads."""

import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

import tomllib

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ci_runner
from runner_bundle import native_header, sha256

ROOT = Path(__file__).resolve().parents[1]
VERSION = ci_runner.RELEASE_VERSION
RESOURCES = (
    "VERSION",
    "harness-template.toml",
    "template",
    "packs",
    "migrations",
    "RELEASE.md",
    "tools/check_existing.py",
    "tools/compare_permissions.py",
    "tools/compare_standards.py",
    "tools/probe_protection.py",
    "tools/read_standard.py",
    "tools/report_gate.py",
    "tools/bounded_output.py",
    "tools/ci_runner.py",
    "tools/ci_tools.py",
    "tools/ci_releases.py",
    "tools/ci_releases.toml",
    "tools/plan_ci_releases.py",
)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def check_version(tag):
    versions = {(ROOT / "VERSION").read_text().strip()}
    for path in ["harness/project.toml", "template/harness/project.toml"]:
        versions.add(
            tomllib.loads((ROOT / path).read_text())["project"]["runner_version"]
        )
    for pack in (ROOT / "packs").glob("*/pack.toml"):
        versions.add(tomllib.loads(pack.read_text())["pack"]["version"])
    versions.add(
        tomllib.loads((ROOT / "runner/Cargo.toml").read_text())["package"]["version"]
    )
    require(versions == {VERSION} and tag == "v" + VERSION, "tag or version mismatch")


def inventory(lock):
    """Describe the exact locked crates shared by all target builds."""
    packages = tomllib.loads(lock.decode("utf-8"))["package"]
    return {
        "bomFormat": "CycloneDX",
        "specVersion": "1.6",
        "version": 1,
        "metadata": {
            "component": {
                "type": "application",
                "name": "harness-runner",
                "version": VERSION,
            }
        },
        "components": [
            {
                "type": "library",
                "name": p["name"],
                "version": p["version"],
                "purl": f"pkg:cargo/{p['name']}@{p['version']}",
                "hashes": [{"alg": "SHA-256", "content": p["checksum"]}],
            }
            for p in packages
            if "source" in p
        ],
    }


def stage(folder, output, target, revision, lock):
    info = json.loads((folder / "manifest.json").read_bytes())
    for key, expected in (
        ("revision", revision),
        ("target", target),
        ("version", VERSION),
        ("lock_sha256", lock),
    ):
        require(info[key] == expected, f"{target}: wrong {key}")
    name = ci_runner.release_name(target)
    if "windows" in target:
        path = folder / "harness.exe"
        require(
            sha256(path) == info["binary_sha256"] and native_header(path, target),
            "Windows image mismatch",
        )
        shutil.copyfile(path, output / (name + ".exe"))
        return info

    digest = info["archive_sha256"]
    require(ci_runner.DIGEST.fullmatch(digest), "invalid digest")
    source = folder / (digest + ".gz")
    require(source.is_file(), "missing digest-named archive")
    data = b"".join(ci_runner.chunks(source, ci_runner.MAX_ARCHIVE))
    require(hashlib.sha256(data).hexdigest() == digest, "archive mismatch")
    binary = b"".join(ci_runner.expand(data))
    require(
        hashlib.sha256(binary).hexdigest() == info["binary_sha256"], "binary mismatch"
    )
    system, cpu = next(
        host for host, triple in ci_runner.TARGETS.items() if triple == target
    )
    prefix = f"harness-v1\n{revision}\n{system}\n{cpu}\n".encode()
    pin = hashlib.sha256(prefix + binary).hexdigest()
    require(pin == info["runner_fingerprint"], "fingerprint mismatch")
    with tempfile.TemporaryDirectory() as work:
        candidate = Path(work) / "header"
        candidate.write_bytes(binary[:64])
        require(native_header(candidate, target), "wrong CPU")
    (output / (name + ".gz")).write_bytes(data)
    (output / (name + ".toml")).write_text(
        f'[project]\nrunner_version = "{VERSION}"\n\n'
        '[harness]\ntemplate_repo = "https://github.com/malivix/agent-harness-template.git"\n'
        f'runner_rev = "{revision}"\n\n[ci]\nrunner_fingerprint = "{pin}"\n'
        f'runner_archive = "release:{digest}"\nrequire_runner_binary = true\n',
        newline="\n",
    )
    return info


def assemble(tag, downloads, destination):
    check_version(tag)

    def git(*args):
        return subprocess.check_output(["git", *args], cwd=ROOT, timeout=30)

    revision = git("rev-parse", "HEAD").decode().strip()
    require(
        git("rev-parse", f"refs/tags/{tag}^{{commit}}").decode().strip() == revision,
        "tag does not match checkout",
    )
    require(not git("status", "--porcelain", "--untracked-files=no"), "tracked changes")
    require(not os.path.lexists(destination), "select a fresh directory")
    lock = git("show", "HEAD:runner/Cargo.lock")
    targets = sorted(ci_runner.TARGETS.values())
    folders = {target: downloads / f"harness-{revision}-{target}" for target in targets}
    require(
        set(downloads.iterdir()) == set(folders.values()),
        "expected five target bundles",
    )
    with tempfile.TemporaryDirectory(dir=destination.parent) as temp:
        output = Path(temp) / "assets"
        output.mkdir()
        builds = []
        for target, folder in folders.items():
            raw = lock.replace(b"\n", b"\r\n") if "windows" in target else lock
            builds.append(
                stage(folder, output, target, revision, hashlib.sha256(raw).hexdigest())
            )
        (output / "manifest.json").write_text(
            json.dumps(builds, indent=2, sort_keys=True) + "\n"
        )
        prefix = f"harness-{tag}-resources"
        (output / (prefix + ".tar.gz")).write_bytes(
            git(
                "archive",
                "--format=tar.gz",
                f"--prefix={prefix}/",
                "HEAD",
                "--",
                *RESOURCES,
            )
        )
        (output / "sbom.cdx.json").write_text(
            json.dumps(inventory(lock), indent=2, sort_keys=True) + "\n"
        )
        sums = "".join(f"{sha256(p)}  {p.name}\n" for p in sorted(output.iterdir()))
        (output / "SHA256SUMS").write_text(sums, newline="\n")
        output.rename(destination)


if __name__ == "__main__":
    if len(sys.argv) != 4:
        sys.exit("usage: release_assets.py TAG DOWNLOADS NEW_DIRECTORY")
    assemble(sys.argv[1], Path(sys.argv[2]), Path(sys.argv[3]))
