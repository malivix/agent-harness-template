"""Every request needs an observed response in the right state."""
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from record_states import record, source


class StateTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.code = self.root / "sample.py"
        self.code.write_text(source("py", "toggle", 2, ["01", "10"]))
        self.suite = self.root / "cases.json"
        self.cases = dict(states=["off", "on"], walks=[["00110", "0101"], ["10", "1"]])
        self.suite.write_text(json.dumps(self.cases))

    def capture(self):
        return record(self.root, self.code.name, self.suite.name, "1" * 40)

    def test_refusal_keeps_state_and_new_tests_start_fresh(self):
        log = self.capture()
        self.assertEqual(log["original"], log["copy"])
        self.assertEqual(log["original"], log["recorded"])
        self.assertEqual(log["count"], 15)
        self.assertEqual([x["id"] for x in log["calls"]], [0, 1, 2, 3, 0])
        self.assertEqual([x["steps"] for x in log["calls"]], [
            list(enumerate(triple)) for triple in [(0, 0, 0), (0, 1, 1), (1, 1, 0),
                                                   (1, 0, 1), (1, 0, 1)]
        ])

    def test_wrong_response_is_a_failed_test(self):
        self.cases["walks"] = [["01", "0"]]
        self.suite.write_text(json.dumps(self.cases))
        with self.assertRaises(ValueError):
            self.capture()

    def test_decline_incomplete_or_out_of_range_requests_before_execution(self):
        with patch("record_states.execute") as run:
            for walks in [[], [["00", ""]], [["2", ""]], [["12", "1"]], [["11", "2"]]]:
                self.cases["walks"] = walks
                self.suite.write_text(json.dumps(self.cases))
                with self.assertRaises(ValueError):
                    self.capture()
            run.assert_not_called()

    def test_refuse_extra_code_before_execution(self):
        self.code.write_text(self.code.read_text() + "print(1)\n")
        with patch("record_states.execute") as run:
            with self.assertRaises(ValueError):
                self.capture()
            run.assert_not_called()

    def test_wrong_origin_in_trace_rejected_even_with_correct_answers(self):
        with patch("record_states.execute", side_effect=[list("01011"), list("01011"),
                   ["14", "0", "11", "1", "15", "0", "14", "1", "14", "1"]]):
            with self.assertRaises(ValueError):
                self.capture()
