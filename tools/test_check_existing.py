"""Check the read-only adoption trial against the built runner."""

import json
import shlex
import shutil
import subprocess
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "tools/check_existing.py"


class ExistingSettings(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name) / "existing project"
        self.settings = self.root / "harness"
        self.settings.mkdir(parents=True)

    def invoke(self, expected):
        result = subprocess.run(
            [sys.executable, "-B", SCRIPT, self.root], cwd=ROOT, timeout=15,
            capture_output=True, text=True, check=False,
        )
        output = result.stdout + result.stderr
        self.assertEqual(result.returncode, expected, output)
        self.assertNotIn("private-value", output)
        return output

    def test_find_both_conflicts_and_read_the_valid_file(self):
        files = {
            "tools.toml": b'[deb]\nname = "private-value"\n',
            "gates.toml": (b'version = 1\n[repo]\ndefault_branch = "main"\n[[fast]]\nid = "slow"\nprogram = "example"\n'
                           b'timeout_s = 4500\nparser = "exit-code"\nmeasure = "QM-38"\n'),
            "quality.toml": b"version = 1\n",
        }
        for name, data in files.items():
            (self.settings / name).write_bytes(data)
        output = self.invoke(1)
        self.assertIn("harness/tools.toml:1", output)
        self.assertIn("harness/gates.toml:5", output)
        self.assertIn("parsed harness/quality.toml", output)
        self.assertIn("help:", output)
        self.assertEqual({f.name: f.read_bytes() for f in self.settings.iterdir()}, files)
        self.assertEqual(list(self.root.iterdir()), [self.settings])

    def test_absence_is_explicit_and_requires_a_real_project_root(self):
        self.assertIn("no retained settings", self.invoke(0))
        self.settings.rmdir()
        self.assertIn("no retained settings", self.invoke(0))
        self.root.rmdir()
        self.assertIn("settings-root", self.invoke(2))

    def test_missing_and_linked_inputs_are_different(self):
        file = self.settings / "quality.toml"
        file.symlink_to("absent")
        self.assertIn("settings-input", self.invoke(2))
        file.unlink()
        (self.root / "other").write_text("version = 1\n")
        file.symlink_to("../other")
        self.assertIn("settings-input", self.invoke(2))
        file.unlink()
        self.settings.rename(self.root / "actual")
        self.settings.symlink_to("actual", target_is_directory=True)
        self.assertIn("settings-input", self.invoke(2))

    def test_reject_large_or_non_regular_files(self):
        file = self.settings / "tools.toml"
        file.write_bytes(b"[tool]\n" + b" " * (1024 * 1024))
        self.assertIn("settings-size", self.invoke(2))
        file.unlink()
        file.mkdir()
        self.assertIn("settings-input", self.invoke(2))

    def substitute(self, program):
        template = self.root.parent / "template"
        script = template / "tools/check_existing.py"
        script.parent.mkdir(parents=True)
        shutil.copyfile(SCRIPT, script)
        runner = template / "runner/target/debug/harness"
        runner.parent.mkdir(parents=True)
        runner.write_text("#!/bin/sh\n" + program)
        runner.chmod(0o700)
        result = subprocess.run(
            [sys.executable, "-B", script, self.root], timeout=10,
            capture_output=True, text=True, check=False,
        )
        self.assertEqual(result.returncode, 2, result.stdout)
        return result.stdout

    def test_silent_command_cannot_confirm_a_file(self):
        (self.settings / "tools.toml").write_text("[tool]\n")
        output = self.substitute("exit 0\n")
        self.assertIn("settings-control", output)
        self.assertNotIn("parsed", output)

    def test_invalid_quality_and_repair(self):
        (self.settings / "quality.toml").write_text("version = 1\nprivate-value = 2\n")
        self.assertIn("harness/quality.toml:2", self.invoke(1))
        (self.settings / "quality.toml").write_text("version = 1\n")
        self.assertIn("parsed harness/quality.toml", self.invoke(0))

    def test_project_program_named_like_the_builtin_does_not_run(self):
        marker = self.root / "program ran"
        (self.settings / "gates.toml").write_text(
            'version = 1\n[repo]\ndefault_branch = "main"\n[[fast]]\nid = "agents-md"\n'
            f'program = "touch"\nargs = [{json.dumps(str(marker), ensure_ascii=False)}]\ntimeout_s = 5\n'
            'parser = "exit-code"\nmeasure = "QM-38"\n'
        )
        (self.settings / "quality.toml").write_text("version = 1\n")
        output = self.invoke(0)
        self.assertIn("parsed harness/gates.toml", output)
        self.assertIn("parsed harness/quality.toml", output)
        self.assertFalse(marker.exists())

    def test_change_during_read_cannot_publish_a_success(self):
        target = self.settings / "tools.toml"
        target.write_text("[tool]\n")
        command = shlex.join([
            str(ROOT / "runner/target/debug/harness"), "init", "--name", "sample", "--packs", "core",
            "--vcs", "none", "--layout", "folder", "--from", str(ROOT), "--yes",
        ])
        output = self.substitute(f'echo "[other]" > {shlex.quote(str(target))}\nexec {command}\n')
        self.assertIn("settings-changed", output)
        self.assertNotIn("parsed", output)

    def test_allow_diagnostics_at_the_limit(self):
        (self.settings / "tools.toml").write_text("[tool]\n")
        output = self.substitute("dd if=/dev/zero bs=4096 count=1 >&2 2>/dev/null\nexit 0\n")
        self.assertIn("settings-control", output)
        self.assertNotIn("parsed", output)

    def test_limit_noisy_diagnostics_during_execution(self):
        (self.settings / "tools.toml").write_text("[tool]\n")
        output = self.substitute("dd if=/dev/zero bs=4097 count=1 >&2 2>/dev/null\nexit 0\n")
        self.assertIn("settings-diagnostic", output)
        self.assertNotIn("parsed", output)

    def test_trial_uses_the_selected_runner(self):
        (self.settings / "tools.toml").write_text("[tool]\n")
        runner = self.root.parent / "runner path"
        runner.write_text("#!/bin/sh\nexit 0\n")
        runner.chmod(0o700)
        result = subprocess.run(
            [sys.executable, "-I", "-B", SCRIPT, "--runner", runner, self.root],
            capture_output=True, text=True, timeout=10, check=False,
        )
        self.assertEqual(result.returncode, 2)
        self.assertIn("settings-control", result.stdout)


if __name__ == "__main__":
    unittest.main()
