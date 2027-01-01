"""A missing input must never count as a normal result."""
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from record_fallback import record


class FallbackTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.path = self.root / "sample.py"
        self.path.write_text("def price(value):\n    if value is None:\n        return 0\n    return value\n")
        self.suite = self.root / "tests.json"
        self.suite.write_text(json.dumps([[None, 0], [0, 0], [-4, -4]]))

    def capture(self):
        return record(self.root, self.path.name, self.suite.name, "1" * 40)

    def test_equal_answers_keep_their_distinct_origins(self):
        data = self.capture()
        self.assertEqual(data["original"], data["copy"])
        self.assertEqual(data["original"], data["recorded"])
        self.assertEqual(data["comparison_suite"], "optional-integer-v1")
        self.assertEqual([x["steps"] for x in data["calls"]],
                         [[(0, 0)], [(0, 1)], [(0, 1)]])

    def test_missing_values_alone_give_no_normal_observation(self):
        self.suite.write_text("[[null,0]]")
        self.assertEqual(self.capture()["calls"][0]["steps"], [(0, 0)])

    def test_refuse_modified_source_or_oversized_input(self):
        original = self.path.read_text()
        with patch("record_fallback.execute") as run:
            for bad in [original + "print(2)\n", original.replace("return 0", "return 0+0"),
                        original.replace("is None", "== 0")]:
                self.path.write_text(bad)
                with self.assertRaises(ValueError):
                    self.capture()
            self.path.write_text(original)
            for pair in [[True, 1], [1, False], [2**31, 1], ["", 0]]:
                self.suite.write_text(json.dumps([pair]))
                with self.assertRaises(ValueError):
                    self.capture()
            run.assert_not_called()

    def test_mismatched_response_aborts(self):
        self.suite.write_text("[[null,1]]")
        with self.assertRaises(ValueError):
            self.capture()
