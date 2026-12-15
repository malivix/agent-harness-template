"""Test the release contract without publishing or running any downloads."""

import gzip
import hashlib
import json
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
