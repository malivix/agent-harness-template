"""The original and marked programs must agree on every property case."""
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from record_growth import record, source


class WorkTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.path = self.root / "sample.py"
        self.path.write_text(source("py", "largest", "linear"))
        self.suite = self.root / "tests.json"
        self.examples = dict(sizes=[1, 2, 4, 8], seeds=[0, 3])
        self.suite.write_text(json.dumps(self.examples))

    def capture(self):
        return record(self.root, self.path.name, self.suite.name, "1" * 40)

    def test_count_entries_and_keep_all_the_answers(self):
        for power, form in enumerate(["constant", "linear", "quadratic"]):
            self.path.write_text(source("py", "largest", form))
            data = self.capture()
            self.assertEqual(data["original"], data["copy"])
            self.assertEqual(data["original"], data["recorded"])
            self.assertEqual(data["comparison_suite"], "sized-seeds-v1")
            expected = [[(0, n**power)] for n in self.examples["sizes"] for _ in self.examples["seeds"]]
            self.assertEqual([x["steps"] for x in data["calls"]], expected)

    def test_decline_incomplete_sizes_and_duplicate_seeds_before_execution(self):
        with patch("record_growth.execute") as run:
            for sizes, seeds in [([1, 4, 8], [1]), ([4, 8], [1]), ([1, 2, 4], []),
                                 ([1, 2, 4], [1, 1]), ([1, 2, 4], [True]), ([128, 256, 512], [1])]:
                self.suite.write_text(json.dumps(dict(sizes=sizes, seeds=seeds)))
                with self.assertRaises(ValueError):
                    self.capture()
            run.assert_not_called()

    def test_an_extra_blank_line_does_not_change_growth(self):
        self.path.write_text(self.path.read_text() + "\n")
        self.assertEqual(self.capture()["calls"][-1]["steps"], [(0, 8)])

    def test_grouping_the_return_is_an_equivalent_implementation(self):
        self.path.write_text(self.path.read_text().replace("return value;", "return (value);"))
        self.assertEqual(self.capture()["calls"][-1]["steps"], [(0, 8)])

    def test_never_run_extra_code(self):
        self.path.write_text(self.path.read_text() + "print(2)\n")
        with patch("record_growth.execute") as run:
            with self.assertRaises(ValueError):
                self.capture()
            run.assert_not_called()

    def test_a_missing_marker_or_failed_property_aborts_the_report(self):
        good = ["0", "3", "1", "3", "3", "3", "7", "7"]
        for runs in [[good, good, good], [good, good[:-1] + ["0"]]]:
            with patch("record_growth.execute", side_effect=runs):
                with self.assertRaises(ValueError):
                    self.capture()
