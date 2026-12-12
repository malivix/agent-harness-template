"""Run the optional comparison on small, independent edits."""

from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest

TOOL = Path(__file__).with_name("compare_standards.py").resolve()
TEXT = """# Quality measures

Introductory text. See QM-10.

### HAR-01 A rule

- Rule: Check the result.
- Checked by: review.

## Planned

| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-10 (**Proposed**) | One | tool | test | never |
| QM-10.extra | Two | tool | test | never |

## Current

| QM-10 | Zero | tool | fast | gate | 0 | test |
"""


class StandardsTest(unittest.TestCase):
    def setUp(self):
        work = TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.old = Path(work.name) / "old"
        self.new = Path(work.name) / "new"
        for root in (self.old, self.new):
            root.mkdir()
            (root / "quality-measures.md").write_text(TEXT)

    def compare(self, text, code):
        (self.new / "quality-measures.md").write_text(text)
        result = subprocess.run([sys.executable, "-B", TOOL, self.old, self.new],
                                text=True, capture_output=True, timeout=5)
        self.assertEqual(result.returncode, code, result.stdout + result.stderr)
        return result.stdout + result.stderr

    def test_prose_can_change_and_examples_are_not_definitions(self):
        sample = "\n~~~text\n### TEST-01 Example\n| QM-15 | example |\n~~~\n"
        report = self.compare(TEXT.replace("Introductory text.", "Intro.") + sample, 0)
        self.assertIn("1 rule,", report)
        self.assertIn("3 measure rows", report)

    def test_a_reference_and_a_second_row_cannot_hide_a_lost_row(self):
        removed = "| QM-10 (**Proposed**) | One | tool | test | never |\n"
        report = self.compare(TEXT.replace(removed, ""), 1)
        self.assertIn("removed QM-10", report)
        self.assertIn("quality-measures.md:14", report)
        self.assertIn("1 removed", report)

    def test_changed_threshold_status_and_rule_evidence(self):
        for old, new, key in [
                ("gate | 0", "gate | 1", "QM-10"),
                ("Proposed", "Decided", "QM-10"),
                ("Checked by: review", "Checked by: tool", "HAR-01"),
                ("Check the result", "Skip the result", "HAR-01")]:
            with self.subTest(change=new):
                self.assertIn("changed " + key, self.compare(TEXT.replace(old, new), 1))

    def test_an_extra_definition_is_visible_even_with_the_same_id(self):
        row = "| QM-10.extra | Two | tool | test | never |\n"
        self.assertIn("added QM-10.extra", self.compare(TEXT + row, 1))

    def test_moving_a_row_to_another_section_needs_review(self):
        row = "| QM-10.extra | Two | tool | test | never |\n"
        report = self.compare(TEXT.replace(row, "") + row, 1)
        self.assertIn("changed QM-10.extra", report)

    def test_the_candidate_can_lose_all_measure_rows(self):
        report = self.compare(TEXT.split("## Planned")[0], 1)
        self.assertIn("3 removed", report)
        self.assertIn("removed QM-10.extra", report)

    def test_an_empty_catalogue_cannot_pass_as_a_control(self):
        (self.old / "quality-measures.md").write_text("# Empty\n")
        self.assertIn("No measure rows", self.compare("# Empty\n", 2))


if __name__ == "__main__":
    unittest.main()
