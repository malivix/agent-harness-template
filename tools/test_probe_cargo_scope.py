"""Check the evidence required by the Cargo scope trial."""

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
        gate = complete_gate(0, "PASS links:", "PASS quick: 1 examined in 0.1 s")
        record = {"step": "quick", "examined": 1, "state": "ok", "findings": []}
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
        self.gate = complete_gate(0, "SKIP quick: no unit selected")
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
        return probe.read_result(
            self.root, 0, probe.Mode.UPGRADE if replay else probe.Mode.DEFAULT
        )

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
        # D-4. Cross-check with printf bad | shasum -a 256.
        digest = "2f05d4b689d270cafb02285f35f44866f7dc8a2d368a3f9d1124373eeab31fb1"
        valid = {"version": 3, "files": {"shared.txt": digest}}
        expected = json.dumps(valid).encode("utf-8")
        path.write_bytes(expected)
        self.assertEqual(probe.snapshot(root, version=3).raw, expected)
        for change in (
            {"version": 4},
            {"files": {}},
            {"files": {"shared.txt": "0" * 64}},
            {"files": {"shared.txt": digest, "gone": digest}},
            {"unknown": 1},
        ):
            with self.subTest(change=change), self.assertRaises(ValueError):
                path.write_text(json.dumps(dict(valid, **change)))
                probe.snapshot(root, version=3)
        path.write_text(json.dumps(valid))
        path.with_suffix(".pending").touch()
        with self.assertRaises(ValueError):
            probe.snapshot(root, version=3)

    def test_a_failed_check_must_leave_the_same_bytes(self):
        path = self.root / ".harness/state/snapshot.json"
        path.parent.mkdir(parents=True)
        raw = b'{"version":3,"files":{}}'
        path.write_bytes(raw)
        before = probe.snapshot(self.root)
        path.write_bytes(raw + b"\n")
        with self.assertRaisesRegex(ValueError, "changed the snapshot"):
            probe.snapshot(self.root, unchanged=before)

    def test_duplicate_snapshot_keys_cannot_force_a_recheck(self):
        path = self.root / ".harness/state/snapshot.json"
        path.parent.mkdir(parents=True)
        path.write_bytes(b'{"version":3,"files":{},"version":3}')
        with self.assertRaisesRegex(ValueError, "duplicate"):
            probe.snapshot(self.root, version=3)

    def test_seed_must_be_a_regular_utf8_snapshot(self):
        root = self.root / "project"
        path = root / ".harness/state/snapshot.json"
        path.parent.mkdir(parents=True)
        raw = '{"version":3,"files":{}}'
        for encoding in ("utf-16", "utf-8-sig"):
            with self.subTest(encoding=encoding), self.assertRaises(ValueError):
                path.write_bytes(raw.encode(encoding))
                probe.snapshot(root, version=3)
        target = self.root / "seed"
        target.write_text(raw)
        path.unlink()
        path.symlink_to(target)
        with self.assertRaises(ValueError):
            probe.snapshot(root, version=3)

    def test_identical_replacement_cannot_hide_a_write_on_failure(self):
        path = self.root / ".harness/state/snapshot.json"
        path.parent.mkdir(parents=True)
        raw = b'{"version":3,"files":{}}'
        path.write_bytes(raw)
        before = probe.snapshot(self.root)
        replacement = path.with_suffix(".tmp")
        replacement.write_bytes(raw)
        replacement.replace(path)
        with self.assertRaisesRegex(ValueError, "changed the snapshot"):
            probe.snapshot(self.root, unchanged=before)

    def test_an_extra_report_or_gate_diff_invalidates_a_skip(self):
        for label in ("REPORT", "GATE-DIFF"):
            with self.subTest(label=label), self.assertRaises(ValueError):
                self.gate["lines"] = [
                    "SKIP quick: no unit selected",
                    f"{label} quick: result",
                ]
                self.read()

    def test_findings_must_match_the_program_exit(self):
        for code, label, state, findings in (
            (0, "PASS", "ok", [1]),
            (1, "FAIL", "fail", []),
            (1, "FAIL", "fail", [{"qm": "QM-38", "message": "exited with 0"}]),
        ):
            gate = complete_gate(
                code,
                "FAIL quick: 1 failing findings"
                if code
                else "PASS quick: 1 examined in 0.1 s",
            )
            record = {
                "step": "quick",
                "state": state,
                "examined": 1,
                "findings": findings,
            }
            with (
                self.subTest(code=code, findings=findings),
                self.assertRaises(ValueError),
            ):
                probe.check_gate(code, gate, record)


def complete_gate(code, *lines):
    return {
        "tier": "fast",
        "code": code,
        "steps": [],
        "staged": False,
        "head": None,
        "clean": False,
        "lines": list(lines),
    }


class GateAgreement(unittest.TestCase):
    def setUp(self):
        self.gate = complete_gate(0, "PASS quick: 1 examined in 0.1 s")
        self.record = {"step": "quick", "state": "ok", "examined": 1, "findings": []}

    def test_require_the_whole_unstaged_tier(self):
        probe.check_gate(0, self.gate, self.record)
        for changes in ({"steps": ["quick"]}, {"staged": True}, {"head": "unexpected"}):
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                probe.check_gate(0, dict(self.gate, **changes), self.record)

    def test_check_full_summary_even_when_the_label_matches(self):
        for line in (
            "PASS quick: 0 examined in 0.1 s",
            "PASS quick: 1 failing findings",
        ):
            with self.subTest(line=line), self.assertRaises(ValueError):
                probe.check_gate(0, complete_gate(0, line), self.record)

    def test_diagnostic_must_come_from_the_program_log(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "quality").mkdir()
            (root / "quick.stdout").write_text("")
            error = "error: unused variable: `trial_unused`"
            (root / "quick.stderr").write_text(error + "\n")
            (root / "quick.log").write_text("--- stderr ---\n" + error + "\n")

            def result(message, count):
                item = {
                    "qm": "QM-38",
                    "message": "the program exited with 101: " + message,
                    "fix": "inspect the log",
                }
                gate = complete_gate(
                    1,
                    f"FAIL quick: {count} failing findings",
                    f"quick: {item['message']}; inspect the log",
                    f"log: {root / 'quick.log'}",
                )
                record = dict(self.record, state="fail", findings=[item])
                (root / "gate.json").write_text(json.dumps(gate))
                (root / "quality/quick.json").write_text(json.dumps(record))
                return probe.read_result(root, 1, probe.Mode.DEFAULT)

            self.assertIn(error, result(error, 1))
            for message, count in [("error: missing tool", 1), ("", 1), (error, 0)]:
                with (
                    self.subTest(message=message, count=count),
                    self.assertRaises(ValueError),
                ):
                    result(message, count)
            (root / "quick.stdout").write_text("extra output")
            with self.assertRaises(ValueError):
                result(error, 1)
