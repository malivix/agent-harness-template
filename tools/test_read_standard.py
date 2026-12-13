"""Check the offline lookup against a project with local edits and a pack."""

import subprocess
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

TOOL = Path(__file__).with_name("read_standard.py").resolve()
CORE = """# Tests
Status: **Decided**
Owner: project

## Checks
### TEST-02 Local title
- Rule: Use local text.
- Checked by: review.
### TEST-020 Another rule
Ignore this one.

## Measures
| ID | Measure | Tool | Step | Gate trigger |
| --- | --- | --- | --- | --- |
| QM-10 (**Proposed**) | Local plan | tool | test | never |
| QM-10.part | A part | tool | test | never |

## Retired
| IDs | Why |
| --- | --- |
| QM-83, QM-154 to QM-159 | Retired together |

```md
### TEST-03 Fiction
```
"""
PACK = """# Pack
Status: **Proposed**

| Template rule | Pack form |
| --- | --- |
| TEST-02 | Extra check |
| TEST-03 | Example only |

| ID | Measure | Tool | Tier | Stage | Threshold | Step |
| --- | --- | --- | --- | --- | --- | --- |
| QM-10 | Local count | tool | fast | report | 0 | test |
"""


class ReadStandardTest(unittest.TestCase):
    def setUp(self):
        work = TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        (self.root / "core.md").write_text(CORE)
        self.pack = self.root / "pack" / "checks.md"
        self.pack.parent.mkdir()
        self.pack.write_text(PACK)

    def lookup(self, code, *ids):
        result = subprocess.run(
            [sys.executable, "-B", TOOL, self.root, *ids],
            check=False,
            timeout=10,
            capture_output=True,
            text=True,
            cwd=self.root,
        )
        self.assertEqual(result.returncode, code, result.stderr + result.stdout)
        return result.stdout + result.stderr

    def test_rule_with_local_edit_and_supplement(self):
        out = self.lookup(0, "TEST-02")
        for text in (
            "core.md:6",
            "Owner: project",
            "## Checks",
            CORE.split("## Checks\n")[1].split("### TEST-020")[0].strip(),
            "pack/checks.md:6",
            "Status: **Proposed**",
            "Template rule",
            "Extra check",
        ):
            self.assertIn(text, out)
        self.assertNotIn("TEST-020", out)
        self.assertNotIn("Example only", out)

    def test_repeated_measure_keeps_both_headers_and_stages(self):
        out = self.lookup(0, "QM-10")
        for text in (
            "Gate trigger",
            "(**Proposed**)",
            "Local plan",
            "Threshold",
            "fast | report",
        ):
            self.assertIn(text, out)
        self.assertNotIn("A part", out)
        self.assertNotIn("Local plan", self.lookup(0, "QM-10.part"))

    def test_references_and_examples_do_not_supply_missing_definitions(self):
        out = self.lookup(1, "TEST-02", "TEST-03", "QM-156", "QM-160")
        self.assertIn("Extra check", out)
        self.assertIn("Example only", out)
        self.assertIn("## Retired", out)
        self.assertNotIn("Fiction", out)
        for key in ("TEST-03", "QM-156", "QM-160"):
            self.assertIn(f"no definition for `{key}` (lookup-missing)", out)
        self.assertNotIn("Retired together", self.lookup(1, "QM-160"))

    def test_link_does_not_restore_deleted_pack_definition(self):
        self.pack.rename(self.root / "saved.txt")
        self.pack.symlink_to(self.root / "saved.txt")
        self.assertNotIn("Extra check", self.lookup(1, "TEST-03"))

    def test_invalid_input_and_unreadable_text(self):
        self.assertIn("ID", self.lookup(2, "TEST-02.*"))
        self.pack.write_bytes(b"\xff")
        self.assertNotIn("Use local text", self.lookup(2, "TEST-02"))

    def test_exact_width_and_suffix_in_assignment_lists(self):
        self.pack.write_text("| QM-01 to QM-09, QM-15, QM-22 | pack |\n")
        for key in ("QM-05", "QM-15", "QM-22"):
            self.assertIn("Related row", self.lookup(1, key))
        for key in ("QM-5", "QM-005", "QM-05.part"):
            self.assertNotIn("Related row", self.lookup(1, key))

    def test_unknown_columns_cannot_define_a_measure(self):
        self.pack.write_text(PACK.replace("Threshold", "Unknown"))
        (self.root / "core.md").unlink()
        out = self.lookup(1, "QM-10")
        self.assertIn("Related row", out)
        self.assertIn("Unknown", out)

    def test_headings_without_rules_do_not_define_an_id(self):
        (self.root / "plan.md").write_text(
            "### TEST-11 Missing rule\nSee TEST-02.\n### QM-99 Reference\n"
        )
        out = self.lookup(1, "TEST-11", "QM-99")
        self.assertIn("no definition for `TEST-11` (lookup-missing)", out)
        self.assertIn("no definition for `QM-99` (lookup-missing)", out)

    def test_partial_rule_and_group_row_do_not_define_the_base_id(self):
        (self.root / "core.md").write_text(
            CORE.replace("TEST-02 Local", "TEST-02.part Local").replace(
                "QM-10 (**Proposed**)", "QM-10 to QM-19"
            )
        )
        self.pack.unlink()
        out = self.lookup(1, "TEST-02", "QM-10")
        self.assertIn("no definition for `TEST-02` (lookup-missing)", out)
        self.assertIn("no definition for `QM-10` (lookup-missing)", out)
        self.assertNotIn("Local title", out)
        self.assertIn("Local title", self.lookup(0, "TEST-02.part"))

    def test_indented_fence_cannot_end_an_example(self):
        self.pack.write_text(
            "~~~md\n    ~~~\n### TEST-11 Example\n- Rule: Ignore.\n~~~\n"
            "### TEST-12 After\n- Rule: Read this.\n"
        )
        out = self.lookup(1, "TEST-11", "TEST-12")
        self.assertNotIn("Ignore.", out)
        self.assertIn("Read this.", out)

    def test_assignment_and_exclusion_in_standard_columns(self):
        (self.root / "core.md").unlink()
        for cell in ("QM-10, QM-11", "QM-10 excluded"):
            self.pack.write_text(PACK.replace("QM-10", cell))
            self.assertIn("Related row", self.lookup(1, "QM-10"))

    def test_exact_suffix_with_a_final_hyphen(self):
        self.pack.write_text(PACK.replace("QM-10", "QM-10.local-"))
        self.assertIn("Local count", self.lookup(0, "QM-10.local-"))

    def test_read_error_identifies_the_file(self):
        self.pack.write_bytes(b"\xff")
        self.assertIn("pack/checks.md", self.lookup(2, "TEST-02"))

    def test_reference_sections_override_measure_columns_and_rule_markers(self):
        pack_body = PACK.partition("\n")[2]
        (self.root / "core.md").unlink()
        for heading in (
            "## 8. Not in the template",
            "## Retired IDs",
            "## 7. Rows in language packs",
            "## Rules in language packs",
            "## 1.6 Proposed row changes",
        ):
            self.pack.write_text(
                f"{heading}\n{pack_body}\n### TEST-11 Old rule\n- Rule: Ignore.\n"
            )
            out = self.lookup(1, "QM-10", "TEST-11")
            self.assertIn("Related row", out)
            self.assertIn("lookup-missing", out)
            self.assertNotIn("Staged measure", out)
            self.assertNotIn("  Rule\n", out)

    def test_scoped_status_retains_its_heading(self):
        self.pack.write_text(
            "# Pack\n## Limits\nStatus: **Proposed**\n## Checks\n"
            + PACK.split("**Proposed**\n")[1]
        )
        self.assertIn("## Limits\nStatus: **Proposed**", self.lookup(0, "TEST-02"))

    def test_catalogue_distinguishes_retirement_from_a_numbered_section(self):
        (self.root / "core.md").unlink()
        rows = PACK.partition("**Proposed**\n")[2]
        self.pack.write_text("## 3. Catalogue\n" + rows)
        self.assertIn("Related row", self.lookup(1, "QM-10"))
        self.pack.write_text("## 3. Catalogue\n### 3.1 Checks\n" + rows)
        self.assertIn("Staged measure", self.lookup(0, "QM-10"))

    def test_measure_includes_its_section_notes_once_with_sources(self):
        self.pack.write_text(
            "# Pack\n## Scope\nUse the local exception.\n\n"
            + PACK.partition("**Proposed**\n")[2]
            + "| QM-11 | Second count | tool | full | report | 0 | test |\n"
            + "Skip unpublished packages.\n"
            "~~~md\n## Wrong section\nIgnore the exception.\n~~~\n"
            "## Scope\nUnrelated text.\n"
        )
        output = self.lookup(0, "QM-10", "QM-11")
        self.assertIn("pack/checks.md:3  Section notes", output)
        self.assertEqual(output.count("Use the local exception."), 1)
        self.assertEqual(output.count("Skip unpublished packages."), 1)
        self.assertNotIn("Ignore the exception.", output)
        self.assertNotIn("Unrelated text.", output)
        self.assertNotIn("Example only", output)

    def test_local_measure_keeps_the_applicable_exception_and_continuation(self):
        self.pack.write_text(
            "## Counts\n"
            "Exceptions apply to these counts.\n"
            "- QM-10: Exclude generated files.\n"
            "  Include local edits.\n"
            "- QM-10.part: A different part.\n"
            "  Keep generated files.\n"
            + PACK.partition("**Proposed**\n")[2]
        )
        output = self.lookup(0, "QM-10")
        self.assertIn("Exceptions apply to these counts.", output)
        self.assertIn("- QM-10: Exclude generated files.\n  Include local edits.", output)
        self.assertNotIn("A different part.", output)
        self.assertNotIn("Keep generated files.", output)

    def test_retired_status_cannot_supply_a_rule_or_measure(self):
        for status in ("Status: **Retired**. Keep the history.", "Status: Retired"):
            with self.subTest(status=status):
                (self.root / "core.md").write_text(CORE.replace("Status: **Decided**", status))
                self.pack.unlink(missing_ok=True)
                output = self.lookup(1, "TEST-02", "QM-10")
                self.assertIn("Related heading", output)
                self.assertIn("Related row", output)
                self.assertEqual(output.count("(lookup-missing)"), 2)

    def test_retirement_scope_stops_at_a_peer_heading(self):
        self.pack.write_text(
            "# Pack\n## Counts\nStatus: **Retired**\n"
            "### TEST-11 Old\n- Rule: Use old text.\n"
            "## Counts\n### TEST-12 New\n- Rule: Use new text.\n"
            "  ## Retired IDs ###\n### TEST-13 Old\n- Rule: Previous text.\n"
        )
        output = self.lookup(1, "TEST-11", "TEST-12", "TEST-13")
        self.assertIn("no definition for `TEST-11`", output)
        self.assertIn("no definition for `TEST-13`", output)
        self.assertNotIn("no definition for `TEST-12`", output)
        self.assertIn("Use new text.", output)

    def test_do_not_label_an_active_peer_with_a_retired_status(self):
        self.pack.write_text(
            "# Pack\nStatus: **Decided**\n## Counts\nStatus: **Retired**\n"
            "### TEST-11 Old\n- Rule: Use old text.\n"
            "## Counts\n### TEST-12 New\n- Rule: Use new text.\n"
        )
        self.assertIn("Status: **Retired**", self.lookup(1, "TEST-11"))
        output = self.lookup(0, "TEST-12")
        self.assertIn("Status: **Decided**", output)
        self.assertNotIn("Status: **Retired**", output)
