"""Plant incorrect results in the long test log trial."""

from pathlib import Path
import json
from tempfile import TemporaryDirectory
import unittest

if __package__:
    from . import probe_build
else:
    import probe_build


REASON = "The command exited with zero. The test summary reports # fail 1"


class LogTrialTest(unittest.TestCase):
    def setUp(self):
        work = TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.folder = Path(work.name)
        (self.folder / "quality").mkdir()
        self.output = b"# pass 99\n# fail 1\n"
        (self.folder / "quick.stdout").write_bytes(self.output)

    def verify(self, code=1, label="FAIL", state="fail", count=100, finding=REASON):
        gate = {"tier": "fast", "code": code, "lines": [label + "      quick: result"]}
        quality = {"step": "quick", "state": state, "examined": count,
                   "findings": [{"message": finding}] if finding else []}
        (self.folder / "gate.json").write_text(json.dumps(gate))
        (self.folder / "quality/quick.json").write_text(json.dumps(quality))
        probe_build.check_result(self.folder, 1, self.output, 100, "# fail 1")

    def test_require_the_summary_as_the_cause(self):
        self.verify()
        for reason in ("", "the program exited with 1", "test failure", "# fail 10"):
            with self.subTest(reason=reason), self.assertRaises(ValueError):
                self.verify(finding=reason)

    def test_all_records_must_agree(self):
        for change in ({"code": 0}, {"label": "PASS"}, {"label": "UNKNOWN"},
                       {"state": "ok"}, {"count": 99}):
            with self.subTest(change=change), self.assertRaises(ValueError):
                self.verify(**change)

    def test_json_booleans_and_fractions_are_not_integer_evidence(self):
        for change in ({"code": True}, {"count": 100.0}):
            with self.subTest(change=change), self.assertRaises(ValueError):
                self.verify(**change)

    def test_control_cannot_contain_a_finding(self):
        clean = b"# pass 100\n# fail 0\n"
        (self.folder / "quick.stdout").write_bytes(clean)
        gate = {"tier": "fast", "code": 0, "lines": ["PASS      quick: result"]}
        quality = {"step": "quick", "state": "ok", "examined": 100, "findings": []}
        (self.folder / "gate.json").write_text(json.dumps(gate))
        path = self.folder / "quality/quick.json"
        path.write_text(json.dumps(quality))
        probe_build.check_result(self.folder, 0, clean, 100, None)
        quality["findings"].append({"message": REASON})
        path.write_text(json.dumps(quality))
        with self.assertRaises(ValueError):
            probe_build.check_result(self.folder, 0, clean, 100, None)

    def test_truncated_output_cannot_confirm_the_cause(self):
        (self.folder / "quick.stdout").write_bytes(b"# pass 99\n")
        with self.assertRaises(ValueError):
            self.verify()


if __name__ == "__main__":
    unittest.main()
