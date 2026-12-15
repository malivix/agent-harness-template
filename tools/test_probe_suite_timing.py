"""Refuse incomplete evidence even when Cargo reports success."""

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from tools import probe_suite_timing as trial

GIT_SETUP_TIMEOUT_SECONDS = 10
CHILD_TIMEOUT_SECONDS = 15
LIST = b"first: test\nsecond: test\n\n2 tests, 0 benchmarks\n"
RUN = (
    b"\nrunning 2 tests\ntest second ... ok\ntest first ... ok\n\n"
    b"test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s\n\n"
)


def output(data, code=0):
    return subprocess.CompletedProcess(["cargo", "test"], code, data)


class TestSuiteTiming(unittest.TestCase):
    def test_require_complete_unique_inventory(self):
        self.assertEqual(trial.read_inventory(output(LIST)), {"first", "second"})
        for broken in (
            LIST.replace(b"first", b"second"),
            LIST.replace(b"2 tests", b"3 tests"),
            LIST.replace(b"0 benchmarks", b"1 benchmark"),
            LIST.split(b"\n\n")[0],
            LIST + LIST,
            b"0 tests, 0 benchmarks\n",
            b"",
        ):
            with self.subTest(broken=broken), self.assertRaises(ValueError):
                trial.read_inventory(output(broken))

    def test_reject_success_with_changed_names_or_counts(self):
        expected = trial.read_inventory(output(LIST))
        trial.verify(output(RUN), expected)
        for before, after in (
            (b"second", b"first"),
            (b"first", b"another"),
            (b"running 2", b"running 3"),
            (b"2 passed", b"1 passed"),
            (b"0 filtered", b"1 filtered"),
            (b"0 ignored", b"1 ignored"),
            (b"0 failed", b"1 failed"),
            (b"0 measured", b"1 measured"),
            (b"first ... ok", b"first ... FAILED"),
            (b"test second ... ok\n", b""),
        ):
            with self.subTest(before=before), self.assertRaises(ValueError):
                trial.verify(output(RUN.replace(before, after)), expected)
        for broken in (RUN + RUN, RUN.split(b"test result")[0], RUN + b"extra\n", b""):
            with self.subTest(broken=broken), self.assertRaises(ValueError):
                trial.verify(output(broken), expected)

    def test_process_failure_overrides_complete_output(self):
        with self.assertRaises(subprocess.CalledProcessError):
            trial.read_inventory(output(LIST, 101))
        with self.assertRaises(subprocess.CalledProcessError):
            trial.verify(output(RUN, 101), {"first", "second"})

    def test_failed_process_names_the_case_without_printing_captured_text(self):
        failure = subprocess.CalledProcessError(
            101,
            ["cargo", "test"],
            output=b"test suite::case ... FAILED\ncase output is private\n",
        )
        message = trial.describe_failure(failure)
        self.assertIn("suite::case", message)
        self.assertIn("101", message)
        self.assertNotIn("private", message)

    def test_trial_ignores_the_callers_git_checkout_and_index(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work).resolve()
            source = folder / "source"
            for name in ("source", "copy"):
                subprocess.run(
                    ["git", "init", "-q", "-b", "main", str(folder / name)],
                    check=True,
                    timeout=GIT_SETUP_TIMEOUT_SECONDS,
                    env={"PATH": os.environ["PATH"], "HOME": work},
                )
            alternate = folder / "alternate"
            alternate.write_bytes(b"untouched")
            inherited = {
                "GIT_DIR": str(source / ".git"),
                "GIT_WORK_TREE": str(source),
                "GIT_INDEX_FILE": str(alternate),
            }
            copy = folder / "copy"
            script = """
import sys
from tools.probe_suite_timing import run_git
print(run_git(sys.argv[1], "rev-parse", "--show-toplevel"))
print(run_git(sys.argv[1], "rev-parse", "--git-path", "index"))
print(run_git(sys.argv[1], "symbolic-ref", "HEAD"))
"""
            result = subprocess.run(
                [sys.executable, "-B", "-c", script, str(copy)],
                cwd=trial.ROOT,
                env={"PATH": os.environ["PATH"], "HOME": work, **inherited},
                timeout=CHILD_TIMEOUT_SECONDS,
                check=True,
                stdout=subprocess.PIPE,
                text=True,
            )
            self.assertEqual(
                result.stdout.splitlines(), [str(copy), ".git/index", "refs/heads/main"]
            )
            self.assertEqual(alternate.read_bytes(), b"untouched")
            self.assertEqual(
                (source / ".git/HEAD").read_text(), "ref: refs/heads/main\n"
            )

    def test_reject_unknown_schedule_before_running_cargo(self):
        with self.assertRaises(ValueError):
            trial.measure({}, "spilt")

    def test_distinguish_concurrent_commands_from_serial_execution(self):
        self.assertEqual(trial.require_overlap_seconds([(2, 5), (1, 4)]), 2)
        for intervals in (
            [(1, 2), (2, 5)],
            [(4, 5), (1, 3)],
            [(1, 4)],
            [(1, 4), (3, 2)],
        ):
            with self.subTest(intervals=intervals), self.assertRaises(ValueError):
                trial.require_overlap_seconds(intervals)
