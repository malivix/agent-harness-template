"""Check the size report without installing the runner."""

from contextlib import redirect_stdout
from io import StringIO
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

if __package__:
    from . import probe_template
else:
    import probe_template


class SizeReportTest(unittest.TestCase):
    def setUp(self):
        work = TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        (self.root / "AGENTS.md").write_text("one\ttwo\n")

    def report(self):
        output = StringIO()
        with redirect_stdout(output):
            probe_template.print_sizes(self.root)
        return output.getvalue().splitlines()

    def test_counts_only_regular_markdown_and_orders_ties_by_path(self):
        for name in ("z", "a", "m"):
            folder = self.root / name
            folder.mkdir()
            (folder / "guide.md").write_text("## Title\nText\n")
        (self.root / "a" / "empty.md").write_text("")
        (self.root / "a" / "notes.txt").write_text("Do not count this.")
        (self.root / "map.md").symlink_to("AGENTS.md")
        (self.root / "alias").symlink_to("a", target_is_directory=True)
        self.assertEqual(self.report(), [
            "Markdown files 5, words 11, AGENTS.md words 2",
            "Largest folders (words) 3 a, 3 m, 3 z",
            "Largest sections (words) 3 a/guide.md:1, 3 m/guide.md:1, 3 z/guide.md:1",
        ])

    def test_groups_subheadings_and_fenced_examples_with_their_section(self):
        docs = self.root / "docs" / "standards"
        docs.mkdir(parents=True)
        (docs / "guide.md").write_text(
            "# Guide\nIntro\n## Rule\n### Detail\n````\n```\n## Example\n````\n"
            "## Rule\n~~~text\n## Example\n~~~\n"
        )
        (docs / "more.md").write_text("One")
        self.assertEqual(self.report(), [
            "Markdown files 3, words 21, AGENTS.md words 2",
            "Largest folders (words) 19 docs/standards, 2 .",
            "Largest sections (words) 9 docs/standards/guide.md:3, "
            "6 docs/standards/guide.md:9, 3 docs/standards/guide.md:1",
        ])


if __name__ == "__main__":
    unittest.main()
