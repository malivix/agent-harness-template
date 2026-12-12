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

    def test_status_belongs_to_its_section_and_examples_do_not_count(self):
        declaration = "Status: **Proposed**. The owner decides.\n"
        intro = "# Conduct\nStatus: **Decided**\n\n## Autonomy tiers\n"
        next_section = "\n## Questions\n"
        original = intro + declaration + next_section
        path = "agent-conduct.md"
        (self.old / path).write_text(original)
        for edit, action in [
                (intro + next_section + "```md\n" + declaration + "```\n", "removed"),
                (original.replace("Proposed", "Decided"), "changed"),
                (intro + next_section + declaration, "changed"),
                (original + declaration, "added")]:
            with self.subTest(edit=edit):
                (self.new / path).write_text(edit)
                self.assertIn(f"{action} status  {path}:", self.compare(TEXT, 1))
        (self.new / path).write_text("\n" + original + "~~~\nStatus: Proposed\n~~~\n")
        self.assertIn("2 status declarations", self.compare(TEXT, 0))

    def test_moving_a_row_to_another_section_needs_review(self):
        row = "| QM-10.extra | Two | tool | test | never |\n"
        report = self.compare(TEXT.replace(row, "") + row, 1)
        self.assertIn("changed QM-10.extra", report)

    def test_the_candidate_can_lose_all_measure_rows(self):
        report = self.compare(TEXT.split("## Planned")[0], 1)
        self.assertIn("3 removed", report)
        self.assertIn("removed QM-10.extra", report)

    def test_reference_rows_stay_visible_but_cannot_supply_a_measure(self):
        references = """# Quality measures

## Retired IDs

| IDs | Reason |
| --- | --- |
| QM-01, QM-02 | Removed. |

## Proposals

| Row | Proposed change |
| --- | --- |
| QM-10 | Count files. |
"""
        path = self.old / "quality-measures.md"
        path.write_text(TEXT + references)
        report = self.compare(TEXT + references, 0)
        self.assertIn("3 measure rows,", report)
        self.assertIn("2 reference rows", report)
        self.assertIn("changed QM-01", self.compare(TEXT + references.replace("QM-02", "QM-03"), 1))
        path.write_text(references)
        self.assertIn("No measure rows", self.compare(references, 2))

    def check_edits(self, path, source, edits):
        (self.old / path).write_text(source)
        for edit, action in edits:
            with self.subTest(path=path, action=action, edit=edit):
                (self.new / path).write_text(edit)
                self.assertIn(f"{action}  {path}:", self.compare(TEXT, 1))

    def test_rewrite_preserves_authority_and_retired_ids_outside_rules(self):
        source = """# Conduct

## Authority

| Tier | Who acts |
| --- | --- |
| T3 | owner |

## Retired IDs

| ID | Title | Why |
| --- | --- | --- |
| AGT-07 | Wait | Replaced. |
"""
        self.check_edits("agent-conduct.md", source, [
                (source.replace("T3 | owner", "T3 | agent"), "changed T3"),
                (source.replace("Who acts", "Who waits"), "changed T3"),
                (source.split("## Retired")[0], "removed AGT-07"),
        ])

    def test_a_proposal_cannot_lose_its_label_or_its_owner(self):
        source = """# Measures
Owner: the owner

## Changes

These **Proposed** changes need approval.
"""
        self.check_edits("README.md", source, [
                (source.replace("Owner: the owner", "Owner: agent"), "changed owner"),
                (source.replace("**Proposed** ", ""), "removed label"),
                (source.replace("Proposed", "Decided"), "changed label"),
        ])

    def test_an_instruction_keeps_its_literal_in_the_same_section(self):
        instruction = "Use `--step lint` twice. Retry with `--step lint`.\n"
        head = "# Guide\n## Retry\n"
        tail = "\n## CI\n"
        path = "harness.md"
        (self.old / path).write_text(head + instruction + tail)
        candidate = self.new / path
        candidate.write_text(head + instruction.replace("Use", "Select") + tail)
        self.compare(TEXT, 0)
        for edit in [
                head + instruction.replace("`--step lint`", "it", 1) + tail,
                head + tail + instruction,
                head + "```\n" + instruction + "```\n" + tail]:
            with self.subTest(edit=edit):
                candidate.write_text(edit)
                self.assertIn(f"literal  {path}:", self.compare(TEXT, 1))

    def test_an_empty_catalogue_cannot_pass_as_a_control(self):
        (self.old / "quality-measures.md").write_text("# Empty\n")
        self.assertIn("No measure rows", self.compare("# Empty\n", 2))


if __name__ == "__main__":
    unittest.main()
