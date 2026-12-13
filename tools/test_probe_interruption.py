"""Check which evidence can support a recovery after interruption."""

import json
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

if __package__:
    from . import probe_interruption as probe
else:
    import probe_interruption as probe


class RecoveryEvidence(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.run_dir = Path(folder.name)
        (self.run_dir / "quality").mkdir()
        self.step = self.run_dir / "quality/quick.json"
        self.gate = self.run_dir / "gate.json"
        self.record("ok", "PASS", 0)
        self.output = self.run_dir / "quick.stdout"
        self.output.write_text("broken valid\n")

    def record(self, state, label, code):
        step = {"step": "quick", "examined": int(state != "skipped"), "state": state}
        self.step.write_text(json.dumps(step))
        reason = "no changed path matches" if label == "SKIP" else "result"
        gate = {
            "tier": "fast",
            "steps": [],
            "staged": False,
            "code": code,
            "lines": [f"{label:<10}quick: {reason}"],
        }
        self.gate.write_text(json.dumps(gate))

    def test_passing_gate_with_the_earlier_build_is_a_finding(self):
        self.assertEqual(probe.read_result(self.gate, 0), probe.Result.STALE)

    def test_missing_output_cannot_confirm_the_cause(self):
        self.output.unlink()
        with self.assertRaises(probe.InvalidTrial):
            probe.read_result(self.gate, 0)

    def test_disagreement_between_gate_and_exit_invalidates_the_trial(self):
        with self.assertRaises(probe.InvalidTrial):
            probe.read_result(self.gate, 1)

    def test_no_pass_for_a_skipped_test(self):
        self.record("skipped", "SKIP", 0)
        self.output.unlink()
        self.assertEqual(probe.read_result(self.gate, 0), probe.Result.SKIPPED)

    def test_conflicting_gate_rows_invalidate_the_trial(self):
        data = json.loads(self.gate.read_text())
        data["lines"].append("FAIL      quick: wrong result")
        self.gate.write_text(json.dumps(data))
        with self.assertRaises(probe.InvalidTrial):
            probe.read_result(self.gate, 0)

    def test_another_skip_reason_is_not_snapshot_evidence(self):
        self.record("skipped", "SKIP", 0)
        data = json.loads(self.gate.read_text())
        data["lines"] = ["SKIP      quick: no unit selected"]
        self.gate.write_text(json.dumps(data))
        self.output.unlink()
        with self.assertRaises(probe.InvalidTrial):
            probe.read_result(self.gate, 0)

    def test_a_focused_run_cannot_confirm_the_complete_tier(self):
        data = json.loads(self.gate.read_text())
        data["steps"] = ["quick"]
        self.gate.write_text(json.dumps(data))
        with self.assertRaises(probe.InvalidTrial):
            probe.read_result(self.gate, 0)
