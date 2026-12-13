"""Check the evidence required by the Cargo scope trial."""

import json
import unittest
from contextlib import redirect_stderr, redirect_stdout
from dataclasses import replace
from functools import partial
from io import StringIO
from pathlib import Path
from subprocess import CompletedProcess
from tempfile import TemporaryDirectory
from unittest.mock import patch

if __package__:
    from . import probe_cargo_scope as probe
else:
    import probe_cargo_scope as probe


fault_verdict = partial(probe.fault_verdict, root=Path("/project"))
check_control = partial(probe.check_control, root=Path("/project"))
PASSED = "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s"
FAILED = "test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s"
SHELL_RUN = "     Running unittests src/lib.rs (target/debug/deps/shell-aabbccdd)\n"
MEMBER_RUN = "     Running unittests src/lib.rs (target/debug/deps/consumer-aabbccdd)\n"
FINISHED = "    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.20s\n"
SEPARATOR = "--- stderr ---\n"
ROOT_TEST = f"running 1 test\ntest check_shell ... ok\n{PASSED}\n"
MEMBER_TEST = f"running 1 test\ntest check_consumer ... ok\n{PASSED}\n"
ROOT_OK = ROOT_TEST + SEPARATOR + FINISHED + SHELL_RUN
MEMBER_OK = MEMBER_TEST + SEPARATOR + FINISHED + MEMBER_RUN
HEALTHY = MEMBER_TEST + ROOT_TEST + SEPARATOR + FINISHED + MEMBER_RUN + SHELL_RUN
LINT_STDERR = (
    "   Compiling consumer v0.1.0 (/project/crates/consumer)\n"
    "error: unused variable: `trial_unused`\n --> crates/consumer/src/lib.rs:3:9\n"
    "  |\n3 |     let trial_unused = 1;\n"
    "  |         ^^^^^^^^^^^^ help: if this is intentional, prefix it with an underscore: `_trial_unused`\n"
    "  |\n  = note: requested on the command line with `-D unused-variables`\n"
    "error: could not compile `consumer` (lib test) due to 1 previous error"
)
LINT_FAILURE = SEPARATOR + LINT_STDERR
PANIC = "thread 'check_consumer' (9) panicked at crates/consumer/src/lib.rs:4:5:"
DATA_FAILURE = (
    "running 1 test\ntest check_consumer ... FAILED\n"
    f"failures:\n---- check_consumer stdout ----\n{PANIC}\n"
    "assertion `left == right` failed: shared data changed\n"
    '  left: "bad"\n right: "ok"\n'
    "note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace\n"
    "failures:\n    check_consumer\n"
    f"{FAILED}\n{ROOT_TEST}{SEPARATOR}{FINISHED}{MEMBER_RUN}error: test failed, to rerun pass `-p consumer --lib`\n{SHELL_RUN}error: 1 target failed:\n    `-p consumer --lib`"
)


class Evidence(unittest.TestCase):
    def test_bad_gate_line_is_invalid_evidence(self):
        broken = {"tier": "fast", "code": 0, "lines": [None, "PASS quick:"]}
        with self.assertRaisesRegex(ValueError, "Expected a list of gate lines"):
            probe.check_gate(0, broken, {}, Path("run"))

    def test_missing_binary_uses_exit_two_before_building(self):
        with TemporaryDirectory() as folder, redirect_stderr(StringIO()) as errors:
            missing = Path(folder) / "missing-runner"
            self.assertEqual(probe.main(["--binary", str(missing)]), 2)
        self.assertIn("Invalid trial: No runner file", errors.getvalue())

    def test_partial_or_mixed_data_failure_is_invalid(self):
        for log in (
            DATA_FAILURE.replace(ROOT_TEST, "").replace(SHELL_RUN, ""),
            ROOT_TEST + DATA_FAILURE,
            MEMBER_TEST + DATA_FAILURE,
            MEMBER_TEST.replace("check_consumer", "check_other") + DATA_FAILURE,
        ):
            with self.subTest(log=log), self.assertRaises(ValueError):
                fault_verdict(1, log, "data")

    def test_root_only_with_a_consumer_build(self):
        compile_line = "Compiling consumer v0.1.0 (/project/crates/consumer)\n"
        log = ROOT_OK.replace(FINISHED, compile_line + FINISHED)
        with self.assertRaisesRegex(ValueError, "unexpected Cargo targets"):
            fault_verdict(0, log, "lint")
        self.assertIs(fault_verdict(0, ROOT_OK, "lint"), probe.Verdict.MISSED)

    def test_unrelated_pass_is_invalid(self):
        with self.assertRaises(ValueError):
            fault_verdict(0, MEMBER_OK, "data")
        with self.assertRaises(ValueError):
            fault_verdict(0, ROOT_OK.replace("check_shell", "check_unrelated"), "data")

    def test_control_checks_both_members_and_rejects_mixed_results(self):
        healthy = HEALTHY
        check_control(0, healthy)
        for log in (
            ROOT_OK,
            healthy
            + f"running 1 test\ntest check_shell ... FAILED\n{FAILED}\n{SHELL_RUN}",
        ):
            with self.assertRaises(ValueError):
                check_control(0, log)

    def test_rejects_unrelated_or_duplicate_gate_results(self):
        gate = complete_gate(
            0,
            "PASS quick: 1 examined in 0.1 s",
            "3 passed, 0 failed, 0 unknown, 0 deferred, 1 skipped. Logs: run",
        )
        record = {"step": "quick", "examined": 1, "state": "ok", "findings": []}
        probe.check_gate(0, gate, record, Path("run"))
        for extra in ("FAIL other:", "UNKNOWN other:", "SKIP quick:", "PASS quick:"):
            with self.assertRaisesRegex(ValueError, "gate and step"):
                probe.check_gate(
                    0,
                    dict(gate, lines=[*gate["lines"][:-1], extra, gate["lines"][-1]]),
                    record,
                    Path("run"),
                )
        with self.assertRaises(ValueError):
            probe.check_gate(0, gate, dict(record, state="fail"), Path("run"))

    def test_partial_success_is_a_finding(self):
        self.assertIs(fault_verdict(0, ROOT_OK, "lint"), probe.Verdict.MISSED)

    def test_wrong_failure_invalidates_the_trial(self):
        for log in (
            DATA_FAILURE.replace(
                "error: test failed, to rerun pass `-p consumer --lib`",
                "error: missing tool",
            ),
            DATA_FAILURE.replace(
                "test check_shell ... ok", "test check_shell ... FAILED"
            ),
        ):
            with self.assertRaisesRegex(ValueError, "planted data failure"):
                fault_verdict(1, log, "data")

    def test_a_pass_must_have_a_test(self):
        for log in (
            ROOT_OK.replace(ROOT_TEST, "running 0 tests\n"),
            ROOT_OK.replace(
                "test check_shell ... ok", "test check_consumer ... FAILED"
            ),
        ):
            with self.assertRaisesRegex(ValueError, "summaries"):
                fault_verdict(0, log, "data")

    def test_lint_and_assertion_are_distinct(self):
        cases = {"lint": LINT_FAILURE, "data": DATA_FAILURE}
        for kind, log in cases.items():
            self.assertIs(fault_verdict(1, log, kind), probe.Verdict.DETECTED)
            with self.assertRaises(ValueError):
                fault_verdict(1, log, "lint" if kind == "data" else "data")


class UpgradeEvidence(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name).resolve()
        self.gate = {"lines": ["SKIP quick: no unit selected"]}
        self.record = {
            "step": "quick",
            "examined": 0,
            "state": "skipped",
            "findings": [],
        }
        (self.root / "quality").mkdir()

    def read(self, mode=probe.Mode.UPGRADE):
        summary = (
            f"2 passed, 0 failed, 0 unknown, 0 deferred, 2 skipped. Logs: {self.root}"
        )
        gate = complete_gate(0, *self.gate["lines"], summary)
        (self.root / "gate.json").write_text(json.dumps(gate))
        (self.root / "quality/quick.json").write_text(json.dumps(self.record))
        return probe.read_result(self.root, 0, mode)

    def test_only_a_replay_can_report_a_skip_as_a_miss(self):
        self.assertIsNone(self.read())
        with self.assertRaises(ValueError):
            self.read(probe.Mode.DEFAULT)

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
        for name in ("quick.log", "quick.stdout", "quick.stderr", "failures.json"):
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
                *(
                    [
                        "log: run/quick.log",
                        "2 passed, 1 failed, 0 unknown, 0 deferred, 1 skipped. Logs: run",
                    ]
                    if code
                    else [
                        "3 passed, 0 failed, 0 unknown, 0 deferred, 1 skipped. Logs: run"
                    ]
                ),
            )
            record = {
                "step": "quick",
                "state": state,
                "examined": 1,
                "findings": findings,
            }
            with (
                self.subTest(code=code, findings=findings),
                self.assertRaisesRegex(ValueError, "findings disagree"),
            ):
                probe.check_gate(code, gate, record, Path("run"))


def complete_gate(code, *lines):
    return {
        "tier": "fast",
        "code": code,
        "steps": [],
        "staged": False,
        "head": None,
        "clean": False,
        "advisory": "advisory: no VCS, policy not pinned",
        "lines": [
            "PASS agents-md: 2 examined in 0.0 s",
            "PASS links: 2 examined in 0.0 s",
            "SKIP generated-drift: no harness/policy.toml, so harness sync is not set up",
        ]
        + [
            line + "; advisory: no VCS, policy not pinned"
            if ". Logs: " in line
            else line
            for line in lines
        ],
    }


def write_output(root, log):
    stdout, stderr = log.split(SEPARATOR)
    (root / "quick.stdout").write_bytes(stdout.encode())
    (root / "quick.stderr").write_bytes(stderr.encode())
    (root / "quick.log").write_bytes(log.encode())


def write_records(root, gate, record):
    (root / "quality").mkdir(exist_ok=True)
    (root / "gate.json").write_text(json.dumps(gate))
    (root / "quality/quick.json").write_text(json.dumps(record))


def write_failure(root, message, count=1, *, log=LINT_FAILURE):
    write_output(root, log)
    item = {
        "qm": "QM-38",
        "message": "the program exited with 101: " + message,
        "fix": "inspect the log",
        "path": None,
        "line": None,
        "value": None,
        "limit": None,
    }
    detail = f"quick: {item['message']}; inspect the log"
    gate = complete_gate(
        1,
        f"FAIL quick: {count} failing findings",
        detail,
        f"log: {root / 'quick.log'}",
        f"2 passed, 1 failed, 0 unknown, 0 deferred, 1 skipped. Logs: {root}",
    )
    record = {"step": "quick", "state": "fail", "examined": 1, "findings": [item]}
    write_records(root, gate, record)
    (root / "failures.json").write_text(
        json.dumps([{"step": "quick", "state": "fail", "detail": detail}])
    )


def write_success(root, log):
    if log is None:
        gate = complete_gate(
            0,
            "SKIP quick: no unit selected",
            f"2 passed, 0 failed, 0 unknown, 0 deferred, 2 skipped. Logs: {root}",
        )
        record = {"step": "quick", "state": "skipped", "examined": 0, "findings": []}
    else:
        write_output(root, log)
        gate = complete_gate(
            0,
            "PASS quick: 1 examined in 0.1 s",
            f"3 passed, 0 failed, 0 unknown, 0 deferred, 1 skipped. Logs: {root}",
        )
        record = {"step": "quick", "state": "ok", "examined": 1, "findings": []}
    write_records(root, gate, record)


class GateAgreement(unittest.TestCase):
    def setUp(self):
        self.gate = complete_gate(
            0,
            "PASS quick: 1 examined in 0.1 s",
            "3 passed, 0 failed, 0 unknown, 0 deferred, 1 skipped. Logs: run",
        )
        self.record = {"step": "quick", "state": "ok", "examined": 1, "findings": []}

    def test_require_the_whole_unstaged_tier(self):
        probe.check_gate(0, self.gate, self.record, Path("run"))
        for changes in ({"steps": ["quick"]}, {"staged": True}, {"head": "unexpected"}):
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                probe.check_gate(
                    0, dict(self.gate, **changes), self.record, Path("run")
                )

    def test_check_full_summary_even_when_the_label_matches(self):
        for line in (
            "PASS quick: 0 examined in 0.1 s",
            "PASS quick: 1 failing findings",
        ):
            with self.subTest(line=line), self.assertRaises(ValueError):
                probe.check_gate(
                    0,
                    dict(
                        self.gate,
                        lines=[*self.gate["lines"][:3], line, self.gate["lines"][-1]],
                    ),
                    self.record,
                    Path("run"),
                )

    def test_diagnostic_must_come_from_the_program_log(self):
        with TemporaryDirectory() as folder:
            root = Path(folder).resolve()
            error = "error: unused variable: `trial_unused`"
            write_failure(root, error)
            self.assertIn(error, probe.read_result(root, 1, probe.Mode.DEFAULT))
            for message, count in [("error: missing tool", 1), ("", 1), (error, 0)]:
                write_failure(root, message, count)
                with (
                    self.subTest(message=message, count=count),
                    self.assertRaises(ValueError),
                ):
                    probe.read_result(root, 1, probe.Mode.DEFAULT)
            write_failure(root, error)
            (root / "quick.stdout").write_text("extra output")
            with self.assertRaisesRegex(ValueError, "log differs"):
                probe.read_result(root, 1, probe.Mode.DEFAULT)

    def test_gate_requires_matching_final_failures(self):
        with TemporaryDirectory() as folder:
            root = Path(folder).resolve()
            write_failure(root, "error: unused variable: `trial_unused`")
            final = root / "failures.json"
            final.unlink()
            with self.assertRaises(FileNotFoundError):
                probe.read_result(root, 1, probe.Mode.DEFAULT)
            final.write_text("[]")
            with self.assertRaisesRegex(ValueError, "final failure record"):
                probe.read_result(root, 1, probe.Mode.DEFAULT)

    def test_mix_unrelated_cargo_error_with_expected_text(self):
        for kind, body in (("lint", LINT_FAILURE), ("data", DATA_FAILURE)):
            self.assertIs(fault_verdict(1, body, kind), probe.Verdict.DETECTED)
            with self.subTest(kind=kind), self.assertRaises(ValueError):
                fault_verdict(1, body + "\nerror: missing tool\n", kind)

    def test_pass_requires_correct_totals_and_run_folder(self):
        with TemporaryDirectory() as folder:
            root = Path(folder).resolve()
            (root / "quality").mkdir()
            (root / "quality/quick.json").write_text(json.dumps(self.record))
            write_output(root, HEALTHY)
            summary = (
                f"3 passed, 0 failed, 0 unknown, 0 deferred, 1 skipped. Logs: {root}"
            )

            def read(*lines):
                (root / "gate.json").write_text(
                    json.dumps(
                        complete_gate(0, "PASS quick: 1 examined in 0.1 s", *lines)
                    )
                )
                return probe.read_result(root, 0, probe.Mode.DEFAULT)

            self.assertEqual(read(summary), HEALTHY)
            for lines in (
                [],
                [summary, summary],
                [summary + "-other"],
                [summary.replace("3 passed", "0 passed")],
            ):
                with self.subTest(lines=lines), self.assertRaises(ValueError):
                    read(*lines)

    def test_retry_cannot_reuse_the_wider_directory(self):
        with TemporaryDirectory() as folder:
            root = Path(folder).resolve()
            wide = root / "wide"
            retry = root / "retry"
            (wide / "quality").mkdir(parents=True)
            retry.symlink_to(wide, target_is_directory=True)
            summary = (
                f"3 passed, 0 failed, 0 unknown, 0 deferred, 1 skipped. Logs: {retry}"
            )
            (wide / "quality/quick.json").write_text(json.dumps(self.record))
            (wide / "gate.json").write_text(
                json.dumps(complete_gate(0, "PASS quick: 1 examined in 0.1 s", summary))
            )
            write_output(wide, HEALTHY)
            with self.assertRaises(ValueError):
                probe.read_result(retry, 0, probe.Mode.RETRY)

    def test_trial_files_have_a_size_bound(self):
        with TemporaryDirectory() as folder:
            root = Path(folder).resolve()
            (root / "shared.txt").write_bytes(b"x" * (1024 * 1024 + 1))
            with self.assertRaisesRegex(ValueError, "exceeds one MiB"):
                probe.project_files(root)

    def test_snapshot_version_fits_runner_integer(self):
        with TemporaryDirectory() as folder:
            root = Path(folder).resolve()
            path = root / ".harness/state/snapshot.json"
            path.parent.mkdir(parents=True)
            path.write_bytes(b'{"version":4294967296,"files":{}}')
            with self.assertRaises(ValueError):
                probe.snapshot(root)

    def test_no_diagnostic_for_a_skipped_step(self):
        gate = complete_gate(
            0,
            "SKIP quick: no unit selected",
            "quick: the program exited with 101: error: missing tool",
            "2 passed, 0 failed, 0 unknown, 0 deferred, 2 skipped. Logs: run",
        )
        record = dict(self.record, state="skipped", examined=0)
        with self.assertRaises(ValueError):
            probe.check_gate(0, gate, record, Path("run"), probe.Mode.RETRY)

    def test_contradictory_test_summaries_do_not_prove_a_repair(self):
        log = (HEALTHY).replace(PASSED, FAILED, 1)
        with self.assertRaisesRegex(ValueError, "summaries"):
            check_control(0, log)

    def test_many_small_inputs_do_not_exhaust_the_trial(self):
        with TemporaryDirectory() as folder:
            root = Path(folder).resolve()
            for index in range(129):
                (root / str(index)).touch()
            with self.assertRaisesRegex(ValueError, "too many"):
                probe.project_files(root)

    def test_bad_advisory_cannot_pass_as_absent(self):
        with self.assertRaises(ValueError):
            probe.check_gate(
                0, dict(self.gate, advisory=False), self.record, Path("run")
            )

    def test_compiler_failure_cannot_include_a_test_summary(self):
        log = LINT_FAILURE + "\n" + PASSED
        with self.assertRaisesRegex(ValueError, "summaries"):
            fault_verdict(1, log, "lint")

    def test_running_an_unreported_member_invalidates_the_seed(self):
        with self.assertRaisesRegex(ValueError, "targets"):
            fault_verdict(0, ROOT_OK + MEMBER_RUN, "data")

    def test_data_failure_requires_the_actual_operands_and_target(self):
        log = DATA_FAILURE
        self.assertIs(fault_verdict(1, log, "data"), probe.Verdict.DETECTED)
        for change in (
            log.replace('left: "bad"', 'left: "ok"'),
            log.replace("    `-p consumer --lib`", "    `-p shell --lib`"),
        ):
            with (
                self.subTest(change=change),
                self.assertRaisesRegex(ValueError, "planted data failure"),
            ):
                fault_verdict(1, change, "data")

    def test_bad_field_cannot_pass_as_a_real_gate(self):
        with self.assertRaises(ValueError):
            probe.check_gate(0, dict(self.gate, extra=[]), self.record, Path("run"))

    def test_a_null_fix_is_invalid_even_if_the_message_agrees(self):
        message = "the program exited with 101: error: unused variable: `trial_unused`"
        lines = complete_gate(
            1,
            "FAIL quick: 1 failing findings",
            f"quick: {message}; None",
            "log: run/quick.log",
            "2 passed, 1 failed, 0 unknown, 0 deferred, 1 skipped. Logs: run",
        )
        record = dict(
            self.record,
            state="fail",
            findings=[
                {
                    "qm": "QM-38",
                    "message": message,
                    "fix": None,
                    "path": None,
                    "line": None,
                    "value": None,
                    "limit": None,
                }
            ],
        )
        with self.assertRaises(ValueError):
            probe.check_gate(1, lines, record, Path("run"))

    def test_a_cargo_error_cannot_hide_behind_whitespace_or_a_code(self):
        for error in ("error[E0308]: mismatched types", "  error: missing tool"):
            with self.subTest(error=error), self.assertRaises(ValueError):
                check_control(0, HEALTHY + "\n" + error)
            with self.subTest(error=error), self.assertRaises(ValueError):
                fault_verdict(1, LINT_FAILURE + "\n" + error, "lint")

    def test_panic_must_name_the_consumer_assertion(self):
        for location in (
            "thread 'check_shell' (9) panicked at src/lib.rs:4:5:",
            "thread 'check_consumer' (9) panicked at crates/consumer/src/lib.rs:5:1:",
        ):
            log = DATA_FAILURE.replace(PANIC, location)
            with self.subTest(location=location), self.assertRaises(ValueError):
                fault_verdict(1, log, "data")

    def test_lint_must_name_the_declared_variable_location(self):
        with self.assertRaises(ValueError):
            fault_verdict(1, LINT_FAILURE.replace("3:9", "88:99"), "lint")

    def test_panic_cannot_accompany_a_passing_repair(self):
        with self.assertRaises(ValueError):
            check_control(
                0,
                HEALTHY
                + "thread 'check_consumer' (8) panicked at crates/consumer/src/lib.rs:4:5:\n",
            )

    def test_build_failure_warning_cannot_accompany_a_repair(self):
        with self.assertRaises(ValueError):
            check_control(
                0,
                HEALTHY
                + "warning: build failed, waiting for other jobs to finish...\n",
            )

    def test_build_success_after_failed_compilation_is_invalid(self):
        with self.assertRaises(ValueError):
            fault_verdict(1, LINT_FAILURE + "\n" + FINISHED, "lint")

    def test_member_error_before_its_test_is_invalid(self):
        error = "error: test failed, to rerun pass `-p consumer --lib`\n"
        log = DATA_FAILURE.replace(MEMBER_RUN + error, error + MEMBER_RUN)
        with self.assertRaises(ValueError):
            fault_verdict(1, log, "data")

    def test_reject_extra_gate_lines(self):
        for extra in (
            "  2 passed, 1 failed, 0 unknown, 0 deferred, 1 skipped. Logs: run",
            "  log: old/quick.log",
            "quick failed\nlog: old/quick.log",
        ):
            lines = [*self.gate["lines"][:-1], extra, self.gate["lines"][-1]]
            with self.subTest(extra=extra), self.assertRaises(ValueError):
                probe.check_gate(
                    0, dict(self.gate, lines=lines), self.record, Path("run")
                )

    def test_pending_link_is_not_a_valid_seed(self):
        with TemporaryDirectory() as folder:
            root = Path(folder).resolve()
            path = root / ".harness/state/snapshot.json"
            path.parent.mkdir(parents=True)
            path.write_bytes(b'{"version":3,"files":{}}')
            pending = path.with_suffix(".pending")
            pending.symlink_to(pending)
            with self.assertRaisesRegex(ValueError, "pending"):
                probe.snapshot(root)

    def test_internal_labels_are_not_cargo_evidence(self):
        for log in (
            HEALTHY.replace(MEMBER_RUN, "ran consumer\n"),
            HEALTHY.replace(FINISHED, "finished\n"),
            HEALTHY.replace("; finished in 0.00s", ""),
        ):
            with self.subTest(log=log), self.assertRaises(ValueError):
                check_control(0, log)
        with self.assertRaises(ValueError):
            fault_verdict(1, DATA_FAILURE.replace(" (9) panicked", " panicked"), "data")

    def test_a_finding_must_have_exactly_the_runner_fields(self):
        with TemporaryDirectory() as folder:
            root = Path(folder).resolve()
            write_failure(root, "error: unused variable: `trial_unused`")
            path = root / "quality/quick.json"
            record = json.loads(path.read_text())
            record["findings"][0]["state"] = "ok"
            path.write_text(json.dumps(record))
            with self.assertRaisesRegex(ValueError, "findings disagree"):
                probe.read_result(root, 1, probe.Mode.DEFAULT)

    def test_stdout_cannot_claim_to_be_both_streams(self):
        with TemporaryDirectory() as folder:
            root = Path(folder).resolve()
            (root / "quality").mkdir()
            (root / "quality/quick.json").write_text(json.dumps(self.record))
            lines = [
                line.replace("Logs: run", "Logs: " + str(root))
                for line in self.gate["lines"]
            ]
            (root / "gate.json").write_text(json.dumps(dict(self.gate, lines=lines)))
            (root / "quick.stdout").write_text(HEALTHY)
            (root / "quick.stderr").write_text("")
            (root / "quick.log").write_text(HEALTHY)
            with self.assertRaisesRegex(ValueError, "program output"):
                probe.read_result(root, 0, probe.Mode.DEFAULT)

    def test_build_paths_must_identify_the_fixture_packages(self):
        clean = "Compiling consumer v0.1.0 (/project/crates/consumer)\nCompiling shell v0.1.0 (/project)\n"
        log = DATA_FAILURE.replace(FINISHED, clean + FINISHED)
        self.assertIs(fault_verdict(1, log, "data"), probe.Verdict.DETECTED)
        for bad in (
            log.replace("/project/crates/consumer", "/project"),
            log.replace("/project)", "/other)"),
        ):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                fault_verdict(1, bad, "data")

    def test_never_echo_untrusted_cargo_output(self):
        with self.assertRaises(ValueError) as error:
            check_control(0, HEALTHY.replace(SHELL_RUN, "Running unexpected\x1b[2J\n"))
        self.assertNotIn("unexpected\x1b", str(error.exception))

    def test_diagnostics_do_not_repeat_terminal_controls(self):
        with TemporaryDirectory() as folder, redirect_stderr(StringIO()) as errors:
            missing = Path(folder) / "missing\x1b[2J"
            self.assertEqual(probe.main(["--binary", str(missing)]), 2)
        self.assertNotIn("\x1b", errors.getvalue())

    def test_compiler_failure_cannot_have_a_passing_test_on_stdout(self):
        with self.assertRaisesRegex(ValueError, "planted lint failure"):
            fault_verdict(1, ROOT_TEST + LINT_FAILURE, "lint")

    def test_skip_on_retry_survives_successful_controls(self):
        results = [
            fault_verdict(1, DATA_FAILURE, "data"),
            fault_verdict(1, DATA_FAILURE, "data"),
            fault_verdict(0, None, "data"),
            fault_verdict(1, DATA_FAILURE, "data"),
        ]
        self.assertIs(results[2], probe.Verdict.MISSED)
        self.assertEqual(probe.trial_verdict(results).value, 1)
        self.assertEqual(probe.trial_verdict(results[:2]).value, 0)

    def test_missing_failure_file_identifies_the_check(self):
        with TemporaryDirectory() as folder:
            root = Path(folder).resolve()
            write_failure(root, "error: unused variable: `trial_unused`")
            (root / "failures.json").unlink()
            with self.assertRaisesRegex(
                FileNotFoundError, "failures[.]json"
            ) as failure:
                probe.read_result(root, 1, probe.Mode.DEFAULT)
            with redirect_stderr(StringIO()) as errors:
                probe.report_invalid(failure.exception)
            self.assertIn("error [2]", errors.getvalue())
            self.assertIn("failures.json", errors.getvalue())
            self.assertIn("help:", errors.getvalue())
            self.assertNotIn(str(root), errors.getvalue())


class ReplaySequence(unittest.TestCase):
    def run_replay(self, skipped_retry):
        previous, candidate = Path("old"), Path("new")
        wide = ("--all-units",)
        expected = []
        for kind in ("lint", "data"):
            failure = LINT_FAILURE if kind == "lint" else DATA_FAILURE
            retry = None if skipped_retry == kind else failure
            expected.extend(
                [
                    (kind, previous, wide, "clean", HEALTHY),
                    (kind, previous, (), kind, ROOT_OK),
                    (kind, candidate, (), kind, failure),
                    (kind, candidate, wide, kind, failure),
                    (kind, candidate, (), kind, retry),
                    (kind, candidate, wide, "clean", HEALTHY),
                    (kind, candidate, (), "clean", None),
                    (kind, candidate, (), kind, failure),
                    (kind, candidate, wide, kind, failure),
                    (kind, candidate, wide, "clean", HEALTHY),
                    (kind, candidate, (), "clean", None),
                ]
            )

        def run(command, *, cwd, **options):
            if command == ["cargo", "generate-lockfile", "--offline"]:
                (cwd / "Cargo.lock").write_text("version = 4\n")
                return CompletedProcess(command, 0)
            self.assertTrue(expected, "unexpected verification")
            name, binary, flags, fault, log = expected.pop(0)
            self.assertEqual(command, [binary, "verify", "fast", *flags])
            self.assertEqual(cwd, project / name)
            setting = "deny" if fault == "lint" else "allow"
            self.assertIn(
                f'unused_variables = "{setting}"', (cwd / "Cargo.toml").read_text()
            )
            self.assertEqual(
                (cwd / "shared.txt").read_text(), "bad" if fault == "data" else "ok"
            )
            folder = cwd / ".artifacts/verify" / str(len(expected))
            folder.mkdir(parents=True)
            if log in (LINT_FAILURE, DATA_FAILURE):
                error = (
                    "error: unused variable: `trial_unused`"
                    if fault == "lint"
                    else "error: test failed, to rerun pass `-p consumer --lib`"
                )
                write_failure(folder, error, log=log.replace("/project", str(cwd)))
                return CompletedProcess(command, 1)
            write_success(folder, log)
            if log is not None:
                snapshot = cwd / ".harness/state/snapshot.json"
                snapshot.parent.mkdir(parents=True, exist_ok=True)
                snapshot.write_text(
                    json.dumps({"version": 3, "files": probe.project_files(cwd)})
                )
            return CompletedProcess(command, 0)

        with (
            TemporaryDirectory() as home,
            patch.object(probe.subprocess, "run", run),
            redirect_stdout(StringIO()) as output,
        ):
            project = Path(home).resolve() / "project"
            result = probe.trial(candidate, project, previous)
        self.assertEqual(expected, [])
        return result, output.getvalue()

    def test_only_a_missed_retry_changes_the_exit_after_repair(self):
        for fault in ("lint", "data"):
            with self.subTest(fault=fault):
                result, output = self.run_replay(fault)
                self.assertEqual(output.count("missed"), 1)
                self.assertIn(f"{fault}, retry: missed, skipped", output)
                self.assertEqual(result, 1)

    def test_both_retries_detect_the_faults(self):
        result, output = self.run_replay(None)
        self.assertEqual(output.count("retry: detected"), 2)
        self.assertEqual(result, 0)

    def verify_command(self, mode, flags, log):
        with TemporaryDirectory() as folder:
            runner = probe.Runner(Path("candidate"), Path(folder).resolve(), {})

            def respond(command, *, cwd, **options):
                self.assertEqual(command, [runner.binary, "verify", "fast", *flags])
                directory = cwd / ".artifacts/verify" / mode.name
                directory.mkdir(parents=True)
                write_success(directory, log)
                return CompletedProcess(command, 0)

            with patch.object(probe.subprocess, "run", respond):
                return runner.verify(mode)

    def test_only_the_wider_command_selects_all_units(self):
        for mode, flags, log in (
            (probe.Mode.UPGRADE, [], HEALTHY),
            (probe.Mode.WIDE, ["--all-units"], HEALTHY),
            (probe.Mode.RETRY, [], None),
            (probe.Mode.DEFAULT, [], ROOT_OK),
            (probe.Mode.IDLE, [], None),
        ):
            with self.subTest(mode=mode):
                code, actual, _ = self.verify_command(mode, flags, log)
                self.assertEqual((code, actual), (0, log))

    def test_the_adapter_checks_the_requested_mode(self):
        with self.assertRaisesRegex(probe.TrialError, "unexpected skip"):
            self.verify_command(probe.Mode.DEFAULT, [], None)
        with self.assertRaisesRegex(probe.TrialError, "unexpected skip"):
            self.verify_command(probe.Mode.WIDE, ["--all-units"], None)
        with self.assertRaisesRegex(probe.TrialError, "reuse its own snapshot"):
            self.verify_command(probe.Mode.IDLE, [], HEALTHY)
        code, log, _ = self.verify_command(probe.Mode.UPGRADE, [], None)
        self.assertEqual((code, log), (0, None))


class EvidenceComparisons(unittest.TestCase):
    def test_compare_passing_output_in_memory(self):
        stdout, stderr = HEALTHY.encode().split(SEPARATOR.encode())
        output = probe.ProgramFiles(stdout, stderr, HEALTHY.encode(), None)
        self.assertEqual(probe.check_output(probe.Step.PASS, output), HEALTHY)
        for change in (
            {"stderr": b""},
            {"stderr": b"", "log": stdout + SEPARATOR.encode()},
            {"stderr": None},
            {"log": None},
            {"stdout": b""},
            {"stdout": None},
            {"log": b"other"},
            {"failures": b"[]"},
        ):
            with self.subTest(change=change), self.assertRaises(probe.TrialError):
                probe.check_output(probe.Step.PASS, replace(output, **change))

    def test_empty_output_is_still_evidence_of_execution(self):
        empty = probe.ProgramFiles(None, None, None, None)
        self.assertIsNone(probe.check_output(probe.Step.SKIP, empty))
        for field in ("stdout", "stderr", "log", "failures"):
            with self.subTest(field=field), self.assertRaises(probe.TrialError):
                probe.check_output(probe.Step.SKIP, replace(empty, **{field: b""}))

    def test_compare_the_error_and_final_record_in_memory(self):
        message = "the program exited with 101: error: unused variable: `trial_unused`"
        detail = f"quick: {message}; inspect the log"
        final = json.dumps(
            [{"step": "quick", "state": "fail", "detail": detail}]
        ).encode()
        files = probe.ProgramFiles(
            b"", LINT_STDERR.encode(), LINT_FAILURE.encode(), final
        )
        self.assertEqual(
            probe.check_output(probe.Step.FAIL, files, message=message, detail=detail),
            LINT_FAILURE,
        )
        with self.assertRaisesRegex(probe.TrialError, "first Cargo error"):
            probe.check_output(
                probe.Step.FAIL,
                files,
                message="the program exited with 101: error: other",
                detail=detail,
            )
        with self.assertRaisesRegex(probe.TrialError, "final failure record"):
            probe.check_output(
                probe.Step.FAIL, files, message=message, detail=detail + " extra"
            )

    def test_failure_needs_the_expected_detail_and_final_record(self):
        message = "the program exited with 101: error: unused variable: `trial_unused`"
        for final, detail in (
            (None, f"quick: {message}; inspect the log"),
            (b'[{"step":"quick","state":"fail","detail":null}]', None),
        ):
            files = probe.ProgramFiles(
                b"", LINT_STDERR.encode(), LINT_FAILURE.encode(), final
            )
            with (
                self.subTest(final=final),
                self.assertRaisesRegex(probe.TrialError, "final failure record"),
            ):
                probe.check_output(
                    probe.Step.FAIL, files, message=message, detail=detail
                )

    def test_compare_snapshot_to_the_expected_inputs_in_memory(self):
        current = probe.Snapshot(b'{"version":3,"files":{}}', 1, 2, 3, 4)
        self.assertEqual(
            probe.check_snapshot(current, {}, is_pending=False, version=3), current
        )
        with self.assertRaisesRegex(probe.TrialError, "matching the project"):
            probe.check_snapshot(current, {"file": "0" * 64}, is_pending=False)
        with self.assertRaisesRegex(probe.TrialError, "pending"):
            probe.check_snapshot(current, {}, is_pending=True)
        with self.assertRaisesRegex(probe.TrialError, "matching the project"):
            probe.check_snapshot(current, {}, is_pending=False, version=4)

    def test_missing_manifest_cannot_match_missing_snapshot_entries(self):
        missing = probe.Snapshot(b'{"version":3,"files":null}', 1, 2, 3, 4)
        with self.assertRaisesRegex(probe.TrialError, "matching the project"):
            probe.check_snapshot(missing, None, is_pending=False)

    def test_compare_failed_snapshot_bytes_and_metadata_in_memory(self):
        before = probe.Snapshot(b'{"version":3,"files":{}}', 1, 2, 3, 4)
        self.assertEqual(
            probe.check_snapshot(before, None, is_pending=False, unchanged=before),
            before,
        )
        for field in ("raw", "device", "inode", "modified_ns", "changed_ns"):
            after = replace(before, **{field: b"" if field == "raw" else 0})
            with (
                self.subTest(field=field),
                self.assertRaisesRegex(probe.TrialError, "changed the snapshot"),
            ):
                probe.check_snapshot(after, None, is_pending=False, unchanged=before)
        with self.assertRaisesRegex(probe.TrialError, "pending"):
            probe.check_snapshot(before, None, is_pending=True, unchanged=before)
