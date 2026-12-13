"""Check which evidence can support a recovery after interruption."""

import json
import os
import signal
import subprocess
import sys
import unittest
from contextlib import suppress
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

    def change_record(self, path, **changes):
        data = json.loads(path.read_text())
        data.update(changes)
        path.write_text(json.dumps(data))

    def test_late_pass_needs_a_saved_failing_report(self):
        self.change_record(
            self.gate, steps=["quick"], lines=["PASS      quick: 1 examined in 0.1 s"]
        )
        self.change_record(self.step, findings=[])
        report = self.run_dir / "product"
        report.write_text(probe.PASS_XML)
        self.output.write_text("exported\n")
        saved = self.run_dir / "written"
        saved.write_text(probe.FAIL_XML)
        self.assertEqual(
            probe.read_junit(self.gate, 0, report, probe.FAIL_XML), probe.Result.STALE
        )
        saved.write_text(probe.PASS_XML)
        with self.assertRaises(probe.InvalidTrial):
            probe.read_junit(self.gate, 0, report, probe.FAIL_XML)

    def test_failing_report_cannot_hide_a_failed_exporter(self):
        self.change_record(
            self.gate,
            steps=["quick"],
            code=1,
            lines=["FAIL      quick: 1 failing findings"],
        )
        self.change_record(
            self.step, state="fail", findings=[{"message": "test Order price failed"}]
        )
        report = self.run_dir / "fresh"
        report.write_text(probe.FAIL_XML)
        (self.run_dir / "written").write_text(probe.FAIL_XML)
        self.output.write_text("")
        with self.assertRaises(probe.InvalidTrial):
            probe.read_junit(self.gate, 1, report, probe.FAIL_XML)
        self.output.write_text("exported\n")
        self.assertEqual(
            probe.read_junit(self.gate, 1, report, probe.FAIL_XML),
            probe.Result.DETECTED,
        )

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
        self.change_record(self.gate, lines=["SKIP      quick: no unit selected"])
        self.output.unlink()
        with self.assertRaises(probe.InvalidTrial):
            probe.read_result(self.gate, 0)

    def test_a_focused_run_cannot_confirm_the_complete_tier(self):
        self.change_record(self.gate, steps=["quick"])
        with self.assertRaises(probe.InvalidTrial):
            probe.read_result(self.gate, 0)

    def test_invalid_gate_lines_cannot_be_a_finding(self):
        for lines in (None, {}, [None], ["PASS quick: result", 42]):
            with self.subTest(lines=lines):
                self.change_record(self.gate, lines=lines)
                with self.assertRaises(probe.InvalidTrial):
                    probe.read_result(self.gate, 0)

    def test_boolean_counts_cannot_confirm_a_pass(self):
        for path, key, value in (
            (self.step, "examined", True),
            (self.gate, "code", False),
        ):
            with self.subTest(key=key):
                self.record("ok", "PASS", 0)
                self.change_record(path, **{key: value})
                with self.assertRaises(probe.InvalidTrial):
                    probe.read_result(self.gate, 0)

    def test_padding_cannot_hide_oversized_evidence(self):
        for path in (self.step, self.gate, self.output):
            with self.subTest(path=path.name):
                saved = path.read_bytes()
                path.write_bytes(saved + b" " * probe.EVIDENCE_BYTES)
                with self.assertRaises(probe.InvalidTrial):
                    probe.read_result(self.gate, 0)
                path.write_bytes(saved)

    @unittest.skipUnless(os.name == "posix", "the probe requires a POSIX host")
    def test_invalid_cli_evidence_has_a_separate_exit_code(self):
        # Supply an invalid gate from a local substitute for the runner.
        runner = self.run_dir / "invalid-runner"
        runner.write_text(
            """#!/bin/sh
set -eu
if test -f .artifacts/hold;then
 cp src/value .artifacts/old
 touch .artifacts/ready
 kill -STOP "$$"
fi
root=.artifacts/verify/new
mkdir -p "$root/quality"
echo '{"tier":"fast","steps":[],"staged":false,"lines":[null],"code":0}' > "$root/gate.json"
echo '{"state":"ok","examined":1,"step":"quick"}' > "$root/quality/quick.json"
echo "broken valid" > "$root/quick.stdout"
"""
        )
        runner.chmod(0o700)
        with subprocess.Popen(
            [sys.executable, "-B", probe.__file__, "--binary", runner],
            start_new_session=True,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        ) as result:
            try:
                stdout, stderr = result.communicate(timeout=15)
            finally:
                if result.returncode is None:
                    # The controller can time out with the substitute still stopped.
                    with suppress(ProcessLookupError):
                        os.killpg(result.pid, signal.SIGKILL)
                    result.wait(timeout=5)
        self.assertEqual(result.returncode, 2)
        self.assertIn("inconsistent gate", stderr)
        self.assertNotIn("STALE", stdout)
