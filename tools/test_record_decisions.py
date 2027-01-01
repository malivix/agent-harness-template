"""The recorded copy should not read a skipped argument or change a result."""
import json
import tempfile
import unittest
from pathlib import Path

from record_decisions import record, observations


class Decisions(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.path = self.root / "sample.py"
        self.path.write_text("def choose(a, b, c):\n    if a and b or c:\n        return 1\n    return 0\n")
        self.suite = self.root / "tests.json"
        self.suite.write_text(json.dumps([["011", 1], ["110", 1], ["100", 0]]))

    def run_examples(self):
        return record(self.root, self.path.name, self.suite.name, "1" * 40)

    def test_only_evaluated_conditions_contribute_edges(self):
        data = self.run_examples()
        self.assertEqual(data["original"], data["copy"])
        self.assertEqual(data["original"], data["recorded"])
        self.assertEqual(data["comparison_suite"], "boolean-pairs-v1")
        self.assertEqual([call["steps"] for call in data["calls"]], [
            list(enumerate(edges)) for edges in [[0, 2, 5, 7], [0, 1, 4, 7], [0, 1, 3, 6, 8]]
        ])

    def test_repeated_inputs_and_skipped_arguments_are_distinct(self):
        self.path.write_text(self.path.read_text().replace("a and b or c", "a and b or a"))
        self.suite.write_text(json.dumps([["011", 0], ["100", 1]]))
        data = self.run_examples()
        self.assertEqual(data["calls"][0]["steps"], list(enumerate([0, 2, 6, 8])))

    def test_no_extra_statement_or_operand_is_run(self):
        source = self.path.read_text()
        for change in [source + "print(2)\n", source.replace("or c", "or c()"),
                       source.replace("a and", "1 and"), source.replace("return 1", "return 1+1")]:
            self.path.write_text(change)
            with self.assertRaises(ValueError):
                self.run_examples()

    def test_bad_arguments_or_an_incorrect_expected_result_abort_the_suite(self):
        for examples in [[], [["00", 0]], [["111", 0]], [["001", True]], [["ttt", 1]]]:
            self.suite.write_text(json.dumps(examples))
            with self.assertRaises(ValueError):
                self.run_examples()

    def test_a_missing_marker_or_double_evaluation_is_an_error(self):
        for lines in [["0F", "1"], ["0F", "0F", "2T", "1"], ["0F", "2F", "1"]]:
            with self.assertRaises(ValueError):
                observations(lines, [["011", 1]], "&|", "abc")
