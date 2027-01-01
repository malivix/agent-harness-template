"""An opt-in test step must preserve the test result and the source."""
import json
import tempfile
import unittest
from pathlib import Path

from record_paths import record

SOURCE = """def compare(value):
    if value > 0:
        return 2
    return 2
"""
REV = "1" * 40


class RecordPaths(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.files = {"subject.py": SOURCE, "cases.json": "[[1,2], [0,2], [9,2]]"}
        for path, data in self.files.items():
            (self.root / path).write_text(data)

    def invoke(self):
        return record(self.root, "subject.py", "cases.json", REV)

    def test_integer_blocks_are_bound_to_the_actual_test_file(self):
        data = {"cases": [[1, 2], [0, 2]], "blocks": [[-5, -1], [0, 3]]}
        source = self.root / "cases.json"
        source.write_text(json.dumps(data))
        first = self.invoke()
        self.assertEqual(len(first["calls"]), 2)
        data["blocks"][1][1] = 4
        source.write_text(json.dumps(data))
        self.assertNotEqual(first["original"]["input"]["suite"],
                            self.invoke()["original"]["input"]["suite"])

    def test_equal_answers_do_not_identify_a_branch(self):
        data = self.invoke()
        self.assertEqual(data["original"], data["copy"])
        self.assertEqual(data["original"], data["recorded"])
        self.assertEqual(data["count"], 9)
        self.assertEqual([x["steps"][1][1] for x in data["calls"]], [1, 2, 1])
        self.assertEqual(len({t["id"] for t in data["original"]["tests"]}), 3)
        self.assertEqual({p.name: p.read_text() for p in self.root.iterdir()}, self.files)

    def test_failed_or_missing_tests_do_not_count(self):
        for inputs in [[], [[0, 7]], [[True, 2]], [[2**33, 2]], [[1, 2, 3]]]:
            (self.root / "cases.json").write_text(json.dumps(inputs))
            with self.assertRaises(ValueError):
                self.invoke()

    def test_unsupported_source_is_never_run(self):
        for code in [SOURCE + "raise Exception()\n", SOURCE.replace("value >", "other >"),
                     SOURCE.replace("value >", "value and value >"), SOURCE.replace("def", "async def")]:
            (self.root / "subject.py").write_text(code)
            with self.assertRaises(ValueError):
                self.invoke()

    def test_paths_stay_local(self):
        (self.root / "link.py").symlink_to("subject.py")
        for path in ["link.py", "../subject.py", str(self.root / "subject.py")]:
            with self.assertRaises(ValueError):
                record(self.root, path, "cases.json", REV)

    def test_comparisons_that_rejoin(self):
        code = """def compare(value):
    out = 2
    if value > 0:
        out = 2
    if value < 2:
        out = 2
    return out
"""
        (self.root / "subject.py").write_text(code)
        data = self.invoke()
        self.assertEqual([[edge for _, edge in call["steps"]] for call in data["calls"]],
                         [[0, 1, 3, 4, 6, 7], [0, 2, 4, 6, 7], [0, 1, 3, 5, 7]])
        self.assertEqual(data["count"], 16)
        self.assertEqual(data["comparison_suite"], "integer-series-v1")

    def test_a_missing_marker_does_not_count_as_false(self):
        from record_paths import exits

        for lines in [["2"], ["p0", "2"], ["p1", "p0", "2"], ["p0", "p1"]]:
            with self.assertRaises(ValueError):
                list(exits(lines, 2))

    def test_loops_record_each_pass_and_the_exit(self):
        code = """def compare(value):
    while value > 0:
        value = value - 1
    return value
"""
        (self.root / "subject.py").write_text(code)
        (self.root / "cases.json").write_text("[[0,0],[1,0],[2,0]]")
        data = self.invoke()
        self.assertEqual([[edge for _, edge in call["steps"]] for call in data["calls"]],
                         [[0, 1, 3, 5], [0, 1, 2, 4, 3, 5], [0, 1, 2, 4, 2, 4, 3, 5]])
        (self.root / "cases.json").write_text("[[2147483647,0]]")
        with self.assertRaises(ValueError):
            self.invoke()

    def test_an_incomplete_iteration_cannot_pass(self):
        from record_paths import loop_exits

        for lines in [["p1", "0"], ["p0", "0"], ["p0", "p1"], ["p0", "p1", "0", "p1"]]:
            with self.assertRaises(ValueError):
                list(loop_exits(lines, [1]))

    def test_literal_before_the_parameter_records_the_same_integer_cases(self):
        (self.root / "subject.py").write_text(SOURCE.replace("value > 0", "0 < value"))
        data = self.invoke()
        self.assertEqual(data["comparison_suite"], "integer-pairs-v1")
        self.assertEqual([x["steps"][1][1] for x in data["calls"]], [1, 2, 1])
        self.assertNotIn("comparison_suite", data["original"])
