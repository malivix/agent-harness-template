"""Release candidates must match the checkout, platform and restored bytes."""

import hashlib
import json
import os
import platform
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import tomllib

SCRIPT = Path(__file__).with_name("runner_bundle.py").resolve()
REV = "a" * 64
TARGET = {
    "darwin": "aarch64-apple-darwin"
    if platform.machine() == "arm64"
    else "x86_64-apple-darwin",
    "linux": "aarch64-unknown-linux-musl"
    if platform.machine() == "aarch64"
    else "x86_64-unknown-linux-musl",
    "win32": "x86_64-pc-windows-msvc",
}[sys.platform]


class Bundle(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name).resolve()
        self.bundle = self.root / "out"

    def run_bundle(self, program, revision=REV, target=TARGET):
        return subprocess.run(
            [
                sys.executable,
                "-I",
                "-B",
                SCRIPT,
                revision,
                target,
                program,
                self.bundle,
            ],
            timeout=20,
            capture_output=True,
            check=False,
        )

    def test_check_bytes_before_running_the_program(self):
        revision = subprocess.check_output(
            ["git", "rev-parse", "HEAD"], text=True
        ).strip()
        foreign = self.root / "wrong-cpu"
        # A 64-bit little-endian ELF header for a different CPU (RISC-V).
        foreign.write_bytes(b"\x7fELF\x02\x01".ljust(18, b"\0") + b"\xf3\x00")
        result = self.run_bundle(foreign, revision)
        self.assertIn(b"runner-architecture", result.stderr)
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse(self.bundle.exists())

    def test_foreign_cpu_in_native_format(self):
        from tools.runner_bundle import native_header

        header = self.root / "candidate"
        pe = b"MZ".ljust(60, b"\0") + (64).to_bytes(4, "little") + b"PE\0\0"
        cases = {
            "aarch64-apple-darwin": b"\xcf\xfa\xed\xfe\x07\0\0\1",
            "x86_64-apple-darwin": b"\xcf\xfa\xed\xfe\x0c\0\0\1",
            "x86_64-pc-windows-msvc": pe + b"\x64\xaa",
        }
        for target, data in cases.items():
            with self.subTest(target=target):
                header.write_bytes(data)
                self.assertFalse(native_header(header, target))

    def test_linux_package_must_run_without_a_dynamic_loader(self):
        from tools.runner_bundle import standalone_elf

        self.assertFalse(standalone_elf("  INTERP   0x0000\n"))
        self.assertFalse(
            standalone_elf(" 0x00001 (NEEDED) Shared library: [libc.so.6]")
        )
        self.assertFalse(standalone_elf(""))
        self.assertTrue(standalone_elf("  LOAD  0x000\n  DYNAMIC 0x0200\n"))

    def test_loadable_elf_rejects_each_dynamic_requirement(self):
        from tools.runner_bundle import standalone_elf

        load = "  LOAD  0x000\n"
        self.assertTrue(standalone_elf(load))
        self.assertFalse(standalone_elf(load + "  INTERP  0x0020\n"))
        self.assertFalse(
            standalone_elf(load + "  0x01 (NEEDED)  Shared library: [libc.so.6]")
        )

    def test_target_matrix_has_support_evidence(self):
        from tools.ci_runner import TARGETS

        root = SCRIPT.parents[1]
        targets = tomllib.loads((root / "harness/targets.toml").read_text())["target"]
        self.assertEqual(set(targets), set(TARGETS.values()))
        for target in targets.values():
            self.assertEqual(target["tier"], 2)
            self.assertEqual(target["job"], "Runner bundles / build")

    def test_doctor_must_report_the_version_and_probe_git(self):
        from tools.runner_bundle import doctor_ok

        report = "runner: 0.2.0\ngit version 2.50\ndoctor: ok; no harness project here. Next: init"
        self.assertTrue(doctor_ok(report, "0.2.0"))
        self.assertFalse(doctor_ok("", "0.2.0"))
        self.assertFalse(doctor_ok(report, "0.1.0"))
        self.assertFalse(doctor_ok(report.replace("git version", "missing"), "0.2.0"))
        self.assertFalse(doctor_ok(report.replace("doctor: ok", "error"), "0.2.0"))

    def test_wrong_revision_leaves_no_bundle(self):
        result = self.run_bundle(sys.executable)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(b"runner-revision", result.stderr)
        self.assertFalse(self.bundle.exists())

    def test_unknown_platform_leaves_no_bundle(self):
        result = self.run_bundle(sys.executable, target="unknown")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(b"runner-platform", result.stderr)
        self.assertFalse(self.bundle.exists())

    def test_refuse_an_existing_directory(self):
        self.bundle.mkdir()
        (self.bundle / "marker").write_text("keep")
        result = self.run_bundle(sys.executable)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(b"runner-output", result.stderr)
        self.assertEqual((self.bundle / "marker").read_text(), "keep")

    def test_real_runner_round_trip(self):
        binary = os.environ.get("TEST_HARNESS_BINARY")
        if not binary:
            self.skipTest("set TEST_HARNESS_BINARY to the build from this checkout")
        revision = subprocess.check_output(
            ["git", "rev-parse", "HEAD"], text=True
        ).strip()
        target = os.environ["TEST_HARNESS_TARGET"]
        result = self.run_bundle(binary, revision, target)
        self.assertEqual(result.returncode, 0, result.stderr)
        info = json.loads((self.bundle / "manifest.json").read_text())
        self.assertEqual(info["revision"], revision)
        self.assertEqual(info["target"], target)
        self.assertEqual(
            info["binary_sha256"], hashlib.sha256(Path(binary).read_bytes()).hexdigest()
        )
        if sys.platform != "win32":
            pins = tomllib.loads((self.bundle / "pins.toml").read_text())
            self.assertEqual(pins["harness"]["runner_rev"], revision)
            (archive,) = self.bundle.glob("*.gz")
            digest = hashlib.sha256(archive.read_bytes()).hexdigest()
            self.assertEqual(archive.name, digest + ".gz")
            self.assertEqual(pins["ci"]["runner_archive"], "file:" + digest)
            self.assertEqual(
                pins["ci"]["runner_fingerprint"], info["runner_fingerprint"]
            )
        else:
            self.assertEqual(
                (self.bundle / "harness.exe").read_bytes(), Path(binary).read_bytes()
            )
        rows = (self.bundle / "SHA256SUMS").read_text().splitlines()
        self.assertEqual(
            [row.split("  ")[1] for row in rows],
            sorted(f.name for f in self.bundle.iterdir() if f.name != "SHA256SUMS"),
        )
        for row in rows:
            digest, name = row.split("  ")
            self.assertEqual(
                digest, hashlib.sha256((self.bundle / name).read_bytes()).hexdigest()
            )
