"""Run the optional comparison on small, independent edits."""

import os
import subprocess
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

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

    def run_comparison(self, before, after, code):
        result = subprocess.run(
            [sys.executable, "-B", TOOL, before, after],
            check=False, text=True, capture_output=True, timeout=5,
        )
        self.assertEqual(result.returncode, code, result.stdout + result.stderr)
        return result

    def compare(self, text, code):
        (self.new / "quality-measures.md").write_text(text)
        result = self.run_comparison(self.old, self.new, code)
        return result.stdout + result.stderr

    def assert_invalid_pair(self, before, after, cause, *paths):
        result = self.run_comparison(before, after, 2)
        self.assertIn(cause, result.stderr)
        self.assertIn(
            "help: use independent copies of both standards folders without links",
            result.stderr.splitlines(),
        )
        for path in paths:
            self.assertIn(str(path), result.stderr)
        self.assertNotIn("0 removed", result.stdout)

    def test_a_dotfile_that_matches_the_markdown_glob_still_counts(self):
        (self.old / ".md").write_text("### TEST-01 Example\n\n- Rule: Keep the test.\n")
        self.assertIn("removed TEST-01  .md:1", self.compare(TEXT, 1))

    def test_a_named_pipe_cannot_replace_a_document(self):
        pipe = self.new / "testing.md"
        os.mkfifo(pipe)
        self.assert_invalid_pair(self.old, self.new, "regular Markdown file", pipe)

    def test_an_upgrade_copy_can_share_a_rule_in_either_direction(self):
        for source, other in [(self.old, self.new), (self.new, self.old)]:
            with self.subTest(source=source):
                rule = source / "quality-measures.md"
                sidecar = other / "quality-measures.md.harness-new"
                os.link(rule, sidecar)
                self.assert_invalid_pair(self.old, self.new, "same file", rule, sidecar)
                sidecar.unlink()
                sidecar.write_bytes(rule.read_bytes())
                self.compare(TEXT, 0)
                sidecar.unlink()

    def test_large_folders_compare_all_rules_and_allow_shared_text_notes(self):
        for index in range(260):
            for folder in (self.old, self.new):
                (folder / f"{index}.md").write_text("# Standards\n")
        note = self.old / "notes.txt"
        note.write_text("Shared note.\n")
        os.link(note, self.new / note.name)
        self.compare(TEXT, 0)
        files = [entry for entry in self.old.iterdir() if entry.match("*.md")]
        sidecar = self.new / "archived"
        os.link(files[-1], sidecar)
        self.assert_invalid_pair(self.old, self.new, "same file", files[-1], sidecar)

    def test_invalid_text_names_the_file_and_byte(self):
        broken = self.new / "testing.md"
        broken.write_bytes(b"test\xff")
        result = self.run_comparison(self.old, self.new, 2)
        self.assertIn(f"invalid UTF-8 in `{broken}` at byte `4` (comparison-text)", result.stderr)
        self.assertIn("help: save the file as UTF-8", result.stderr.splitlines())

    def test_missing_folder_gives_the_path_and_remedy(self):
        missing = self.old / "absent"
        result = self.run_comparison(missing, self.new, 2)
        self.assertIn(f"`{missing}`", result.stderr)
        self.assertIn("(comparison-read)", result.stderr)
        self.assertIn("help: check the path and read permissions", result.stderr)

    def test_same_folder_cannot_confirm_its_own_rules(self):
        self.assert_invalid_pair(self.old, self.old, "same folder", self.old)

    def test_a_shared_rule_can_change_both_versions_even_after_a_move(self):
        original = self.old / "testing.md"
        original.write_text("### TEST-01 Example\n\n- Rule: Keep the test.\n")
        moved = self.new / "pack" / "local.md"
        moved.parent.mkdir()
        os.link(original, moved)
        moved.write_text("### TEST-01 Example\n\n- Rule: Change the test.\n")
        self.assertIn("Change the test", original.read_text())
        self.assert_invalid_pair(self.old, self.new, "same file", original, moved)
        moved.unlink()
        moved.write_bytes(original.read_bytes())
        self.assertIn("removed TEST-01", self.compare(TEXT, 1))

    def test_a_shared_file_cannot_hide_a_lost_rule(self):
        original = self.old / "quality-measures.md"
        copy = self.new / original.name
        copy.unlink()
        os.link(original, copy)
        copy.write_text(TEXT.replace("Check the result.", "Change the result."))
        self.assert_invalid_pair(self.old, self.new, "same file", original, copy)
        copy.unlink()
        self.assertIn("0 removed", self.compare(original.read_text(), 0))

    def test_symbolic_links_cannot_substitute_for_project_files(self):
        alias = self.old.parent / "alias"
        alias.symlink_to(self.old, target_is_directory=True)
        for before, after in [(alias, self.new), (self.new, alias)]:
            with self.subTest(before=before):
                self.assert_invalid_pair(before, after, "symbolic link", alias)
        for name, target in [("pack", self.old), ("missing.md", self.new / "absent")]:
            with self.subTest(name=name):
                link = self.new / name
                link.symlink_to(target)
                self.assert_invalid_pair(self.old, self.new, "symbolic link", link)
                link.unlink()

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

    def test_autonomy_instructions_outside_numbered_rules_need_review(self):
        intro = "# Agent conduct\n\nOnly the owner changes a rule.\n"
        tiers = "\n## Autonomy tiers\n\n- Keep local work independent.\n- Ask once.\n"
        path = "agent-conduct.md"
        source = intro + tiers + "\n## Rules\n\nOther prose.\n"
        self.check_edits(path, source, [
            (source.replace("Only the owner", "An agent"), "changed authority"),
            (source.replace("Ask once.", "Ask every time."), "changed authority"),
            (source.replace("Ask once.", ""), "changed authority"),
        ])
        (self.new / path).write_text(source.replace("local work", "local\n  work"))
        self.compare(TEXT, 0)

    def test_precedence_order_and_examples_have_different_effects(self):
        order = "## Source order\n\n1. Owner\n2. Plan\n"
        path = "README.md"
        before = "# Standards\n\n"
        after = "\n## Examples\n\n"
        source = before + order + after
        (self.old / path).write_text(source)
        target = self.new / path
        target.write_text(before + "## Source order\n\n2. Plan\n1. Owner\n" + after)
        self.assertIn("changed authority  README.md:3", self.compare(TEXT, 1))
        target.write_text(before + after + "```md\n" + order + "```\n")
        self.assertIn("removed authority  README.md:3", self.compare(TEXT, 1))
        target.write_text(source + "```md\n" + order + "```\n")
        self.compare(TEXT, 0)

    def test_list_items_cannot_merge_or_change_order_across_matching_headings(self):
        path = "README.md"
        heading = "## Source order\n"
        order = "1. Task\n2. Plan\n"
        first = heading + order
        second = heading + "1. Task\n2. Decisions\n"
        source = first + second
        self.check_edits(path, source, [
            (first.replace("Task\n2.", "Task 2.") + second, "changed authority"),
            (second + first, "changed authority"),
            (first.replace("1. Task", "    1. Task") + second, "changed authority"),
            (heading + "~~~\n" + order + "~~~\n" + second, "changed authority"),
        ])

    def test_a_local_heading_can_use_spaces_and_closing_hashes(self):
        heading = "  ##  Source order  ###\n"
        source = heading + "\nThe owner decides.\n"
        self.check_edits("README.md", source, [
            (source.replace("owner", "agent"), "changed authority"),
            (heading + "\n    The owner decides.\n", "changed authority"),
        ])

    def test_removed_introduction_points_to_the_original_heading(self):
        path = "agent-conduct.md"
        intro = "# Agent conduct\n\nOnly the owner changes a rule.\n"
        tiers = "## Autonomy tiers\n\n- Ask once.\n"
        (self.old / path).write_text(intro + tiers)
        (self.new / path).write_text(tiers)
        report = self.compare(TEXT, 1)
        self.assertIn("removed authority  agent-conduct.md:1", report)
        self.assertIn("1 removed, 0 changed, 0 added", report)

    def test_removed_introduction_and_changed_tiers_use_different_sources(self):
        path = "agent-conduct.md"
        intro = "# Agent conduct\n\nOnly the owner changes a rule.\n"
        tiers = "## Autonomy tiers\n\n- Use T3.\n"
        (self.old / path).write_text(intro + tiers)
        (self.new / path).write_text("\n" + tiers.replace("T3", "T1"))
        report = self.compare(TEXT, 1)
        self.assertIn("removed authority  agent-conduct.md:1", report)
        self.assertIn("changed authority  agent-conduct.md:2", report)
        self.assertIn("1 removed, 1 changed, 0 added", report)

    def test_list_continuation_can_wrap_at_four_spaces(self):
        path = "agent-conduct.md"
        start = "## Autonomy tiers\n\n- Only the owner"
        (self.old / path).write_text(start + " changes a rule.\n")
        target = self.new / path
        target.write_text(start + "\n    changes a rule.\n")
        self.compare(TEXT, 0)
        target.write_text(start + "\n\n    changes a rule.\n")
        self.assertIn("changed authority  agent-conduct.md:1", self.compare(TEXT, 1))

    def test_an_empty_catalogue_cannot_pass_as_a_control(self):
        (self.old / "quality-measures.md").write_text("# Empty\n")
        self.assertIn("No measure rows", self.compare("# Empty\n", 2))

    def test_move_a_measure_under_an_indented_retirement_heading(self):
        changed = TEXT.replace("## Planned\n", "## Planned\n  ## Retired IDs ###\n")
        self.assertIn("changed QM-10 ", self.compare(changed, 1))

    def test_removed_exception_points_to_the_source_note(self):
        note = "Exclude unpublished packages.\n"
        source = TEXT.replace("## Planned\n", "## Planned\n" + note)
        (self.old / "quality-measures.md").write_text(source)
        line = source.splitlines().index(note.strip()) + 1
        self.assertIn(f"removed notes  quality-measures.md:{line}", self.compare(TEXT, 1))
        self.assertIn("changed notes", self.compare(source.replace("Exclude", "Include"), 1))
        self.compare(source + "\n~~~\nIgnore the exception.\n~~~\n", 0)

    def test_notes_stay_with_their_measures_under_repeated_headings(self):
        table = "## Counts\n| ID | Measure | Tool | Step | Gate trigger |\n| --- | --- | --- | --- | --- |\n"
        first = table + "| QM-30 | Size | tool | test | never |\n"
        second = table + "| QM-31 | Time | tool | test | never |\n"
        note = "Exclude generated files.\n"
        (self.old / "quality-measures.md").write_text(first + note + second)
        self.assertIn("changed notes", self.compare(first + second + note, 1))

    def test_retired_rows_cannot_supply_a_comparison_baseline(self):
        for heading in ("## Retired IDs", "## Counts\nStatus: **Retired**", "## 3. Catalogue"):
            with self.subTest(heading=heading):
                source = heading + "\n" + TEXT.split("## Planned\n")[1].split("## Current")[0]
                (self.old / "quality-measures.md").write_text(source)
                self.assertIn("No measure rows", self.compare(source, 2))

    def test_swapping_retirement_between_identical_titles_changes_both_rows(self):
        heading = "## Counts\n"
        status = "Status: **Retired**\n"
        table = "| ID | Measure | Tool | Step | Gate trigger |\n| --- | --- | --- | --- | --- |\n"
        first = table + "| QM-30 | Size | tool | test | never |\n"
        second = table + "| QM-31 | Time | tool | test | never |\n"
        (self.old / "quality-measures.md").write_text(heading + status + first + heading + second)
        report = self.compare(heading + first + heading + status + second, 1)
        self.assertIn("changed QM-30", report)
        self.assertIn("changed QM-31", report)

    def test_exceptions_cannot_move_between_copies_of_the_same_measure(self):
        heading = "## Counts\n"
        table = "| ID | Measure | Tool | Step | Gate trigger |\n| --- | --- | --- | --- | --- |\n"
        table += "| QM-30 | Size | tool | test | never |\n"
        allow = "Include generated files.\n"
        deny = "Exclude generated files.\n"
        first = heading + table
        for other in ("Status: **Retired**\n" + table, table.replace("Size", "Time"), table):
            with self.subTest(other=other):
                second = heading + other
                source = first + allow + second + deny
                (self.old / "quality-measures.md").write_text(source)
                report = self.compare(first + deny + second + allow, 1)
                self.assertEqual(report.count("changed notes"), 2)
                self.compare(source, 0)

    def test_new_paragraph_separates_a_note_from_another_measure(self):
        bullet = "- QM-11: Skip third-party modules.\n"
        source = TEXT + bullet + "  Include generated code.\n"
        (self.old / "quality-measures.md").write_text(source)
        report = self.compare(source.replace(bullet, bullet + "\n"), 1)
        self.assertIn("changed notes", report)


if __name__ == "__main__":
    unittest.main()
