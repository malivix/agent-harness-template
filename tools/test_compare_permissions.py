"""Check the project settings comparison before an installation is adopted."""

import json
import os
import subprocess
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

if __package__:
    from .check_existing import FILE_BYTES, INIT, RUNNER, run
    from .compare_permissions import compare_rules
else:
    from check_existing import FILE_BYTES, INIT, RUNNER, run
    from compare_permissions import compare_rules

TOOL = Path(__file__).with_name("compare_permissions.py")
PRIVATE = "private-test-value"


class PermissionComparison(unittest.TestCase):
    def setUp(self):
        work = TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.before = Path(work.name) / "before"
        self.after = Path(work.name) / "after"
        self.original = self.before / ".claude/settings.json"
        self.candidate = self.after / ".claude/settings.json"
        for path in (self.original, self.candidate):
            path.parent.mkdir(parents=True)
            path.write_text('{"permissions":{}}')

    def compare(self, expected, error=None):
        result = subprocess.run(
            [sys.executable, "-B", TOOL, self.before, self.after],
            capture_output=True, check=False, text=True, timeout=5,
        )
        self.assertNotIn(PRIVATE, result.stdout + result.stderr)
        self.assertEqual(result.returncode, expected, result)
        if expected == 2:
            self.assertEqual(result.stdout, "")
            self.assertIn("help:", result.stderr)
            if error:
                self.assertIn(error, result.stderr)
        return result.stdout

    def test_equal_counts_hide_replacements(self):
        for path, action in ((self.original, "first"), (self.candidate, "second")):
            path.write_text(json.dumps({"permissions": {
                "ask": [action, PRIVATE], "deny": [PRIVATE, action], "allow": [action]}}))
        output = self.compare(1)
        for label in ("ask", "deny", "allow"):
            self.assertIn(f"{label} removed 1", output)
            self.assertIn(f"{label} added 1", output)
        self.assertIn("deny removed 1 at 2", output)

    def test_order_and_duplicate_counts(self):
        self.original.write_text('{"permissions":{"ask":["a","a","b"]}}')
        self.candidate.write_text('{"permissions":{"ask":["b","a"]}}')
        self.assertIn("ask removed 1 at 2", self.compare(1))
        self.candidate.write_text('{"permissions":{"ask":["b","a","a"]}}')
        self.assertIn("ask order changed", self.compare(1))

    def test_inspect_other_settings_without_disclosing_them(self):
        self.original.write_text(json.dumps({
            "hooks": {"Stop": [{"command": PRIVATE}]},
            "permissions": {"defaultMode": PRIVATE}, "env": {PRIVATE: True}}))
        self.candidate.write_text(json.dumps({"env": {PRIVATE: 1}}))
        report = self.compare(1)
        for section in ("hooks", "other permissions", "other settings"):
            self.assertIn(f"{section} changed", report)

    def test_stable_input_with_different_formatting(self):
        self.original.write_text('\ufeff{"permissions":{"ask":["x"]},"other":2}')
        self.candidate.write_text('{ "other": 2, "permissions": {"ask": ["x"]} }')
        self.assertIn("settings match", self.compare(0))

    def test_bounded_report(self):
        self.original.write_text(json.dumps({"permissions": {"ask": [PRIVATE] * 10000}}))
        output = self.compare(1)
        self.assertIn("ask removed 10000 at 1, 2, 3, 4, 5", output)
        self.assertLess(len(output), 500)

    def test_reject_ambiguous_input(self):
        for data in (b"", b"[]", b"\xff", b'{"a":1,"a":1}', b'{"x":NaN}',
                     b'{"permissions":null}', b'{"permissions":{"ask":"private-test-value"}}',
                     b'{"permissions":{"deny":[1]}}', b'{"permissions":{"allow":[" "]}}',
                     b'{"permissions":{"deny":[],"deny":[]}}', b" " * FILE_BYTES + b"{}"):
            with self.subTest(length=len(data)):
                self.original.write_bytes(data)
                self.compare(2)

    def test_reorder_with_replacements(self):
        for old, new in ((["a", "b"], ["b", "a"]), (["a", "b", "c"], ["b", "a", "d"])):
            changes = list(compare_rules("ask", {"ask": old}, {"ask": new}))
            self.assertIn("ask order changed 2 at 1, 2", changes)
        inserted = list(compare_rules("ask", {"ask": ["a", "b"]}, {"ask": ["c", "a", "b"]}))
        self.assertEqual(inserted, ["ask added 1 at 1"])

    def test_refuse_missing_linked_and_special_files(self):
        separate = self.before.parent / "third/settings.json"
        separate.parent.mkdir()
        separate.write_text('{"permissions":{"ask":["x"]}}')
        self.candidate.unlink()
        self.compare(2)
        self.candidate.symlink_to(separate)
        self.compare(2, "settings-read")
        self.candidate.unlink()
        os.mkfifo(self.candidate)
        self.compare(2)
        self.candidate.unlink()
        self.candidate.parent.rmdir()
        self.candidate.parent.symlink_to(separate.parent)
        self.compare(2, "settings-read")

    def test_same_checkout_is_no_baseline(self):
        self.after = self.before
        self.compare(2)

    def test_real_install_keeps_denials_and_changes_project_prompts(self):
        rules = {"ask": [f"Bash({PRIVATE} *)"], "deny": ["Read(./example/**)"]}
        hook = {"hooks": [{"type": "command", "command": "echo harness hook example"}]}
        settings = {"permissions": rules, "hooks": {"Stop": [hook]}}
        for path in (self.original, self.candidate):
            path.write_text(json.dumps(settings))
        code, _ = run(RUNNER, self.after, INIT)
        self.assertEqual(code, 0)
        installed = self.candidate.read_bytes()
        output = self.compare(1)
        self.assertIn("ask removed 1 at 1", output)
        self.assertNotIn("deny removed", output)
        self.assertIn("allow added", output)
        self.assertIn("hooks changed", output)
        self.assertEqual(self.candidate.read_bytes(), installed)
        self.assertEqual(json.loads(self.original.read_bytes()), settings)

    def test_retained_prompt_can_also_be_denied(self):
        for path, deny in ((self.original, ["old"]), (self.candidate, ["old", PRIVATE])):
            rules = {"ask": ["old", PRIVATE], "deny": deny}
            path.write_text(json.dumps({"permissions": rules}))
        self.assertIn("new ask and deny overlap 1 at 2", self.compare(1))
