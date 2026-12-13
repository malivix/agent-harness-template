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


class RetainedSteps(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.settings = self.root / "harness"
        self.settings.mkdir()
        self.gates = self.settings / "gates.toml"
        self.tools = self.settings / "tools.toml"
        self.header = 'version = 1\n[repo]\ndefault_branch = "main"\n'
        self.tools.write_text(
            '[tool.private-value]\nversion = "1.2.3"\nsource = "https://example.invalid"\n'
            'ci_only = true\n'
        )

    def make_step(self, tier, number, *, key="private-value", timeout=1, is_deferred=False):
        marker = json.dumps(str(self.root / "executed"), ensure_ascii=False)
        return (
            f'[[{tier}]]\nid = "private-value-{number}"\nprogram = "touch"\n'
            f'args = [{marker}]\ntool = "{key}"\ntimeout_s = {timeout}\n'
            f'defer_to_ci = {str(is_deferred).lower()}\nparser = "exit-code"\nmeasure = "QM-38"\n'
        )

    def invoke(self, expected, *options, is_step_settings_enabled=True):
        before = {path: path.read_bytes() for path in self.settings.iterdir()}
        flags = ["--step-settings"] if is_step_settings_enabled else []
        result = subprocess.run(
            [sys.executable, "-I", "-B", SCRIPT, *flags, *options, self.root],
            text=True, capture_output=True, timeout=15, check=False,
        )
        output = result.stdout + result.stderr
        self.assertNotIn("private-value", output)
        self.assertNotIn(str(self.root), output)
        self.assertEqual(result.returncode, expected, output)
        self.assertEqual(before, {path: path.read_bytes() for path in self.settings.iterdir()})
        self.assertFalse((self.root / "executed").exists())
        return output

    def test_preview_fills_only_missing_files_and_keeps_local_overrides(self):
        self.tools.write_text('[tool.lychee]\nversion = "0.0.1"\nsource = "https://private-value.invalid"\n')
        output = self.invoke(0, "--preview-packs", "core")
        self.assertIn("preview supplies `gates.toml`", output)
        self.assertNotIn("preview supplies `tools.toml`", output)
        self.assertIn("checked 1 tool reference", output)
        self.assertIn("tool row `1` differs in `source`, `version` (settings-override)", output)
        self.assertNotIn("0.0.1", output)
        self.assertNotIn("unavailable", output)

    def test_preview_ignores_explicit_defaults_and_counts_only_shared_keys(self):
        import tomllib

        pack = tomllib.loads((ROOT / "packs/python/pack.toml").read_text())
        ruff = next(tool for tool in pack["tools"] if tool["name"] == "ruff")
        self.tools.write_text(
            self.tools.read_text()
            + f'[tool.ruff]\nversion = "{ruff["version"]}"\nsource = "{ruff["source"]}"\n'
            + 'install = "pypi"\npackage = "ruff"\nci_only = false\nversion_args = ["--version"]\n'
        )
        output = self.invoke(1, "--preview-packs", "go,python")
        self.assertIn("compared 1 shared tool row", output)
        self.assertNotIn("settings-override", output)
        self.assertIn("settings-pin", output)
        self.tools.write_text(self.tools.read_text().replace('package = "ruff"', 'package = "private-value"'))
        self.assertIn("tool row `2` differs in `package` (settings-override)", self.invoke(1, "--preview-packs", "python"))

    def test_preview_requires_all_pack_names_and_all_three_generated_files(self):
        for names in ("", "go,,rust", "unknown-pack"):
            with self.subTest(names=names):
                self.assertIn("settings-preview", self.invoke(2, "--preview-packs", names))

        runner = self.root / "empty-runner"
        runner.write_text("#!/bin/sh\nexit 0\n")
        runner.chmod(0o700)
        self.assertIn("settings-preview", self.invoke(2, "--preview-packs", "go", "--runner", runner))

    def test_preview_standalone_checks_retained_gates_and_generated_pins(self):
        self.tools.unlink()
        self.gates.write_text(self.header + self.make_step("fast", 1, key="pip-audit"))
        output = self.invoke(1, "--preview-packs", "python", is_step_settings_enabled=False)
        self.assertIn("tier `fast` step `1` (settings-ci-only)", output)
        self.assertIn("preview supplies `tools.toml`", output)

    def test_preview_refuses_unrecognized_tool_fields_without_disclosing_them(self):
        runner = self.root / "different-reader"
        binary = shlex.quote(str(ROOT / "runner/target/debug/harness"))
        runner.write_text(
            "#!/bin/sh\n"
            f'{binary} "$@" || exit $?\n'
            'if test "$5" = go; then\n'
            "  echo '[tool.private-value]' >> harness/tools.toml\n"
            "  echo 'version = \"1.2.3\"' >> harness/tools.toml\n"
            "  echo 'source = \"https://private-value.invalid\"' >> harness/tools.toml\n"
            "  echo 'private-value = true' >> harness/tools.toml\n"
            "fi\n"
        )
        runner.chmod(0o700)
        self.assertIn("settings-preview", self.invoke(2, "--preview-packs", "go", "--runner", runner))

    def test_preview_counts_steps_for_existing_python_code_in_the_correct_unit(self):
        self.tools.write_text('[tool.lychee]\nversion = "0.0.1"\nsource = "https://example.invalid"\n')
        source = self.root / "private-value.py"
        source.write_text("raise SystemExit(7)")
        output = self.invoke(1, "--preview-packs", "python")
        self.assertIn("tier `fast` step `3` (settings-pin)", output)
        self.assertIn("(`4` total)", output)

        for unit in ("api", "ui"):
            (self.root / unit).mkdir()
            (self.root / unit / "requirements.txt").touch()
        source.rename(self.root / "api" / source.name)
        cache = self.root / "ui" / "build"
        cache.mkdir()
        (cache / "CACHEDIR.TAG").touch()
        (cache / "cached.py").touch()
        self.assertIn("(`7` total)", self.invoke(1, "--preview-packs", "python"))

    def test_preview_requires_each_generated_file_even_with_a_local_copy(self):
        runner = self.root / "partial"
        for name in ("gates.toml", "tools.toml", "quality.toml"):
            with self.subTest(name=name):
                runner.write_text(
                    "#!/bin/sh\nmkdir harness\ntouch harness/gates.toml harness/tools.toml harness/quality.toml\n"
                    f"rm harness/{name}\n"
                )
                runner.chmod(0o700)
                output = self.invoke(2, "--preview-packs", "go", "--runner", runner)
                self.assertIn("incomplete pack settings (settings-preview)", output)

    def test_preview_keeps_retained_quality_and_ignores_unused_generated_gates(self):
        self.gates.write_text(self.header)
        quality = self.settings / "quality.toml"
        quality.write_text("version = 1\n")
        runner = self.root / "other-reader"
        binary = shlex.quote(str(ROOT / "runner/target/debug/harness"))
        runner.write_text(
            "#!/bin/sh\n"
            f'{binary} "$@" || exit $?\n'
            'if test "$5" = go; then echo "[invalid" > harness/gates.toml; fi\n'
        )
        runner.chmod(0o700)
        output = self.invoke(0, "--preview-packs", "go", "--runner", runner)
        self.assertNotIn("preview supplies", output)
        quality.unlink()
        self.assertIn("preview supplies `quality.toml`", self.invoke(0, "--preview-packs", "go"))

    def test_preview_keeps_the_case_of_a_marker_that_can_also_be_code(self):
        (self.root / "SETUP.PY").touch()
        self.tools.write_text('[tool.lychee]\nversion = "0.0.1"\nsource = "https://example.invalid"\n')
        output = self.invoke(1, "--preview-packs", "python")
        self.assertIn("(`3` total)", output)
        self.assertNotIn("tier `fast` step `3` (settings-pin)", output)

    def test_preview_keeps_excluded_setup_files_out_of_the_source_count(self):
        (self.root / "requirements.txt").touch()
        self.tools.write_text('[tool.lychee]\nversion = "0.0.1"\nsource = "https://example.invalid"\n')
        cache = self.root / "build"
        cache.mkdir()
        (cache / "CACHEDIR.TAG").touch()
        (cache / "setup.py").touch()
        nested = self.root / "other"
        (nested / "harness").mkdir(parents=True)
        (nested / "harness/project.toml").touch()
        (nested / "setup.py").touch()
        output = self.invoke(1, "--preview-packs", "python")
        self.assertIn("(`3` total)", output)

        conflict = self.root / "sample.py"
        conflict.mkdir()
        (conflict / "go.mod").touch()
        (self.root / "app.py").touch()
        self.assertIn("(`4` total)", self.invoke(1, "--preview-packs", "python"))

    def test_check_pins_in_each_tier_and_repeat_after_repair(self):
        tiers = ("fast", "full", "scheduled")
        self.gates.write_text(self.header + "".join(
            self.make_step(tier, 1, is_deferred=True) + self.make_step(tier, 2, key="missing")
            + self.make_step(tier, 3) for tier in tiers
        ))
        output = self.invoke(1)
        for tier in tiers:
            self.assertIn(f"tier `{tier}` step `2` (settings-pin)", output)
            self.assertIn(f"tier `{tier}` step `3` (settings-ci-only)", output)
        self.assertNotIn("step `1` ", output)
        self.tools.write_text(
            self.tools.read_text().replace("true", "false")
            + '[tool.missing]\nversion = "1.2.3"\nsource = "https://example.invalid"\n'
        )
        self.assertIn("checked 9 tool references", self.invoke(0, "--unit-paths"))

    def test_require_deferral_when_the_field_is_absent(self):
        step = self.make_step("fast", 1, is_deferred=True)
        self.gates.write_text(self.header + step.replace("defer_to_ci = true\n", ""))
        self.assertNotIn("defer_to_ci", self.gates.read_text())
        output = self.invoke(1)
        self.assertIn("tier `fast` step `1` (settings-ci-only)", output)
        self.assertNotIn("(settings-pin)", output)
        self.gates.write_text(self.header + step)
        self.assertIn("checked 1 tool reference", self.invoke(0))

    def test_count_only_unsupported_top_level_keys(self):
        compare = runpy.run_path(str(SCRIPT))["compare_steps"]
        gates = {"fast": [{"tool": "example"}]}
        tools = {"tool": {"example": {"ci_only": False}}}
        self.assertEqual(compare(gates, tools).unsupported_keys, 0)
        tools.update({"other": {"key": "private-value"}, "list": [{}, {}]})
        self.assertEqual(compare(gates, tools).unsupported_keys, 2)

    def test_show_all_timeouts_and_unknown_tool_keys_after_runner_rejection(self):
        self.gates.write_text(self.header + "".join(
            self.make_step("scheduled", i, timeout=seconds, is_deferred=True)
            for i, seconds in enumerate([3600, 3601, 4500], 1)
        ))
        self.tools.write_text(self.tools.read_text() + '[[private-value]]\n[other]\n')
        output = self.invoke(1)
        self.assertEqual(output.count("(settings-format)"), 2)
        self.assertEqual(output.count("(settings-step-timeout)"), 2)
        self.assertIn("tier `scheduled` step `2` (settings-step-timeout)", output)
        self.assertIn("tier `scheduled` step `3` (settings-step-timeout)", output)
        self.assertIn("`2` unsupported top-level keys", output)
        self.assertNotIn("step `1` ", output)

    def test_limit_with_one_deferred_step_and_a_pin(self):
        self.gates.write_text(self.header + self.make_step("fast", 1, is_deferred=True, timeout=3600))
        self.assertIn("checked 1 tool reference\n", self.invoke(0))

    def test_incomplete_if_python_rejects_an_accepted_file(self):
        trial = runpy.run_path(str(SCRIPT))
        with self.assertRaisesRegex(trial["TrialError"], "settings-step-input") as caught:
            trial["read_retained_tables"]({"gates.toml": b"[private-value\n"}, {"gates.toml": None})
        self.assertNotIn("private-value", str(caught.exception))

    def test_step_number_includes_builtin_checks(self):
        self.gates.write_text(
            self.header + '[[full]]\nid = "links"\ncheck = "links"\n'
            + self.make_step("full", 1, key="missing")
        )
        self.assertIn("tier `full` step `2` (settings-pin)", self.invoke(1))

    def test_absent_files_are_not_missing_pins(self):
        self.gates.write_text(self.header + self.make_step("fast", 1))
        self.tools.unlink()
        self.assertIn("no retained `tools.toml`", self.invoke(0))
        self.gates.unlink()
        self.assertIn("no retained `gates.toml`", self.invoke(0))

    def test_invalid_toml_does_not_hide_the_other_file(self):
        self.gates.write_text("[private-value\n")
        self.tools.write_text("[private-value]\n")
        output = self.invoke(1)
        self.assertIn("settings-format", output)
        self.assertIn("`1` unsupported top-level key", output)
        self.assertNotIn("checked", output)

    def test_keep_only_five_examples_per_problem_while_counting_all(self):
        checker = runpy.run_path(str(SCRIPT))
        steps = {"full": [{"tool": "missing", "timeout_s": 4500}] * 8192}
        comparison = checker["compare_steps"](steps, {"tool": {}})
        self.assertEqual(comparison.references, 8192)
        for kind in ("pin", "step-timeout"):
            self.assertEqual(len(comparison.findings[kind]), 5)
            self.assertEqual(comparison.findings[kind][-1], "tier `full` step `5`")
            self.assertEqual(comparison.totals[kind], 8192)

    def test_compare_accepted_pack_layout_without_decoding_the_whole_file(self):
        class GateBytes(bytes):
            def decode(self, *args, **kwargs):
                raise AssertionError("decoded all gates at once")

        checker = runpy.run_path(str(SCRIPT))
        steps = self.make_step("fast", 1) + self.make_step("scheduled", 2)
        inputs = {"gates.toml": GateBytes(self.header + steps, "utf-8"), "tools.toml": self.tools.read_bytes()}
        _, available, comparison = checker["inspect_settings"](inputs, dict.fromkeys(inputs))
        self.assertEqual(available, set(inputs))
        self.assertEqual(comparison.references, 2)
        self.assertEqual(comparison.findings["ci-only"], ["tier `fast` step `1`", "tier `scheduled` step `1`"])

    def test_compare_a_pin_before_decoding_the_last_block(self):
        lookups = []

        class Pins(dict):
            def get(self, key, default=None):
                lookups.append(key)
                return super().get(key, default)

        checker = runpy.run_path(str(SCRIPT))
        steps = self.make_step("fast", 1, key="first") + "[[full]]\ninvalid = [\n"
        with self.assertRaises(ValueError):
            checker["compare_steps"]((self.header + steps).encode(), {"tool": Pins()}, checker["read_ordered_steps"])
        self.assertEqual(lookups, ["first"])

    def test_compare_ordered_steps_before_reading_the_tail(self):
        checker = runpy.run_path(str(SCRIPT))
        steps = self.make_step("fast", 1) + self.make_step("fast", 2) + self.make_step("full", 3)
        data = (self.header + steps + "[[scheduled]]\ninvalid = [\n").encode()
        reader = checker["read_ordered_steps"](data)
        for expected in (("fast", 1), ("fast", 2), ("full", 1)):
            self.assertEqual(next(reader)[:2], expected)
        with self.assertRaises(ValueError):
            next(reader)
        with self.assertRaisesRegex(checker["TrialError"], "settings-step-input"):
            checker["inspect_settings"]({"gates.toml": data}, {"gates.toml": None})

    def test_preserve_tier_order_and_multiline_arguments(self):
        step = self.make_step("scheduled", 1, key="missing")
        step = step.replace('args = [', 'args = ["""text\n[[full]]\nprivate-value""", ')
        self.gates.write_text(self.header + step + self.make_step("fast", 2, key="missing"))
        output = self.invoke(1)
        self.assertNotIn("settings-format", output)
        self.assertNotIn("tier `full`", output)
        self.assertLess(output.index("tier `fast` step `1`"), output.index("tier `scheduled` step `1`"))
        self.assertIn("(`2` total)", output)

    def test_reject_duplicate_ids_and_discard_a_partial_comparison(self):
        step = self.make_step("fast", 1, key="missing")
        self.gates.write_text(self.header + step * 2)
        output = self.invoke(1)
        self.assertIn("settings-format", output)
        self.assertNotIn("checked", output)
        self.gates.write_text(self.header + step + "[[full]]\ninvalid = [\n")
        output = self.invoke(1)
        self.assertIn("settings-format", output)
        self.assertIn("unreadable `gates.toml`", output)
        self.assertNotIn("settings-pin", output)

    def test_restart_after_a_late_change_of_tier_order_or_header_format(self):
        for heading in ("[[fast]]", "[[ fast ]] # local"):
            with self.subTest(heading=heading):
                earlier = self.make_step("full", 1, key="missing")
                later = self.make_step("fast", 2, key="missing").replace("[[fast]]", heading)
                self.gates.write_text(self.header + earlier + later)
                output = self.invoke(1)
                self.assertNotIn("settings-format", output)
                self.assertIn("(`2` total)", output)
                self.assertLess(output.index("tier `fast` step `1`"), output.index("tier `full` step `1`"))

    def test_count_all_conflicts_and_limit_each_kind(self):
        self.gates.write_text(self.header + "".join(
            self.make_step("full", i, key="missing") for i in range(1, 65)
        ))
        output = self.invoke(1)
        self.assertIn("(`64` total)", output)
        self.assertEqual(output.count("(settings-pin)"), 5)
        self.assertNotIn("step `6` ", output)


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
