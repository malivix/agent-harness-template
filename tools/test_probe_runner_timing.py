"""Check that the complete schedule trial rejects incomplete results."""

import subprocess
import tempfile
import unittest
from pathlib import Path

from tools import probe_runner_timing as trial

BINARY = "     Running unittests src/main.rs (target/debug/main)\n"
LIB = "     Running unittests src/lib.rs (/tmp/a path/lib)\n"
DOC = "   Doc-tests example\n"
CASE = "src/lib.rs - sample (line 3)"
FOOTER = "all doctests ran in 0.40s; merged doctests compilation took 0.21s\n"
EMPTY = "0 tests, 0 benchmarks\n"
LIST = (
    LIB
    + "one: test\ntwo: test\n2 tests, 0 benchmarks\n"
    + BINARY
    + EMPTY
    + DOC
    + CASE
    + ": test\n1 test, 0 benchmarks\n"
    + FOOTER
)
IGNORED = (
    LIB + "two: test\n1 test, 0 benchmarks\n" + BINARY + EMPTY + DOC + EMPTY + FOOTER
)


def output(text, code=0):
    return subprocess.CompletedProcess(["cargo"], code, text.encode())


def summary(passed, ignored=0):
    return f"test result: ok. {passed} passed; 0 failed; {ignored} ignored; 0 measured; 0 filtered out; finished in 0.00s\n"


RUN = (
    LIB
    + "running 2 tests\ntest two ... ignored, reason\ntest one ... ok\n"
    + summary(1, 1)
)
REST = (
    BINARY
    + "running 0 tests\n"
    + summary(0)
    + DOC
    + f"running 1 test\ntest {CASE} ... ok\n"
    + summary(1)
    + FOOTER
)


class TestRunnerTiming(unittest.TestCase):
    def test_overlap_includes_docs_but_excludes_the_gap(self):
        self.assertEqual(trial.split_overlap((0, 10), (1, 7), (8, 11)), 8)
        self.assertEqual(trial.split_overlap((2, 4), (0, 6), (7, 9)), 2)
        with self.assertRaises(ValueError):
            trial.split_overlap((5, 9), (0, 4), (5, 7))

    def test_compare_every_case_and_ignore_reason_in_either_order(self):
        full = trial.read_runs([output(RUN + REST)])
        split = trial.read_runs([output(REST), output(RUN)])
        self.assertEqual(
            full,
            {
                "src/lib.rs": {"one": "ok", "two": "ignored, reason"},
                "src/main.rs": {},
                "doc:example": {"src/lib.rs - sample (line 3)": "ok"},
            },
        )
        self.assertEqual(full, split)
        trial.check_lists(full, output(LIST), output(IGNORED))
        self.assertNotEqual(
            full, trial.read_runs([output((RUN + REST).replace("reason", "changed"))])
        )

    def test_incomplete_or_duplicate_list(self):
        full = trial.read_runs([output(RUN + REST)])
        for listing, ignored in (
            (LIST.replace("one:", "two:"), IGNORED),
            (LIST.replace("two:", "extra:"), IGNORED),
            (LIST.replace("2 tests", "1 test"), IGNORED),
            (LIST.replace("0 benchmarks", "1 benchmark"), IGNORED),
            (LIST, IGNORED.replace("two:", "one:")),
            (LIST, IGNORED.replace(BINARY + EMPTY, "")),
            (LIST + LIST, IGNORED),
            (LIST, IGNORED + "extra\n"),
            ("", ""),
        ):
            with (
                self.subTest(listing=listing, ignored=ignored),
                self.assertRaises(ValueError),
            ):
                trial.check_lists(full, output(listing), output(ignored))

    def test_reject_bad_runs_even_with_a_zero_exit(self):
        for bad in (
            RUN.replace("two ... ignored", "one ... ignored"),
            RUN.replace("1 ignored", "0 ignored"),
            RUN.replace("1 passed", "2 passed"),
            RUN.replace("0 filtered", "1 filtered"),
            RUN.replace("... ok", "... FAILED"),
            RUN.replace("running 2", "running 3"),
            RUN.replace("test one ... ok\n", ""),
            RUN + "extra\n",
            RUN + RUN,
            RUN + BINARY,
            "",
        ):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                trial.read_runs([output(bad)])
        with self.assertRaises(ValueError):
            trial.read_runs([output(RUN), output(RUN)])
        with self.assertRaises(subprocess.CalledProcessError):
            trial.read_runs([output(RUN, 101)])

    def test_both_schedules_detect_a_broken_integration_test_and_its_repair(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            folders = [root / name for name in ("serial", "library", "rest")]
            for folder in folders:
                (folder / "src").mkdir(parents=True)
                (folder / "tests").mkdir()
                (folder / "Cargo.toml").write_text(
                    '[package]\nname="probe"\nversion="0.1.0"\nedition="2024"\n'
                )
                (folder / "Cargo.lock").write_text(
                    'version = 4\n\n[[package]]\nname = "probe"\nversion = "0.1.0"\n'
                )
                (folder / "src/lib.rs").write_text(
                    '/// ```\n/// assert_eq!(1, 1);\n/// ```\npub fn example() {}\n#[test] #[ignore="reason"] fn pending() {}'
                )
                (folder / "src/main.rs").write_text("fn main() {}")
                (folder / "tests/check.rs").write_text(
                    "#[test] fn planted() { assert!(false); }"
                )
            for mode, copies in (("serial", folders[:1]), ("split", folders[1:])):
                with self.assertRaises(subprocess.CalledProcessError) as failed:
                    trial.measure(mode, copies)
                self.assertEqual(failed.exception.returncode, 101)
                self.assertIn(b"test planted ... FAILED", failed.exception.stdout)
            for folder in folders:
                (folder / "tests/check.rs").write_text(
                    "#[test] fn planted() { assert!(true); }"
                )
            serial, _ = trial.measure("serial", folders[:1])
            split, times = trial.measure("split", folders[1:])
            self.assertEqual(serial, split)
            self.assertEqual(len(serial), 4)
            self.assertEqual(
                serial,
                {
                    "src/lib.rs": {"pending": "ignored, reason"},
                    "src/main.rs": {},
                    "tests/check.rs": {"planted": "ok"},
                    "doc:probe": {"src/lib.rs - example (line 1)": "ok"},
                },
            )
            self.assertGreater(times["overlap_seconds"], 0)
            trial.check_lists(
                serial,
                trial.cargo(folders[0], "--", "--list"),
                trial.cargo(folders[0], "--", "--ignored", "--list"),
            )
