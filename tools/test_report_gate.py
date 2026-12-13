"""Check the commit report with real runs and altered copies."""

import json
import subprocess
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

if __package__:
    from .probe_gate_reports import HARNESS, commit, prepare, run
else:
    from probe_gate_reports import HARNESS, commit, prepare, run


class GateReport(unittest.TestCase):
    def setUp(self):
        work = TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name).resolve()
        prepare(self.root)

    def verify(self, *flags, expected=0):
        self.head = run(self.root, "git", "rev-parse", "HEAD").strip()
        output = run(self.root, HARNESS, "verify", "fast", *flags, expected=expected)
        folder = Path(output.split(" skipped. Logs: ")[1].splitlines()[0])
        self.path = folder / "gate.json"
        return json.loads(self.path.read_bytes())

    def read_report(self, expected, tier="fast", head=None):
        tool = Path(__file__).with_name("report_gate.py").resolve()
        result = subprocess.run(
            [sys.executable, "-B", tool, tier, head or self.head, self.path.parent],
            cwd=self.root, check=False, text=True, capture_output=True, timeout=5,
        )
        self.assertEqual(result.returncode, expected, result.stderr)
        if expected == 2:
            self.assertEqual(result.stdout, "")
            self.assertIn("help:", result.stderr)
        return result.stdout

    def test_names_scope_and_each_exception(self):
        self.verify()
        before = self.path.read_bytes()
        report = self.read_report(0)
        for detail in (self.head, self.path.parent.name, "4 passed", "PASS 3", "REPORT 1",
                       "REPORT style 1 findings", "SKIP build no changed path matches",
                       "SKIP generated-drift no harness/policy.toml", "DEFER audit runs with --ci"):
            self.assertIn(detail, report)
        self.assertNotIn(str(self.root), report)
        self.assertEqual(before, self.path.read_bytes())

    def test_rejects_other_scope(self):
        self.verify()
        self.read_report(2, tier="full")
        self.read_report(2, head="b" * 40)
        self.verify("--step", "unit")
        self.read_report(2)
        (self.root / "note").write_text("local edits")
        self.verify()
        self.read_report(2)

    def test_failure_then_successful_partial_retry(self):
        (self.root / "broken").touch()
        run(self.root, "git", "add", "broken")
        commit(self.root, "test: plant a failure")
        gate = self.verify(expected=1)
        self.assertIn("FAIL unit 1 failing findings", self.read_report(1))
        gate["lines"].insert(4, "private-command-output")
        self.path.write_text(json.dumps(gate))
        self.assertNotIn("private", self.read_report(1))
        gate["lines"].insert(4, "PASS      extra: 1 examined in 0.1 s")
        self.path.write_text(json.dumps(gate))
        self.read_report(2)
        self.verify("--step", "style")
        self.read_report(2)

    def test_distinguishes_advisory_failure_and_passing_findings(self):
        gate = self.verify()
        gate["lines"][3] += ", 2 findings on rows that do not gate"
        gate["lines"][4] = "REPORT    style: was FAIL: 3 failing findings"
        self.path.write_text(json.dumps(gate))
        result = self.read_report(1)
        self.assertIn("PASS unit 2 findings", result)
        self.assertIn("REPORT style was FAIL 3 failing findings", result)
        self.assertIn("exit 0", result)

    def test_rejects_bad_record(self):
        gate = self.verify()
        lines = gate["lines"]
        for edits in (
            {"staged": True}, {"clean": 1}, {"code": False}, {"code": 1},
            {"steps": None}, {"advisory": "no VCS"}, {"extra": True},
            {"lines": lines[1:]}, {"lines": [lines[1], *lines[1:]]},
            {"lines": [*lines[:-1], lines[-1].replace("4 passed", "5 passed")]},
            {"lines": [*lines[:-1], lines[-1] + "1"]},
            {"lines": [*lines[:5], "SKIP      build: ", *lines[6:]]},
            {"lines": [*lines[:4], "REPORT    style: omitted", *lines[5:]]},
        ):
            with self.subTest(fields=edits.keys()):
                self.path.write_text(json.dumps(gate | edits))
                self.read_report(2)
        self.path.write_text('{"code":1,' + json.dumps(gate)[1:])
        self.read_report(2)
        self.path.unlink()
        self.read_report(2)

    def test_require_review_for_unusual_rows(self):
        gate = self.verify()
        lines = gate["lines"]
        for label, detail in (("GATE-DIFF", "private reason"), ("UNKNOWN", "examined nothing")):
            added = [f"{label:9} other: {detail}", *lines]
            if label == "UNKNOWN":
                added[-1] = added[-1].replace("0 unknown", "1 unknown")
            self.path.write_text(json.dumps(gate | {"lines": added, "code": int(label == "UNKNOWN")}))
            report = self.read_report(1)
            self.assertIn(f"{label} other", report)
            self.assertNotIn("private reason", report)
        self.path.write_text(json.dumps(gate | {"lines": [lines[4], lines[-1].replace(
            "4 passed, 0 failed, 0 unknown, 1 deferred, 2 skipped",
            "1 passed, 0 failed, 0 unknown, 0 deferred, 0 skipped",
        )]}))
        self.assertIn("PASS 0", self.read_report(1))

    def test_reason_belongs_to_the_step_status(self):
        gate = self.verify()
        gate["lines"][6] = "DEFER     audit: no changed path matches"
        self.path.write_text(json.dumps(gate))
        self.assertIn("inspect gate.json lines[6]", self.read_report(1))

    def test_input_must_be_a_regular_file(self):
        self.verify()
        saved = self.path.rename(self.root / "saved")
        self.path.symlink_to(saved)
        self.read_report(2)
