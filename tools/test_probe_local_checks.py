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


class IndexRecoveryTest(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.file = "plan[1] local.md"
        self.path = self.root / self.file
        self.original = b"First decision.\n"
        probe.run(self.root, *probe.GIT_INIT)
        self.path.write_bytes(self.original)

    def stage(self, *options):
        probe.run(self.root, *probe.GIT_LITERAL, "add", *options, "--", self.file)
        self.path.unlink()

    def test_unrelated_staging_keeps_an_executable_copy_valid(self):
        self.stage("--chmod=+x")
        before = probe.read_recovery_entry(self.root, self.file)
        self.assertEqual(before.mode.value, "100755")
        (self.root / "other.md").write_text("Separate change.")
        probe.run(self.root, "git", "add", "--", "other.md")
        probe.run(self.root, *probe.RESTORE_FILE, self.file)
        probe.check_recovered(self.root, self.file, before, self.original)
        self.assertEqual(self.path.read_bytes(), self.original)
        self.assertEqual(self.path.stat().st_mode & 0o100, 0o100)

    def test_mode_change_is_visible_with_matching_content(self):
        self.stage()
        before = probe.read_recovery_entry(self.root, self.file)
        self.path.write_bytes(self.original)
        self.stage("--chmod=+x")
        probe.run(self.root, *probe.RESTORE_FILE, self.file)
        self.assertEqual(self.path.read_bytes(), self.original)
        with self.assertRaisesRegex(AssertionError, "index changed"):
            probe.check_recovered(self.root, self.file, before, self.original)

    def test_empty_blob_has_no_recoverable_content(self):
        self.path.write_bytes(b"")
        self.stage()
        with self.assertRaisesRegex(AssertionError, "empty staged file"):
            probe.read_recovery_entry(self.root, self.file)

    def test_conflict_requires_resolution(self):
        self.stage()
        tree = probe.run(self.root, "git", "write-tree").strip()
        self.path.write_bytes(b"Our decision.\n")
        self.stage()
        ours = probe.run(self.root, "git", "write-tree").strip()
        self.path.write_bytes(b"Their decision.\n")
        self.stage()
        theirs = probe.run(self.root, "git", "write-tree").strip()
        probe.run(self.root, "git", "read-tree", ours)
        probe.run(self.root, "git", "read-tree", "-m", tree, ours, theirs)
        with self.assertRaisesRegex(AssertionError, "unresolved conflict"):
            probe.read_recovery_entry(self.root, self.file)

    def test_intent_to_add_has_no_saved_content(self):
        self.stage("--intent-to-add")
        with self.assertRaisesRegex(AssertionError, "intent to add"):
            probe.read_recovery_entry(self.root, self.file)

    def test_link_to_the_original_is_not_a_regular_copy(self):
        self.stage()
        before = probe.read_recovery_entry(self.root, self.file)
        source = self.root / "source"
        source.write_bytes(self.original)
        self.path.symlink_to(source)
        with self.assertRaisesRegex(AssertionError, "file type"):
            probe.check_recovered(self.root, self.file, before, self.original)

    def test_index_link_is_not_a_regular_entry(self):
        self.path.unlink()
        self.path.symlink_to("source")
        self.stage()
        with self.assertRaisesRegex(AssertionError, "staged link"):
            probe.read_recovery_entry(self.root, self.file)

    def test_execute_bit_differs_only_in_the_working_copy(self):
        self.stage()
        before = probe.read_recovery_entry(self.root, self.file)
        probe.run(self.root, *probe.RESTORE_FILE, self.file)
        self.path.chmod(0o755)
        with self.assertRaisesRegex(AssertionError, "file type"):
            probe.check_recovered(self.root, self.file, before, self.original)

    def test_changed_content_with_the_same_length(self):
        self.stage()
        before = probe.read_recovery_entry(self.root, self.file)
        self.path.write_bytes(b"Later decision.\n")
        self.stage()
        probe.run(self.root, *probe.RESTORE_FILE, self.file)
        self.assertEqual(self.path.stat().st_size, len(self.original))
        with self.assertRaisesRegex(AssertionError, "index changed"):
            probe.check_recovered(self.root, self.file, before, self.original)

    def test_index_returns_to_the_first_version_after_copy(self):
        original_id = probe.run(
            self.root, "git", "hash-object", "--no-filters", "--", self.file
        ).strip()
        self.stage()
        before = probe.read_recovery_entry(self.root, self.file)
        self.path.write_bytes(b"Later decision.\n")
        self.stage()
        probe.run(self.root, *probe.RESTORE_FILE, self.file)
        probe.run(
            self.root,
            "git",
            "update-index",
            "--cacheinfo",
            "100644",
            original_id,
            self.file,
        )
        self.assertEqual(probe.read_recovery_entry(self.root, self.file), before)
        with self.assertRaisesRegex(AssertionError, "content differs"):
            probe.check_recovered(self.root, self.file, before, self.original)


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
