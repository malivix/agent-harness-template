"""Test the release contract without publishing or running any downloads."""

import gzip
import hashlib
import json
import os
import subprocess
import tarfile
import tempfile
import unittest
from pathlib import Path

import tomllib

from tools import release_assets as release


class Release(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        self.target = "aarch64-unknown-linux-musl"
        self.rev = "a" * 64
        self.binary = b"\x7fELF\x02\x01".ljust(18, b"\0") + b"\xb7\x00"
        data = gzip.compress(self.binary)
        self.archive = hashlib.sha256(data).hexdigest()
        self.pin = hashlib.sha256(
            f"harness-v1\n{self.rev}\nLinux\naarch64\n".encode() + self.binary
        ).hexdigest()
        self.info = {
            "version": release.VERSION,
            "revision": self.rev,
            "target": self.target,
            "lock_sha256": "b" * 64,
            "binary_sha256": hashlib.sha256(self.binary).hexdigest(),
            "archive_sha256": self.archive,
            "runner_fingerprint": self.pin,
        }
        (self.root / (self.archive + ".gz")).write_bytes(data)
        self.out = self.root / "output"
        self.out.mkdir()

    def stage(self):
        (self.root / "manifest.json").write_text(json.dumps(self.info))
        return release.stage(self.root, self.out, self.target, self.rev, "b" * 64)

    def test_dependency_inventory_matches_the_lock(self):
        lock = (release.ROOT / "runner/Cargo.lock").read_bytes()
        inventory = release.inventory(lock)
        self.assertEqual(inventory["bomFormat"], "CycloneDX")
        self.assertEqual(inventory["specVersion"], "1.6")
        packages = tomllib.loads(lock.decode())["package"]
        self.assertEqual(
            {
                (row["name"], row["version"], row["hashes"][0]["content"])
                for row in inventory["components"]
            },
            {
                (p["name"], p["version"], p["checksum"])
                for p in packages
                if "source" in p
            },
        )
        self.assertEqual(inventory["metadata"]["component"]["version"], release.VERSION)

    def test_require_complete_version_agreement(self):
        release.check_version("v" + release.VERSION)
        with self.assertRaises(ValueError):
            release.check_version("v0.0.0")

    def test_publishable_pins(self):
        self.stage()
        (pins,) = self.out.glob("*.toml")
        config = tomllib.loads(pins.read_text())
        self.assertEqual(config["harness"]["runner_rev"], self.rev)
        self.assertEqual(config["ci"]["runner_fingerprint"], self.pin)
        self.assertEqual(config["ci"]["runner_archive"], "release:" + self.archive)
        self.assertTrue(config["ci"]["require_runner_binary"])
        self.assertEqual(
            gzip.decompress(pins.with_suffix(".gz").read_bytes()), self.binary
        )

    def test_reject_mismatched_metadata(self):
        for key in self.info:
            with self.subTest(key=key):
                previous = self.info[key]
                self.info[key] = "c" * 64
                with self.assertRaises(ValueError):
                    self.stage()
                self.info[key] = previous
                self.assertEqual(list(self.out.iterdir()), [])

    def test_reject_corrupt_archive(self):
        (self.root / (self.archive + ".gz")).write_bytes(b"bad")
        with self.assertRaises(ValueError):
            self.stage()


class InstallGuide(unittest.TestCase):
    """Run the published commands with synthetic assets and no network."""

    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        guide = (release.ROOT / "RELEASE.md").read_text()
        self.commands = guide.split("```sh\n", 1)[1].split("```", 1)[0]
        self.tag = "v" + release.VERSION
        self.rev = "a" * 64
        self.target = "x86_64-unknown-linux-musl"
        self.image = f"harness-{self.tag}-{self.target}.gz"
        self.resources = f"harness-{self.tag}-resources"
        self.files = [self.image, self.resources + ".tar.gz", "manifest.json"]
        program = b"#!/bin/sh\ntouch executed\n"
        image = gzip.compress(program)
        (self.root / self.image).write_bytes(image)
        with tarfile.open(self.root / self.files[1], "w:gz") as archive:
            version = self.root / "VERSION"
            version.write_text(release.VERSION + "\n")
            archive.add(version, arcname=self.resources + "/VERSION")
        self.row = {
            "version": release.VERSION,
            "revision": self.rev,
            "target": self.target,
            "archive_sha256": hashlib.sha256(image).hexdigest(),
            "binary_sha256": hashlib.sha256(program).hexdigest(),
        }
        self.prepare([self.row])
        self.command("git", 'echo "$REV refs/tags/$TAG^{}" | tr " " "\\t"')
        self.command(
            "gh",
            """
if test "$1 $2" = "release download"; then
    if test "$FAIL_FILE" != provenance.jsonl; then echo proof > provenance.jsonl; fi
    exit 0
fi
test "$1 $2" = "attestation verify"
test -s provenance.jsonl
test "$3" != "$FAIL_FILE"
test "$*" = "attestation verify $3 -R $REPO --bundle provenance.jsonl --source-ref refs/tags/$TAG --source-digest $REV --signer-workflow $REPO/.github/workflows/runner-bundles.yml"
touch "proof-$3"
if test "$BARRIER" = yes; then
    for i in $(seq 1 100); do
        set -- proof-*
        test "$#" -eq 4 && exit 0
        sleep 0.02
    done
    exit 1
fi
""",
        )

    def command(self, name, body):
        path = self.root / name
        path.write_text("#!/bin/sh\nset -eu\n" + body + "\n")
        path.chmod(0o755)

    def prepare(self, rows):
        (self.root / "manifest.json").write_text(json.dumps(rows))
        (self.root / "SHA256SUMS").write_text(
            "".join(
                hashlib.sha256((self.root / name).read_bytes()).hexdigest()
                + f"  {name}\n"
                for name in self.files
            )
        )

    def install(self, success=False, fail="", barrier="no"):
        result = subprocess.run(
            ["sh", "-c", self.commands],
            cwd=self.root,
            timeout=12,
            check=False,
            env={
                "PATH": str(self.root) + os.pathsep + os.environ["PATH"],
                "REV": self.rev,
                "TAG": self.tag,
                "REPO": "malivix/agent-harness-template",
                "FAIL_FILE": fail,
                "BARRIER": barrier,
            },
            capture_output=True,
            text=True,
        )
        self.assertEqual(result.returncode == 0, success, result.stderr)
        if fail and fail != "provenance.jsonl":
            self.assertIn("Attestation failed for " + fail, result.stderr)
            self.assertNotIn("Traceback", result.stderr)
        for path in ["harness", "executed", self.resources + "/VERSION"]:
            self.assertEqual((self.root / path).exists(), success, path)

    def test_all_four_proofs_can_overlap(self):
        self.install(success=True, barrier="yes")
        self.assertEqual(
            {p.name for p in self.root.glob("proof-*")},
            {"proof-" + name for name in [*self.files, "SHA256SUMS"]},
        )

    def test_each_failed_proof_stops_install(self):
        for name in [*self.files, "SHA256SUMS"]:
            with self.subTest(file=name):
                self.install(fail=name)

    def test_missing_proof_stops_install(self):
        self.install(fail="provenance.jsonl")

    def test_short_revision_stops_install(self):
        self.rev = "a" * 12
        self.prepare([{**self.row, "revision": self.rev}])
        self.install()

    def test_manifest_must_match_the_selected_build(self):
        for key in self.row:
            with self.subTest(field=key):
                self.prepare([{**self.row, key: "b" * 64}])
                self.install()

    def test_reject_duplicate_build(self):
        self.prepare([self.row, self.row])
        self.install()

    def test_reject_duplicate_checksum(self):
        sums = self.root / "SHA256SUMS"
        sums.write_text(sums.read_text() * 2)
        self.install()

    def test_resource_version_must_match(self):
        with tarfile.open(self.root / self.files[1], "w:gz") as archive:
            version = self.root / "VERSION"
            version.write_text("0.0.0\n")
            archive.add(version, arcname=self.resources + "/VERSION")
        self.prepare([self.row])
        self.install()

    def test_reject_modified_resources(self):
        (self.root / self.files[1]).write_bytes(b"modified")
        self.install()
