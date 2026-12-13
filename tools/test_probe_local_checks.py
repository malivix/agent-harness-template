"""Keep example commands inside their disposable project."""

import json
import os
import subprocess
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

if __package__:
    from . import probe_local_checks as probe
else:
    import probe_local_checks as probe


class InstructionTest(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.project = Path(folder.name).resolve() / "project"
        self.template = self.project.parent / "template"
        self.name = Path(".claude/rules/docs.md")
        self.rule = self.project / self.name
        self.source = self.template / self.name
        for file in (self.rule, self.source):
            file.parent.mkdir(parents=True)
            file.write_text("Local documentation rules.\n")
        for group in ("agents", "skills"):
            (self.project / ".agents" / group).mkdir(parents=True)
            (self.project / ".claude" / group).symlink_to(f"../.agents/{group}")
        probe.check_contents(self.project, self.template, {self.name})

    def test_absolute_link_back_to_the_checkout_is_invalid(self):
        link = self.project / ".claude/skills"
        link.unlink()
        link.symlink_to(self.project / ".agents/skills")
        with self.assertRaisesRegex(AssertionError, "relative link"):
            probe.check_contents(self.project, self.template, {self.name})

    def test_link_to_the_same_content_is_not_a_rule_file(self):
        self.rule.unlink()
        self.rule.symlink_to(self.source)
        with self.assertRaisesRegex(AssertionError, "regular file"):
            probe.check_contents(self.project, self.template, {self.name})

    def test_directory_is_not_a_rule_file(self):
        self.rule.unlink()
        self.rule.mkdir()
        (self.rule / "note.txt").touch()
        with self.assertRaisesRegex(AssertionError, "regular file"):
            probe.check_contents(self.project, self.template, {self.name})


class LocalChecksTest(unittest.TestCase):
    def test_inherited_settings_cannot_redirect_the_sync(self):
        with TemporaryDirectory() as test, TemporaryDirectory() as other:
            overrides = dict.fromkeys(
                (
                    "UV_PROJECT_ENVIRONMENT",
                    "UV_PROJECT",
                    "UV_DIRECTORY",
                    "VIRTUAL_ENV",
                    "UV_CONFIG_FILE",
                    "MAKEFLAGS",
                    "MAKEFILES",
                    "PYTHONPATH",
                ),
                other,
            )
            root = Path(test).resolve()
            driver = (
                "import sys; from pathlib import Path; from probe_local_checks import run; "
                "print(run(Path(sys.argv[1]), sys.executable, '-I', '-c', sys.argv[2]))"
            )
            report = "import json, os; print(json.dumps(dict(os.environ)))"
            result = subprocess.run(
                [sys.executable, "-B", "-c", driver, str(root), report],
                cwd=Path(__file__).resolve().parent,
                env={"PATH": os.environ["PATH"], **overrides},
                capture_output=True,
                text=True,
                timeout=10,
                check=True,
            )
            env = json.loads(result.stdout)
            self.assertEqual(env["UV_PROJECT_ENVIRONMENT"], str(root / ".venv"))
            self.assertFalse(
                set(overrides).intersection(env) - {"UV_PROJECT_ENVIRONMENT"}
            )
            self.assertEqual(env["UV_OFFLINE"], "1")
            self.assertEqual(env["UV_NO_CONFIG"], "1")
