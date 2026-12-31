"""Check the evidence from two distinct packaging jobs."""

import json
import tempfile
import unittest
from dataclasses import replace
from pathlib import Path

if __package__:
    from . import repeat_builds as repeat
else:
    import repeat_builds as repeat


class Copies(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.head = "a" * 40
        self.base = "b" * 40
        self.jobs = []
        for rev in (self.base, self.head):
            for i in [1, 2]:
                path = self.root / f"{rev}-{i}.zip"
                path.write_bytes(b"v2" if rev == self.head and i == 2 else b"v1")
                self.jobs.append(
                    repeat.Build(
                        rev,
                        "linux/example.zip",
                        path,
                        f"build-{i}",
                        f"folder-{i}",
                        f"account-{i}",
                        i,
                        7,
                        "zip",
                        "3.13",
                        ["mode-1"],
                    )
                )

    def publish(self):
        repeat.export(self.root, self.head, [self.base], lambda: self.jobs)
        return (self.root / "repeat.json").read_text()

    def test_equal_length_differences_are_measured_without_publishing_identifiers(self):
        text = self.publish()
        for word in ("build-1", "folder-1", "account-1", "mode-1", str(self.root)):
            self.assertNotIn(word, text)
        doc = json.loads(text)
        self.assertEqual(len(doc["artifacts"]), 2)
        for group in doc["artifacts"]:
            a, b = group["copies"]
            self.assertEqual(a["bytes"], b["bytes"])
            self.assertEqual(a["sha256"] == b["sha256"], group["revision"] == self.base)

    def test_same_user_or_output_cannot_confirm_reproducibility(self):
        a, b = self.jobs[:2]
        for field in ("user", "root", "run", "started_ns", "path"):
            self.jobs[1] = replace(b, **{field: getattr(a, field)})
            with self.assertRaises(ValueError, msg=field):
                self.publish()
            self.assertTrue((self.root / "repeat.pending").is_dir())

    def test_incomplete_or_different_settings_block_reuse(self):
        self.publish()
        original = self.jobs.pop()
        with self.assertRaises(ValueError):
            self.publish()
        self.jobs.append(replace(original, settings=["other"]))
        with self.assertRaises(ValueError):
            self.publish()
        self.assertTrue((self.root / "repeat.pending").is_dir())

    def test_a_symlink_is_not_a_package(self):
        a, b = self.jobs[:2]
        b.path.unlink()
        b.path.symlink_to(a.path)
        with self.assertRaises((ValueError, OSError)):
            self.publish()

    def test_artifacts_cannot_be_reused_across_revisions(self):
        for old, new in zip(self.jobs[:2], self.jobs[2:], strict=True):
            new.path.unlink()
            new.path.hardlink_to(old.path)
        with self.assertRaises(ValueError):
            self.publish()
        self.assertTrue((self.root / "repeat.pending").is_dir())
