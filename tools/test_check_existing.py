"""Check the read-only adoption trial against the built runner."""

import json
import runpy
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


class UnitPaths(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name) / "existing project"
        self.root.mkdir()

    def mark(self, name):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("private-value")
        return path

    def invoke(self, expected, *options):
        result = subprocess.run(
            [sys.executable, "-I", "-B", SCRIPT, "--unit-paths", *options, self.root],
            capture_output=True, text=True, timeout=15, check=False,
        )
        output = result.stdout + result.stderr
        self.assertEqual(result.returncode, expected, output)
        self.assertNotIn("private", output)
        return output

    def test_find_both_split_paths_alongside_a_settings_error(self):
        self.mark("private apps/cart/package.json")
        self.mark("private api/orders/requirements.txt")
        self.mark("harness/quality.toml")
        before = {path: path.read_bytes() for path in self.root.rglob("*") if path.is_file()}
        output = self.invoke(1)
        self.assertEqual(output.count("(settings-unit-path)"), 2)
        self.assertIn("unit `1`", output)
        self.assertIn("unit `2`", output)
        self.assertIn("settings-format", output)
        self.assertEqual({path: path.read_bytes() for path in self.root.rglob("*") if path.is_file()}, before)

    def test_invalid_leaf_stops_init(self):
        self.mark("apps/private name/package.json")
        self.assertIn("settings-unit-name", self.invoke(1))

    def test_only_selected_units_with_a_folder_change_count(self):
        self.mark("package.json")
        self.mark("private apps/cart/package.json")
        self.mark("private libs/core/Cargo.toml")
        self.mark("api/orders/setup.cfg")
        self.mark("vendor/private name/package.json")
        self.assertIn("checked 2 units", self.invoke(0))

    def test_no_markers(self):
        self.assertIn("no pack markers", self.invoke(0))

    def test_linked_inputs_stop_the_trial(self):
        target = self.mark("private/package.json")
        link = self.root / "other"
        link.symlink_to(target.parent)
        self.assertIn("settings-unit-input", self.invoke(2))
        link.unlink()
        (self.root / "package.json").symlink_to(target)
        self.assertIn("settings-unit-input", self.invoke(2))

    def test_tab_inside_a_parent(self):
        self.mark("private\tapps/cart/package.json")
        self.assertIn("unit `1` (settings-unit-path)", self.invoke(1))

    def test_literal_separator_inside_a_parent(self):
        self.mark("private && apps/cart/package.json")
        self.assertIn("settings-unit-path", self.invoke(1))

    def write_runner(self, program):
        runner = self.root.parent / "runner"
        runner.write_text("#!/bin/sh\n" + program)
        runner.chmod(0o700)
        return runner

    def test_changed_marker_cannot_publish_a_result(self):
        marker = self.mark("private apps/cart/package.json")
        command = shlex.quote(str(ROOT / "runner/target/debug/harness"))
        runner = self.write_runner(shlex.join(["rm", str(marker)]) + f'\nexec {command} "$@"\n')
        output = self.invoke(2, "--runner", runner)
        self.assertIn("settings-changed", output)
        self.assertNotIn("settings-unit-path", output)

    def test_marker_limit(self):
        for index in range(4097):
            self.mark(f"apps/cart-{index}/package.json")
        self.assertIn("settings-unit-size", self.invoke(2))

    def test_limit_the_report_and_give_the_total(self):
        for index in range(8):
            self.mark(f"private apps/cart-{index}/package.json")
        output = self.invoke(1)
        self.assertIn("8 affected units", output)
        self.assertLessEqual(len(output.splitlines()), 14)
        self.assertEqual(output.count("(settings-unit-path)"), 5)
        for index in range(1, 6):
            self.assertIn(f"unit `{index}` (settings-unit-path)", output)
        self.assertNotIn("unit `6`", output)

    def test_invalid_generated_data_stops_the_trial(self):
        self.mark("apps/orders/setup.py")
        runner = self.write_runner(
            "mkdir harness\necho 'unit = {}' > harness/project.toml\n"
            "echo '[ci]' >> harness/project.toml\necho 'setup = []' >> harness/project.toml\n"
        )
        self.assertIn("settings-unit-output", self.invoke(2, "--runner", runner))

    def test_trial_must_preserve_different_parent_names(self):
        # Supply distinct paths even when the host cannot store both source folders.
        trial = runpy.run_path(str(SCRIPT))
        markers = {Path("apps/cart/requirements.txt"), Path("Apps/cart/package.json")}
        with TemporaryDirectory(dir="/tmp") as work:
            (Path(work) / "Apps").mkdir()
            if (Path(work) / "apps").exists():
                with self.assertRaisesRegex(trial["TrialError"], "settings-unit-copy"):
                    trial["check_units"](trial["RUNNER"], markers, trial["marker_names"]())
            else:
                result = trial["check_units"](trial["RUNNER"], markers, trial["marker_names"]())
                self.assertIn("settings-unit-name", str(result))

    def test_no_project_from_the_selected_runner(self):
        self.mark("apps/orders/setup.py")
        runner = self.write_runner("exit 0\n")
        self.assertIn("settings-unit-output", self.invoke(2, "--runner", runner))


if __name__ == "__main__":
    unittest.main()
