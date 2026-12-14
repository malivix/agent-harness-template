"""Check the installed runner before any candidate can run."""

import hashlib
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).with_name("ci_runner.py").resolve()
REV = "a" * 64
HOST = os.uname()
GOOD = (b"\x7fELF" if HOST.sysname == "Linux" else b"\xcf\xfa\xed\xfe") + bytes(64)


def digest(revision):
    label = f"harness-v1\n{revision}\n{HOST.sysname}\n{HOST.machine}\n"
    return hashlib.sha256(label.encode() + GOOD).hexdigest()


class Runner(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        self.image = self.root / "image"
        self.image.write_bytes(GOOD)
        self.pin = digest(REV)

    def call(self, revision=REV, pin=None):
        return subprocess.run(
            [sys.executable, "-I", "-B", SCRIPT, revision, pin or self.pin, self.root],
            cwd=self.root,
            capture_output=True,
            timeout=5,
            check=False,
            env={"HARNESS_RUNNER_FILE": str(self.image)},
        )

    def test_only_the_approved_copy_reaches_bin(self):
        result = self.call()
        self.assertEqual(result.returncode, 0, result.stderr)
        target = self.root / "bin/harness"
        self.image.write_bytes(b"changed")
        self.assertEqual(target.read_bytes(), GOOD)
        self.assertTrue(os.access(target, os.X_OK))
        self.assertFalse((self.root / "executed").exists())

    def miss(self, **args):
        self.assertNotEqual(self.call(**args).returncode, 0)
        self.assertFalse((self.root / "bin/harness").exists())
        self.assertFalse((self.root / "executed").exists())

    def test_same_version_different_commit(self):
        self.miss(revision="b" * 64)

    def test_replaced_binary_and_matching_sidecar(self):
        self.image.write_bytes(GOOD + b"#")
        self.image.chmod(0o755)
        (self.root / "image.sha256").write_text(
            hashlib.sha256(self.image.read_bytes()).hexdigest()
        )
        self.miss()

    def test_missing_linked_and_special_files(self):
        self.image.unlink()
        self.miss()
        approved = self.root / "approved"
        approved.write_bytes(GOOD)
        self.image.symlink_to(approved)
        self.miss()
        self.image.unlink()
        os.mkfifo(self.image)
        self.miss()

    def test_build_digest_and_revision_length(self):
        for rev in (REV, REV[:40]):
            pin = subprocess.check_output(
                [sys.executable, "-I", "-B", SCRIPT, rev, "--fingerprint", self.image],
                cwd=self.root,
                timeout=5,
            )
            self.assertEqual(pin.strip().decode(), digest(rev))
        self.miss(revision="tag")
        self.miss(pin=hashlib.sha256(GOOD).hexdigest())

    def test_empty_and_script_cannot_supply_a_runner_pin(self):
        for data in (b"", b"#!/bin/sh\ntouch executed\n"):
            self.image.write_bytes(data)
            self.image.chmod(0o755)
            self.miss()
            result = subprocess.run(
                [sys.executable, "-I", "-B", SCRIPT, REV, "--fingerprint", self.image],
                cwd=self.root,
                timeout=5,
                capture_output=True,
                check=False,
            )
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(result.stdout, b"")
            self.assertFalse((self.root / "executed").exists())
