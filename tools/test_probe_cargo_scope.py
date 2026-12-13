"""Check the evidence required by the Cargo scope trial."""

import hashlib
import json
import unittest
from contextlib import redirect_stderr
from io import StringIO
from pathlib import Path
from tempfile import TemporaryDirectory

if __package__:
    from . import probe_cargo_scope as probe
else:
    import probe_cargo_scope as probe


class Evidence(unittest.TestCase):
    def test_bad_gate_line_is_invalid_evidence(self):
        broken = {"tier": "fast", "code": 0, "lines": [None, "PASS quick:"]}
        with self.assertRaisesRegex(ValueError, "Expected a list of gate lines"):
            probe.check_gate(0, broken, {})

    def test_missing_binary_uses_exit_two_before_building(self):
        with TemporaryDirectory() as folder, redirect_stderr(StringIO()) as errors:
            missing = Path(folder) / "missing-runner"
            self.assertEqual(probe.main(["--binary", str(missing)]), 2)
        self.assertIn("Invalid trial: No runner file", errors.getvalue())

    def test_partial_or_mixed_data_failure_is_invalid(self):
        failure = "test check_consumer ... FAILED\nshared data changed"
        root = "test check_shell ... ok\n"
        for prefix in (
            "",
            root * 2,
            root + "test check_consumer ... ok\n",
            root + "test check_other ... ok\n",
        ):
            with self.subTest(prefix=prefix), self.assertRaises(ValueError):
                probe.detected(1, prefix + failure, "data")

    def test_unrelated_pass_is_invalid(self):
        with self.assertRaises(ValueError):
            probe.detected(0, "test check_unrelated ... ok", "data")

    def test_control_checks_both_members_and_rejects_mixed_results(self):
        healthy = "test check_shell ... ok\ntest check_consumer ... ok"
        probe.check_control(0, healthy)
        for log in (healthy.splitlines()[0], healthy + "\ntest check_shell ... FAILED"):
            with self.assertRaises(ValueError):
                probe.check_control(0, log)

    def test_rejects_unrelated_or_duplicate_gate_results(self):
        gate = {"tier": "fast", "code": 0, "lines": ["PASS links:", "PASS quick:"]}
        record = {"step": "quick", "examined": 1, "state": "ok"}
        probe.check_gate(0, gate, record)
        for extra in ("FAIL other:", "UNKNOWN other:", "SKIP quick:", "PASS quick:"):
            with self.assertRaises(ValueError):
                probe.check_gate(0, dict(gate, lines=gate["lines"] + [extra]), record)
        with self.assertRaises(ValueError):
            probe.check_gate(0, gate, dict(record, state="fail"))

    def test_partial_success_is_a_finding(self):
        self.assertFalse(probe.detected(0, "test check_shell ... ok\n", "lint"))

    def test_wrong_failure_invalidates_the_trial(self):
        for log in ["error: missing tool", "test check_shell ... FAILED"]:
            with self.assertRaises(ValueError):
                probe.detected(1, log, "data")

    def test_a_pass_must_have_a_test(self):
        for log in ["running 0 tests", "test check_consumer ... FAILED"]:
            with self.assertRaises(ValueError):
                probe.detected(0, log, "data")

    def test_lint_and_assertion_are_distinct(self):
        cases = {
            "lint": "error: unused variable: `trial_unused`",
            "data": "test check_shell ... ok\ntest check_consumer ... FAILED\nshared data changed",
        }
        for kind, log in cases.items():
            self.assertTrue(probe.detected(1, log, kind))
            with self.assertRaises(ValueError):
                probe.detected(1, log, "lint" if kind == "data" else "data")


class UpgradeEvidence(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.gate = {
            "tier": "fast",
            "code": 0,
            "lines": ["SKIP quick: no unit selected"],
        }
        self.record = {
            "step": "quick",
            "examined": 0,
            "state": "skipped",
            "findings": [],
        }
        (self.root / "quality").mkdir()

    def read(self, replay=True):
        (self.root / "gate.json").write_text(json.dumps(self.gate))
        (self.root / "quality/quick.json").write_text(json.dumps(self.record))
        return probe.read_result(self.root, 0, replay)

    def test_only_a_replay_can_report_a_skip_as_a_miss(self):
        self.assertIsNone(self.read())
        with self.assertRaises(ValueError):
            self.read(False)

    def test_skip_requires_the_expected_reason_and_no_other_verdict(self):
        for lines in (["SKIP quick: no VCS"], ["PASS quick:"], ["FAIL other:"]):
            with self.subTest(lines=lines), self.assertRaises(ValueError):
                self.gate["lines"] = ["SKIP quick: no unit selected", *lines]
                self.read()
        self.gate["lines"] = ["SKIP quick: no VCS"]
        with self.assertRaises(ValueError):
            self.read()

    def test_a_skipped_step_cannot_have_executed(self):
        for change in (
            {"state": "ok"},
            {"examined": 1},
            {"examined": False},
            {"findings": [1]},
        ):
            with self.subTest(change=change), self.assertRaises(ValueError):
                self.record = dict(self.record, **change)
                self.read()
            self.record.update(state="skipped", examined=0, findings=[])
        for name in ("quick.log", "quick.stdout", "quick.stderr"):
            with self.subTest(name=name), self.assertRaises(ValueError):
                (self.root / name).write_text("test check_shell ... ok")
                self.read()
            (self.root / name).unlink()

    def test_prior_snapshot_must_cover_the_actual_files(self):
        root = self.root / "project"
        path = root / ".harness/state/snapshot.json"
        path.parent.mkdir(parents=True)
        (root / "shared.txt").write_bytes(b"bad")
        digest = hashlib.sha256(b"bad").hexdigest()
        valid = {"version": 3, "files": {"shared.txt": digest}}
        path.write_text(json.dumps(valid))
        self.assertEqual(probe.snapshot(root, previous=True), path.read_bytes())
        for change in (
            {"version": 4},
            {"files": {}},
            {"files": {"shared.txt": "0" * 64}},
            {"files": {"shared.txt": digest, "gone": digest}},
            {"unknown": 1},
        ):
            with self.subTest(change=change), self.assertRaises(ValueError):
                path.write_text(json.dumps(dict(valid, **change)))
                probe.snapshot(root, previous=True)
        path.write_text(json.dumps(valid))
        path.with_suffix(".pending").touch()
        with self.assertRaises(ValueError):
            probe.snapshot(root, previous=True)

    def test_a_failed_check_must_leave_the_same_bytes(self):
        path = self.root / ".harness/state/snapshot.json"
        path.parent.mkdir(parents=True)
        raw = b'{"version":3,"files":{}}'
        path.write_bytes(raw + b"\n")
        with self.assertRaisesRegex(ValueError, "changed the snapshot"):
            probe.snapshot(self.root, unchanged=raw)

    def test_duplicate_snapshot_keys_cannot_force_a_recheck(self):
        path = self.root / ".harness/state/snapshot.json"
        path.parent.mkdir(parents=True)
        path.write_bytes(b'{"version":3,"files":{},"version":3}')
        with self.assertRaisesRegex(ValueError, "Duplicate"):
            probe.snapshot(self.root, previous=True)
