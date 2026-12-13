"""Check the evidence required by the Cargo scope trial."""

import unittest
from contextlib import redirect_stderr
from io import StringIO
from unittest.mock import patch

if __package__:
    from . import probe_cargo_scope as probe
else:
    import probe_cargo_scope as probe


class Evidence(unittest.TestCase):
    def test_bad_gate_line_is_invalid_evidence(self):
        broken = {"tier": "fast", "code": 0, "lines": [None, "PASS quick:"]}
        with self.assertRaises(ValueError):
            probe.check_gate(0, broken, {})

    def test_invalid_evidence_uses_exit_two(self):
        def malformed_trial(_binary, _root):
            probe.check_gate(0, {"lines": [None]}, {})

        with (
            patch.object(probe, "trial", side_effect=malformed_trial),
            redirect_stderr(StringIO()) as errors,
        ):
            self.assertEqual(probe.main(["--binary", "unused"]), 2)
        self.assertIn("Expected a list of gate lines", errors.getvalue())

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
