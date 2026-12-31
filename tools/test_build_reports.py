"""Incomplete publication must affect only the requested report."""

import json
import tempfile
import unittest
from pathlib import Path

if __package__:
    from .build_reports import write_report
else:
    from build_reports import write_report


class Reports(unittest.TestCase):
    def test_interruption_blocks_only_one_report_until_repaired(self):
        def stop():
            raise KeyboardInterrupt

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for name in ("targets", "scripts"):
                write_report(root, name, lambda: {"v": 1})
            with self.assertRaises(KeyboardInterrupt):
                write_report(root, "targets", stop)
            self.assertTrue((root / "targets.pending").is_dir())
            self.assertFalse((root / "scripts.pending").exists())
            write_report(root, "targets", lambda: {"v": 2})
            self.assertFalse((root / "targets.pending").exists())
            for name, value in [("targets", 2), ("scripts", 1)]:
                self.assertEqual(
                    json.loads((root / f"{name}.json").read_bytes()), {"v": value}
                )
