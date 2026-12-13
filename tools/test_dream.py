"""Exercise the optional Dream reader in a disposable project."""

import subprocess
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

SKILL = Path(".agents/skills/dream")
SCRIPT = SKILL / "scripts/review"
TEMPLATE = Path(__file__).resolve().parents[1] / "template"


class DreamReview(unittest.TestCase):
    def setUp(self):
        work = TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        (self.root / "docs").mkdir()
        self.note = self.root / "docs/source.md"
        self.note.write_text(
            "# Plans\nPrivate example\n## Island\nOne reviewer.\n"
            "### Wave\nRecheck after rebase.\n## Mainland\nTwo reviewers.\n"
        )
        self.script = TEMPLATE / SCRIPT

    def review(self, *args, error=False):
        result = subprocess.run(
            [sys.executable, "-I", "-B", self.script, *args],
            cwd=self.root,
            text=True,
            capture_output=True,
            check=False,
            timeout=5,
        )
        self.assertNotIn("Private", result.stdout + result.stderr)
        if error:
            self.assertEqual(result.returncode, 2, result)
            self.assertEqual(result.stdout, "")
            self.assertIn("help:", result.stderr)
            return result.stderr
        self.assertEqual(result.returncode, 0, result)
        return result.stdout

    def test_find_the_source_and_parent_conditions_without_copying_text(self):
        before = self.note.read_bytes()
        args = ("--find", "wave", "--find", "rebase", "docs/source.md")
        report = self.review(*args)
        self.assertIn("read 1:5-6 scope 1-2,3-4", report)
        self.assertNotIn("Mainland", report)
        self.assertEqual(self.review(*args), report)
        self.assertEqual(self.note.read_bytes(), before)
        self.assertIn("0 matches", self.review("--find", "absent", "docs/source.md"))

    def test_require_the_same_sources_in_the_same_order(self):
        other = self.root / "docs/other.md"
        other.write_text("# Other\nPrivate example\n")
        args = ("--find", "Wave", "docs/source.md", "docs/other.md")
        first = self.review(*args)
        self.assertRegex(first, r"^snapshot [a-f0-9]{64}\n")
        check = ("--expect", first.split()[1])
        self.assertEqual(self.review(*check, *args), first)
        self.review(*check, *args[:-1], error=True)
        self.review(*check, *args[:2], *args[2:][::-1], error=True)
        other.write_text("# Other\nPrivate correction\n")
        self.assertIn("changed", self.review(*check, *args, error=True))
        other.write_text("# Other\nPrivate example\n")
        self.assertEqual(self.review(*check, *args), first)
        self.note.write_text(self.note.read_text().replace("One", "Two"))
        self.assertIn("changed", self.review(*check, *args, error=True))
        self.assertNotEqual(first, self.review(*args))

    def test_refuse_an_incomplete_scan(self):
        import os

        (self.root / "link").symlink_to(self.note.parent)
        (self.note.parent / "copy.md").symlink_to(self.note)
        os.mkfifo(self.note.parent / "pipe.md")
        for path in (
            "docs/pipe.md",
            "../outside.md",
            "link/source.md",
            ".env",
            "docs/source.md",
            "docs/missing.md",
            ".codex/private.md",
            "docs/copy.md",
            "docs/../docs/source.md",
        ):
            with self.subTest(path=path):
                self.review("--find", "wave", "docs/source.md", path, error=True)
        for data in (b"\x00", b"\xff", b"x" * 1048577):
            self.note.write_bytes(data)
            self.review("--find", "wave", "docs/source.md", error=True)

    def test_examples_are_not_claims(self):
        self.note.write_text(
            "# Rules\n~~~text\n## Example\nrecheck after rebase\n~~~\n"
            "## Actual\n    recheck after rebase\n\n````\n```\n## False\n````\n"
            "Recheck after rebase.\n"
        )
        result = self.review("--find", "rebase", "docs/source.md")
        self.assertIn("1 matches", result)
        self.assertIn("read 1:6-13 scope 1-5", result)

    def test_due_dates_and_exact_repeats_are_only_candidates(self):
        a = self.root / "docs/source.md"
        b = self.root / "docs/other.md"
        a.write_text("# First\nRecheck: 2026-03-01\n\n## Mainland\nPrivate example\n")
        b.write_text("# Second\nRecheck: 2026-03-02\n\n## Island\nPrivate example\n")
        args = ("--as-of", "2026-03-01", "docs/source.md", "docs/other.md")
        before = [p.read_bytes() for p in (a, b)]
        report = self.review(*args)
        self.assertIn("due 1:2", report)
        self.assertNotIn("due 2:", report)
        self.assertIn("repeat 1:5-5 2:5-5", report)
        self.assertEqual([p.read_bytes() for p in (a, b)], before)
        for text in (
            "Private example except after review.",
            "```\nPrivate example\n```",
            "Private example\nOnly with an independent reviewer.",
        ):
            b.write_text("# Second\n" + text)
            self.assertIn("0 repeats", self.review(*args))
        b.write_text("# Second\nRecheck: 2026-02-31\n")
        self.assertIn("date", self.review(*args, error=True))

    def test_show_omissions_without_losing_counts(self):
        self.note.write_text("## Repeated\nPrivate example\n" * 501)
        for options, label in (
            (("--as-of", "2026-02-28"), "500 repeats"),
            (("--find", "repeated"), "501 matches"),
        ):
            report = self.review(*options, "docs/source.md")
            self.assertIn(label, report)
            self.assertIn("omitted", report)
            self.assertLessEqual(len(report.splitlines()), 12)

    def test_both_clients_use_the_installed_reader(self):
        if __package__:
            from .check_existing import INIT, RUNNER, run
        else:
            from check_existing import INIT, RUNNER, run

        status, _ = run(RUNNER, self.root, INIT)
        self.assertEqual(status, 0)
        installed = self.root / SKILL / "SKILL.md"
        self.assertTrue(installed.is_file())
        self.assertTrue(installed.samefile(self.root / ".claude/skills/dream/SKILL.md"))
        self.assertEqual(
            installed.read_bytes(), (TEMPLATE / SKILL / "SKILL.md").read_bytes()
        )
        self.script = self.root / SCRIPT
        self.assertIn("read 1:5-6", self.review("--find", "Wave", "docs/source.md"))
        self.script = self.root / ".claude/skills/dream/scripts/review"
        self.assertIn("read 1:5-6", self.review("--find", "Wave", "docs/source.md"))

    def test_repeat_and_due_rows_keep_both_contexts(self):
        self.note.write_text(
            "# Plans\nRecheck: 2026-03-01\n\n## Island\nPermit.\n"
            "### One\nPrivate example\n## Mainland\nDeny.\n"
            "### Two\nPrivate example\n"
        )
        output = self.review("--as-of", "2026-04-01", "docs/source.md")
        self.assertIn("due 1:2 scope 1-3", output)
        self.assertIn("repeat 1:7-7 1:11-11 scope 1-3,4-5,6-7 / 1-3,8-9,10-11", output)

    def test_show_all_dates_but_bound_each_list(self):
        files = []
        for i in range(9):
            files.append(f"docs/record{i}.md")
            (self.root / files[-1]).write_text(
                "# File\nRecheck: 2026-01-01\n\nPrivate example\n"
            )
        report = self.review("--as-of", "2026-01-01", *files)
        self.assertIn("9 due", report)
        self.assertIn("16 repeats", report)
        self.assertLessEqual(len(report.splitlines()), 12)

    def test_reject_ambiguous_line_numbers_or_unclosed_examples(self):
        for text in ("# Two\rPrivate example", "~~~\nPrivate example\n"):
            self.note.write_text(text)
            self.review("--find", "example", "docs/source.md", error=True)

    def test_find_keeps_the_exception_in_a_subsection(self):
        self.note.write_text(
            "# Plans\n## Wave\nOne review.\n### Exception\nTwo reviews.\n"
            "#### Evidence\nLine.\n### Withdrawal\nPending.\n## Next\nUnrelated.\n"
        )
        self.assertIn(
            "read 1:2-9 scope 1-1", self.review("--find", "Wave", "docs/source.md")
        )
        self.assertIn(
            "read 1:4-7 scope 1-1,2-3",
            self.review("--find", "Exception", "docs/source.md"),
        )

    def test_follow_the_heading_instead_of_the_label(self):
        self.note.write_text(
            "# Plans\n## Other\nRead the worker trial.\n## Who runs a test?\n"
            "Mainland.\n### Exception\nIsland.\n## Ending\nDone.\n"
        )
        self.assertIn(
            "read 1:4-7 scope 1-1",
            self.review("--anchor", "who-runs-a-test", "docs/source.md"),
        )
        self.assertIn(
            "0 matches", self.review("--anchor", "worker-trial", "docs/source.md")
        )
        self.note.write_text(self.note.read_text() + "## Who runs a test?\n")
        self.assertIn(
            "2 matches", self.review("--anchor", "who-runs-a-test", "docs/source.md")
        )

    def test_refuse_linked_directory_within_docs_and_duplicate_inodes(self):
        import os

        inside = self.note.parent / "notes"
        inside.mkdir()
        (inside / "source.md").write_text("Private example")
        (self.note.parent / "alias").symlink_to(inside)
        os.link(self.note, self.note.parent / "other.md")
        self.review("--find", "example", "docs/alias/source.md", error=True)
        self.review("--find", "example", "docs/source.md", "docs/other.md", error=True)
        self.assertIn(
            "1 matches", self.review("--find", "example", "docs/notes/source.md")
        )

    def run_with_hook(self, trigger, *args):
        program = f"""import os, runpy, sys
{trigger}
sys.argv = sys.argv[1:]
runpy.run_path(sys.argv[0], run_name="__main__")
"""
        return subprocess.run(
            [sys.executable, "-I", "-B", "-c", program, self.script, *args],
            cwd=self.root, text=True, capture_output=True, timeout=5,
        )

    def test_reject_an_intervening_edit_before_display(self):
        # Swap the first document while the reader opens the second.
        (self.note.parent / "other.md").write_text("Private example")
        (self.root / "replacement").write_text("Private correction")
        trigger = """
def edit(event, args):
    if event == 'open' and args[0] == 'other.md' and os.path.exists('replacement'):
        os.replace('replacement', 'docs/source.md')
sys.addaudithook(edit)
"""
        result = self.run_with_hook(
            trigger, "--find", "Wave", "docs/source.md", "docs/other.md"
        )
        self.assertEqual(self.note.read_text(), "Private correction")
        self.assertEqual(result.returncode, 2)
        self.assertEqual(result.stdout, "")
        self.assertIn("sources changed", result.stderr)

    def test_reject_a_mixed_pair_even_when_both_scans_agree(self):
        # Each published folder has matching revisions. Swap after opening
        # the parent of each file, so an unchecked scan always reads 1, 2.
        for folder, version in (("live", "One"), ("other", "Two")):
            directory = self.root / "docs" / folder
            directory.mkdir()
            for name in ("a.md", "b.md"):
                (directory / name).write_text(f"# Wave\n{version}\n")
        trigger = """
def swap(event, args):
    if event == 'open' and args[0] in ('a.md', 'b.md'):
        os.rename('docs/live', 'docs/holding')
        os.rename('docs/other', 'docs/live')
        os.rename('docs/holding', 'docs/other')
sys.addaudithook(swap)
"""
        for flags in ((), ("--siblings",)):
            with self.subTest(flags=flags):
                args = (*flags, "--anchor", "wave", "docs/live/a.md", "docs/live/b.md")
                self.assertIn("2 matches", self.review(*args))
                result = self.run_with_hook(trigger, *args)
                self.assertEqual(result.returncode, 2, result)
                self.assertEqual(result.stdout, "")
                self.assertIn("folder changed", result.stderr)
                self.assertIn("help:", result.stderr)
                self.assertIn("2 matches", self.review(*args))

    def test_reject_repeated_file_swaps_in_one_folder(self):
        # Move through (1,1) -> (2,1) -> (2,2) and back. The pair (1,2)
        # never exists, but both scans read it if they check only bytes.
        args = ("--anchor", "wave", "docs/a.md", "docs/b.md")
        for letter in "ab":
            (self.note.parent / f"{letter}.md").write_text("# Wave\nOne\n")
        trigger = """
def change(event, args):
    if event != 'open' or args[0] not in ('a.md', 'b.md'):
        return
    first = args[0] == 'a.md'
    for letter in ('ba' if first else 'ab'):
        with open('next', 'w') as f:
            f.write('# Wave\\n' + ('One' if first else 'Two') + '\\n')
        os.replace('next', 'docs/' + letter + '.md')
sys.addaudithook(change)
"""
        self.assertIn("2 matches", self.review(*args))
        result = self.run_with_hook(trigger, "--repeat", "start", *args)
        self.assertEqual(result.returncode, 2, result)
        self.assertEqual(result.stdout, "")
        self.assertIn("sources changed", result.stderr)
        self.assertIn("help:", result.stderr)
        self.assertIn("2 matches", self.review(*args))

    def test_refuse_a_status_change_alone_during_the_second_scan(self):
        # Supply two readings of the file clock. Keep all other fields.
        trigger = """
actual = os.fstat
seen = 0
def timed(fd):
    global seen
    info = actual(fd)
    if os.path.samestat(info, os.stat('docs/source.md')):
        seen += 1
        if seen == 2:
            class Changed:
                st_ctime_ns = info.st_ctime_ns + 1
                def __getattr__(self, field):
                    return getattr(info, field)
            return Changed()
    return info
os.fstat = timed
"""
        result = self.run_with_hook(trigger, "--anchor", "wave", "docs/source.md")
        self.assertEqual(result.returncode, 2, result)
        self.assertEqual(result.stdout, "")
        self.assertIn("sources changed", result.stderr)

    def test_refuse_temporary_in_place_correction_during_a_repeat(self):
        import os

        os.utime(self.note, (2, 2))
        before = self.note.stat()
        other = self.note.parent / "other.md"
        other.write_text("# Wave\nKeep this.\n")
        args = ("--siblings", "--anchor", "wave", "docs/source.md", "docs/other.md")
        token = self.review("--repeat", "start", *args).split()[1]
        repeat = ("--repeat", token, *args)
        trigger = """
def change(event, args):
    if event == 'open' and args[0] == 'other.md':
        path = 'docs/source.md'
        with open(path, 'r+b') as f:
            original = f.read()
            f.seek(0)
            f.write(original.replace(b'One', b'Two'))
            f.seek(0)
            f.write(original)
        os.utime(path, (1, 1))
sys.addaudithook(change)
"""
        result = self.run_with_hook(trigger, *repeat)
        self.assertIn("One reviewer.", self.note.read_text())
        after = self.note.stat()
        self.assertEqual(after.st_mtime, 1)
        self.assertEqual(after.st_ino, before.st_ino)
        self.assertEqual(after.st_size, before.st_size)
        self.assertNotEqual(after.st_mtime_ns, before.st_mtime_ns)
        self.assertEqual(result.returncode, 2, result)
        self.assertEqual(result.stdout, "")
        self.assertIn("sources changed", result.stderr)
        self.assertEqual(self.review(*repeat), "same lookup\n")

    def test_refuse_an_edit_after_the_first_file_was_read_twice(self):
        (self.note.parent / "other.md").write_text("# Wave\nKeep this.\n")
        trigger = """
count = 0
def change(event, args):
    global count
    if event == 'open' and args[0] == 'other.md':
        count += 1
        if count == 2:
            with open('docs/source.md', 'w') as f:
                f.write('Private correction')
sys.addaudithook(change)
"""
        result = self.run_with_hook(
            trigger, "--related", "wave", "docs/source.md", "docs/other.md"
        )
        self.assertEqual(self.note.read_text(), "Private correction")
        self.assertEqual(result.returncode, 2, result)
        self.assertEqual(result.stdout, "")
        self.assertNotIn("Private", result.stderr)
        self.assertIn("sources changed", result.stderr)

    def test_reject_ambiguous_parent_spellings_before_a_mixed_read(self):
        for lower, alias in (
            ("live", "LIVE"),
            ("café", "cafe\u0301"),
            # Reorder accents before folding the combining Greek iota.
            ("a\u0345\u0301", "a\u0301\u0345"),
        ):
            for name in (lower, alias):
                for part in ("one", "two"):
                    directory = self.root / "docs" / name / part
                    directory.mkdir(parents=True, exist_ok=True)
                    (directory / "rule.md").write_text("# Wave\nOne.\n")
            for flags in ((), ("--siblings",)):
                with self.subTest(alias=alias, flags=flags):
                    args = (*flags, "--anchor", "wave", f"docs/{lower}/one/rule.md")
                    stable = self.review(*args, f"docs/{lower}/two/rule.md")
                    self.assertIn("2 matches", stable)
                    error = self.review(*args, f"docs/{alias}/two/rule.md", error=True)
                    self.assertIn("ambiguous folder", error)

    def test_repeat_includes_each_child_exception(self):
        self.note.write_text(
            "# Plans\n## Wave\nOne review.\n### Exception\nTwo if rebased.\n"
            "## Island\nOne review.\n### Exception\nTwo if urgent.\n"
        )
        output = self.review("--as-of", "2026-04-01", "docs/source.md")
        self.assertIn("repeat 1:3-3 1:7-7 scope 1-1,2-5 / 1-1,6-9", output)

    def test_indented_heading_changes_authority(self):
        self.note.write_text(
            "# Plans\n## Active\nSingle review.\n### Other\n...\n"
            "  ## Withdrawn\nNo merges.\n   ### Wave\nOnly with review.\n"
        )
        self.assertIn(
            "read 1:8-9 scope 1-1,6-7",
            self.review("--anchor", "wave", "docs/source.md"),
        )
        self.assertIn(
            "read 1:6-9 scope 1-1", self.review("--find", "withdrawn", "docs/source.md")
        )

    def test_related_finds_a_correction_that_points_back(self):
        other = self.root / "docs/changes.md"
        other.write_text(
            "# Changes\n## Pending\nNo effect.\n## Correction\n"
            "Replace [earlier rule](source.md#wave).\n### Except\nKeep the review.\n"
        )
        files = ("docs/source.md", "docs/changes.md")
        self.assertNotIn("read 2:", self.review("--anchor", "wave", *files))
        report = self.review("--related", "wave", *files)
        self.assertIn("read 1:5-6 scope 1-2,3-4", report)
        self.assertIn("read 2:4-7 scope 1-1", report)
        self.assertNotIn("read 2:2-", report)
        self.assertIn("2 matches (0 omitted)", report)

    def test_follow_a_chain_in_both_directions_without_crossing_projects(self):
        (self.note.parent / "extra").mkdir()
        other = self.note.parent / "extra/other.md"
        self.note.write_text("# Plans\n## Wave\nSee [hold](extra/other.md#hold).\n")
        other.write_text(
            "# Island\n## Hold\nSee [start](../source.md#wave).\n"
            "## End\nCorrect [hold](#hold).\n"
            "## Unrelated\nThe other Wave.\n"
        )
        files = ("docs/source.md", "docs/extra/other.md")
        result = self.review("--related", "wave", *files)
        self.assertIn("3 matches (0 omitted)", result)
        self.assertIn("read 2:2-3 scope 1-1", result)
        self.assertIn("read 2:4-5 scope 1-1", result)
        self.assertNotIn("read 2:6-", result)
        self.assertEqual(self.review("--related", "wave", *files), result)
        self.assertIn("0 matches", self.review("--related", "unknown", *files))

    def test_do_not_open_unselected_sources(self):
        import os

        os.mkfifo(self.note.parent / "blocked.md")
        self.note.write_text("# Wave\n[Private title](blocked.md#hold)\n")
        result = self.review("--related", "wave", "docs/source.md")
        self.assertIn("unresolved 1:2", result)
        self.assertNotIn("blocked", result)

    def test_related_follows_scope_and_children_before_a_decision(self):
        self.note.write_text(
            "# Plans\n## Island\nRead [policy](#policy).\n"
            "### Wave\nOne review.\n#### Exception\n[Case](#case).\n"
            "## Policy\nTwo reviews for a rebase.\n"
            "## Case\nRevision changed.\n"
            "## Correction\nReplaces [exception](#exception).\n"
            "## Other\n~~~\n[Example](#wave)\n~~~\n"
        )
        output = self.review("--related", "wave", "docs/source.md")
        self.assertIn("4 matches (0 omitted)", output)
        self.assertIn("read 1:4-7 scope 1-1,2-3", output)
        self.assertIn("read 1:8-9", output)
        self.assertIn("read 1:10-11", output)
        self.assertIn("read 1:12-13", output)
        self.assertNotIn("read 1:14-", output)

    def test_related_marks_ambiguity_and_caps_reported_positions(self):
        self.note.write_text(
            "# Plans\n## Entry\nCompare [notes](#policy).\n"
            + "## Policy\nOne review.\n" * 7
        )
        result = self.review("--related", "entry", "docs/source.md")
        self.assertIn("unresolved 1:3", result)
        self.assertIn("8 matches (4 omitted)", result)
        self.assertIn("ambiguous", result)
        self.assertLessEqual(len(result.splitlines()), 12)

    def test_related_distinguishes_same_filename_in_two_folders(self):
        for folder in ("a", "b"):
            path = self.note.parent / folder
            path.mkdir()
            (path / "index.md").write_text("# Status\n## Notice\nOne review.\n")
        self.note.write_text("# Plans\n## Entry\n[Private title](a/index.md#notice)\n")
        args = (
            "--related",
            "entry",
            "docs/source.md",
            "docs/a/index.md",
            "docs/b/index.md",
        )
        first = self.review(*args)
        self.assertIn("read 2:2-3", first)
        self.assertNotIn("read 3:", first)
        self.note.write_text("# Plans\n## Entry\n[Private title](b/index.md#notice)\n")
        self.assertIn(
            "changed", self.review("--expect", first.split()[1], *args, error=True)
        )
        self.assertIn("read 3:2-3", self.review(*args))

    def test_related_warnings_include_ambiguous_starting_headings(self):
        self.note.write_text("# Plans\n## Entry\nOne review.\n## Entry\nNone.\n")
        result = self.review("--related", "entry", "docs/source.md")
        self.assertIn("ambiguous", result)
        self.assertIn("2 matches", result)

    def test_parent_that_cites_its_child_can_have_a_sibling_exception(self):
        self.note.write_text(
            "# Plans\n## Change\nThis change replaces [wave](#wave).\n"
            "### Wave\nOne review.\n### Exception\nTwo on Friday.\n"
            "## Separate\nAnother rule.\n"
        )
        output = self.review("--related", "wave", "docs/source.md")
        self.assertIn("read 1:2-7 scope 1-1", output)

    def test_related_stops_when_short_lines_fill_the_index(self):
        first = "docs/source.md"
        self.note.write_text("# A\n" * 32768)
        other = self.note.parent / "other.md"
        other.write_text("# B\n" + "[x](#b)\n" * 32768)
        error = self.review("--related", "a", first, "docs/other.md", error=True)
        self.assertIn("index full", error)
        self.assertIn("read the sources directly", error)

    def test_related_preamble_cannot_hide_a_cited_heading(self):
        self.note.write_text(
            "[See](#wave)\n# Wave\nOne review.\n# Exception\nTwo reviews.\n"
        )
        output = self.review("--related", "wave", "docs/source.md")
        self.assertIn("read 1:1-5 scope -", output)

    def test_related_warns_about_a_withdrawal_in_a_nested_list(self):
        other = self.note.parent / "news.md"
        other.write_text(
            "# News\n## Withdrawal\n1. Stop releases.\n"
            "    - Revokes [Wave](source.md#wave).\n"
            "~~~\n    - [Example](source.md#wave)\n~~~\n"
        )
        output = self.review("--related", "wave", "docs/source.md", "docs/news.md")
        self.assertIn("1 unresolved (0 omitted)", output)
        self.assertIn("unresolved 2:4", output)

    def test_repeat_request_rejects_a_changed_lookup_even_with_the_same_range(self):
        path = "docs/source.md"
        original = self.review("--repeat", "start", "--find", "Wave", path)
        same_place = self.review("--repeat", "start", "--find", "rebase", path)
        self.assertEqual(original.splitlines()[1:], same_place.splitlines()[1:])
        for query in (
            ("--find", "rebase"),
            ("--find", "Mainland"),
            ("--anchor", "wave"),
            ("--related", "wave"),
            ("--find", "Wave", "--find", "rebase"),
        ):
            with self.subTest(query=query):
                error = self.review(
                    "--repeat", original.split()[1], *query, path, error=True
                )
                self.assertIn("request", error)

    def test_repeat_request_rejects_a_different_review_date(self):
        self.note.write_text("# Plans\nRecheck: 2026-03-01\n")
        path = "docs/source.md"
        earlier = self.review("--repeat", "start", "--as-of", "2026-02-28", path)
        self.assertIn("0 due", earlier)
        self.assertIn("1 due", self.review("--as-of", "2026-03-01", path))
        self.review(
            "--repeat", earlier.split()[1], "--as-of", "2026-03-01", path, error=True
        )

    def test_repeat_request_preserves_term_boundaries_and_file_identity(self):
        path = "docs/source.md"
        first = self.review("--repeat", "start", "--find", "ab", "--find", "c", path)
        self.review(
            "--repeat",
            first.split()[1],
            "--find",
            "a",
            "--find",
            "bc",
            path,
            error=True,
        )
        other = self.note.parent / "other.md"
        other.write_bytes(self.note.read_bytes())
        self.review(
            "--repeat",
            first.split()[1],
            "--find",
            "ab",
            "--find",
            "c",
            "docs/other.md",
            error=True,
        )

    def test_repeat_request_rejects_a_source_only_snapshot(self):
        args = ("--anchor", "wave", "docs/source.md")
        first = self.review(*args)
        snapshot = first.split()[1]
        self.assertEqual(self.review("--expect", snapshot, *args), first)
        self.review("--repeat", snapshot, *args, error=True)

    def test_repeat_request_replays_each_request_exactly(self):
        path = "docs/source.md"
        for query in (
            ("--anchor", "wave"),
            ("--related", "wave"),
            ("--find", "Wave", "--find", "rebase"),
            ("--as-of", "2026-03-01"),
        ):
            with self.subTest(query=query):
                original = self.review("--repeat", "start", *query, path)
                repeated = self.review(*query, path, "--repeat", original.split()[1])
                self.assertEqual("same lookup\n", repeated)

    def test_repeat_request_rejects_a_changed_source_even_with_identical_rows(self):
        path = "docs/source.md"
        args = ("--related", "wave", path)
        first = self.review("--repeat", "start", *args)
        self.assertRegex(first, r"^receipt [a-f0-9]{64}\n")
        self.assertEqual(first.split("\n", 1)[1], self.review(*args))
        self.note.write_text(self.note.read_text().replace("One", "Two"))
        self.review("--repeat", first.split()[1], *args, error=True)

    def test_a_source_snapshot_still_allows_a_different_lookup(self):
        path = "docs/source.md"
        first = self.review("--find", "Wave", path)
        other = self.review("--expect", first.split()[1], "--anchor", "mainland", path)
        self.assertEqual(first.split()[1], other.split()[1])
        self.assertIn("read 1:7-8", other)

    def test_repeat_request_keeps_warnings_and_omissions_in_view(self):
        self.note.write_text("# Notice\n[Hold](#missing)\n" + "## Entry\n" * 7)
        for query, warning in (
            (("--related", "notice"), "unresolved 1:2"),
            (("--find", "Entry"), "7 matches (3 omitted)"),
            (("--anchor", "absent"), "0 matches"),
        ):
            with self.subTest(query=query):
                args = (*query, "docs/source.md")
                first = self.review("--repeat", "start", *args)
                result = self.review("--repeat", first.split()[1], *args)
                self.assertIn(warning, result)
                self.assertNotIn("same lookup", result)

    def test_repeat_request_rejects_an_overridden_receipt(self):
        args = ("--find", "Wave", "docs/source.md")
        first = self.review("--repeat", "start", *args)
        self.note.write_text("# Wave\nReplaced.\n")
        error = self.review(
            "--repeat", first.split()[1], "--repeat", "start", *args, error=True
        )
        self.assertIn("only once", error)

    def test_repeat_request_rejects_overridden_single_values(self):
        path = "docs/source.md"
        self.note.write_text("# Plans\nRecheck: 2026-03-01\n## Wave\nYes.\n")
        for flag, old, override in (
            ("--as-of", "2026-02-28", "2026-03-01"),
            ("--anchor", "wave", "plans"),
            ("--related", "wave", "plans"),
        ):
            with self.subTest(flag=flag):
                first = self.review("--repeat", "start", flag, old, path)
                repeat = ("--repeat", first.split()[1])
                for extra in (
                    (flag, override),
                    ("--expect", "wrong", "--expect", first.split()[3]),
                ):
                    error = self.review(*repeat, *extra, flag, old, path, error=True)
                    self.assertIn("only once", error)

    def test_siblings_refuses_a_new_unlinked_correction(self):
        args = ("--related", "wave", "docs/source.md")
        token = self.review("--siblings", "--repeat", "start", *args).split()[1]
        repeat = ("--siblings", "--repeat", token, *args)
        self.assertEqual(self.review(*repeat), "same lookup\n")
        other = self.note.parent / "Private.md"
        other.write_text("# Wave\nWithdraw the rule.\n")
        self.assertIn("selection", self.review(*repeat, error=True))
        self.assertIn("selection", self.review("--siblings", *args, error=True))
        result = self.review("--siblings", *args, "docs/Private.md")
        self.assertIn("read 2:1-2", result)
        self.review(*repeat, "docs/Private.md", error=True)
        other.unlink()
        self.assertEqual(self.review(*repeat), "same lookup\n")

    def test_siblings_cannot_be_dropped_or_added_on_reuse(self):
        args = ("--as-of", "2026-12-13", "docs/source.md")
        plain = self.review("--repeat", "start", *args)
        guarded = self.review("--repeat", "start", "--siblings", *args)
        self.assertEqual(plain.splitlines()[2:], guarded.splitlines()[2:])
        for output, flags in ((plain, ("--siblings",)), (guarded, ())):
            with self.subTest(flags=flags):
                self.review("--repeat", output.split()[1], *flags, *args, error=True)
                self.review("--expect", output.split()[3], *flags, *args, error=True)
        self.assertIn("only once", self.review("--siblings", "--siblings", *args, error=True))

    def test_siblings_checks_each_selected_folder_without_reading_other_files(self):
        import os

        nested = self.note.parent / "notes"
        nested.mkdir()
        (nested / "rules.md").write_text("# Wave\nKeep this.\n")
        args = ("--siblings", "--find", "Wave", "docs/notes/rules.md", "docs/source.md")
        (self.note.parent / "Private.txt").write_bytes(b"\xff")
        sub = nested / "other"
        sub.mkdir()
        (sub / "Private.md").write_bytes(b"\x00")
        self.assertIn("2 matches", self.review(*args))
        for directory in (nested, self.note.parent):
            for name in ("Private.md", ".Private.md", "Private.MD"):
                with self.subTest(directory=directory.name, name=name):
                    extra = directory / name
                    os.mkfifo(extra)
                    self.assertIn("selection", self.review(*args, error=True))
                    extra.unlink()
        (self.note.parent / "alias").symlink_to(nested)
        self.review("--siblings", "--anchor", "wave", "docs/alias/rules.md", error=True)

    def test_siblings_rejects_names_that_differ_only_in_case(self):
        # A case-insensitive system may store both spellings as one file.
        upper = self.note.parent / "Source.md"
        if not upper.exists():
            upper.write_text("# Wave\nCorrection.\n")
        args = ("--siblings", "--anchor", "wave", "docs/source.md", "docs/Source.md")
        self.assertIn("ambiguous", self.review(*args, error=True))

    def test_siblings_checks_the_list_before_opening_a_document(self):
        self.note.write_bytes(b"\0")
        (self.note.parent / "Private.md").write_text("Private note")
        error = self.review("--siblings", "--anchor", "wave", "docs/source.md", error=True)
        self.assertIn("incomplete selection", error)

    def test_siblings_checks_for_new_files_after_the_last_read(self):
        trigger = """
count = 0
def create(event, args):
    global count
    if event == 'open' and args[0] == 'source.md':
        count += 1
        if count == 2:
            with open('docs/Private.md', 'x') as out:
                out.write('Private correction')
    if event == 'open' and args[0] == 'Private.md':
        raise AssertionError('unexpected read')
sys.addaudithook(create)
"""
        result = self.run_with_hook(
            trigger, "--siblings", "--anchor", "wave", "docs/source.md"
        )
        self.assertTrue((self.note.parent / "Private.md").is_file())
        self.assertEqual(result.returncode, 2, result)
        self.assertEqual(result.stdout, "")
        self.assertNotIn("Private", result.stderr)
        self.assertIn("selection", result.stderr)

    def test_watch_detects_a_nested_change_without_opening_the_document(self):
        nested = self.note.parent / "team"
        nested.mkdir()
        correction = nested / "Private.md"
        correction.write_bytes(b"\x00")
        args = ("--watch", "docs/team", "--anchor", "wave", "docs/source.md")
        first = self.review("--repeat", "start", *args)
        self.assertIn("read 1:5-6", first)
        token, digest = first.split()[1], first.split()[3]
        repeat = ("--repeat", token, *args)
        self.assertIn("same lookup", self.review(*repeat))
        correction.write_text("A new rule.")
        self.assertIn("changed", self.review(*repeat, error=True))
        self.review("--expect", digest, *args, error=True)

    def test_watch_requires_each_subfolder_before_reading_any_document(self):
        nested = self.note.parent / "team"
        nested.mkdir()
        args = ("--watch", "docs", "--anchor", "wave", "docs/source.md")
        first = self.review("--repeat", "start", "--watch", "docs/team", *args)
        token = first.split()[1]
        repeat = ("--repeat", token, *args)
        self.review(*repeat, error=True)
        self.review("--repeat", token, *args[2:], error=True)
        self.review("--expect", first.split()[3], *args[2:], error=True)
        self.assertIn("subfolder", self.review(*args, error=True))
        (nested / "Private").mkdir()
        self.note.write_bytes(b"\x00")
        self.assertIn("subfolder", self.review("--watch", "docs/team", *args, error=True))

    def test_watch_rejects_an_ambiguous_folder(self):
        import os

        folder = self.note.parent / "team"
        folder.mkdir()
        args = ("--anchor", "wave", "docs/source.md", "--watch", "docs/team")
        for extra in ("../docs", "docs//team", "docs/team/..", "docs/team"):
            with self.subTest(extra=extra):
                self.review(*args, "--watch", extra, error=True)
        for name in (".Private.md", "Private.MD", "Private.md", "Private.txt"):
            with self.subTest(name=name):
                other = folder / name
                if name.endswith(".txt"):
                    other.symlink_to(self.note.parent)
                elif name == "Private.md":
                    os.mkfifo(other)
                else:
                    other.write_text("Private note")
                try:
                    self.review(*args, error=True)
                finally:
                    other.unlink()
        (folder / "ab.md").touch()
        other = folder / "AB.md"
        if not other.exists():
            other.touch()
            self.review(*args, error=True)

    def test_watch_checks_large_folders_during_the_read(self):
        for i in range(128):
            (self.note.parent / f"Private{i}.md").write_bytes(b"\0")
        args = ("--watch", "docs", "--anchor", "wave", "docs/source.md")
        first = self.review("--repeat", "start", *args)
        (self.note.parent / "index.txt").touch()
        result = self.review("--repeat", first.split()[1], *args)
        self.assertIn("metadata only", result)
        trigger = """
count = 0
def check(event, args):
    global count
    if event != 'open':
        return
    if str(args[0]).startswith('Private'):
        raise AssertionError('unexpected read')
    if args[0] == 'source.md':
        count += 1
        if count == 2:
            os.unlink('docs/Private3.md')
sys.addaudithook(check)
"""
        result = self.run_with_hook(trigger, *args)
        self.assertFalse((self.note.parent / "Private3.md").exists())
        self.assertEqual(result.returncode, 2, result)
        self.assertEqual(result.stdout, "")
        self.assertIn("watched files changed", result.stderr)
        self.assertNotIn("Private", result.stderr)

    def test_watch_checks_folder_identity_and_timestamps(self):
        from os import utime

        nested = self.note.parent / "team"
        nested.mkdir()
        args = ("--watch", "docs/team", "--anchor", "wave", "docs/source.md")
        token = self.review("--repeat", "start", *args).split()[1]
        nested.rename(self.root / "old")
        nested.mkdir()
        self.review("--repeat", token, *args, error=True)
        other = nested / "Private.md"
        other.write_text("First")
        token = self.review("--repeat", "start", *args).split()[1]
        utime(other, (1000000000, 1000000000))
        self.review("--repeat", token, *args, error=True)
        current = self.review("--repeat", "start", *args).split()[1]
        other.rename(nested / "different.md")
        self.review("--repeat", current, *args, error=True)

    def test_watch_detects_a_name_change_even_if_the_file_version_matches(self):
        import os

        # Model a rename on a coarse clock. Expose one hard link at a time.
        nested = self.note.parent / "team"
        nested.mkdir()
        (nested / "first.md").touch()
        os.link(nested / "first.md", nested / "second.md")
        trigger = """
from contextlib import contextmanager
listing = os.scandir
@contextmanager
def view(folder):
    with listing(folder) as entries:
        yield (entry for entry in entries if entry.name != hidden)
os.scandir = view
os.supports_fd = os.supports_fd | {view}
"""
        args = ("--watch", "docs/team", "--anchor", "wave", "docs/source.md")
        first = self.run_with_hook(
            trigger + "hidden = 'second.md'", "--repeat", "start", *args
        )
        self.assertEqual(first.returncode, 0, first)
        token = first.stdout.split()[1]
        second = self.run_with_hook(
            trigger + "hidden = 'first.md'", "--repeat", token, *args
        )
        self.assertEqual(second.returncode, 2, second)
        self.assertEqual(second.stdout, "")
        self.assertIn("changed", second.stderr)

    def test_watch_errors_hide_names_and_full_reports_explain_coverage(self):
        args = ("--anchor", "wave", "docs/source.md", "--watch", "docs")
        self.review(*args, "docs/Private.md", error=True)
        for extra in ((), ("--repeat", "start")):
            with self.subTest(extra=extra):
                self.assertIn("metadata only", self.review(*extra, *args))

    def test_watch_stops_on_a_file_that_becomes_a_directory(self):
        # Replace an entry between listing its parent and opening the child.
        trigger = """
def change(event, args):
    if event == 'open' and args[0] == 'team.md':
        os.unlink('docs/team.md')
        os.mkdir('docs/team.md')
sys.addaudithook(change)
"""
        (self.note.parent / "team.md").touch()
        result = self.run_with_hook(
            trigger, "--watch", "docs", "--watch", "docs/team.md",
            "--anchor", "wave", "docs/source.md"
        )
        self.assertEqual(result.returncode, 2, result)
        self.assertEqual(result.stdout, "")
        self.assertIn("help:", result.stderr)
        self.assertNotIn("Traceback", result.stderr)

    def test_watch_rejects_directory_and_document_name_conflicts(self):
        folder = self.note.parent / "Team.md"
        folder.mkdir()
        # Two case variants can coexist on Linux. A .md folder alone is ambiguous too.
        other = self.note.parent / "team.md"
        if not other.exists():
            other.touch()
        self.review("--watch", "docs", "--watch", "docs/Team.md",
                    "--anchor", "wave", "docs/source.md", error=True)

    def test_watch_bounds_work_across_folders_including_ignored_names(self):
        for i in range(17):
            (self.note.parent / f"notes{i}").mkdir()
        args = ("--anchor", "wave", "docs/source.md")
        paths = [arg for i in range(17) for arg in ("--watch", f"docs/notes{i}")]
        self.assertIn("watch limit", self.review(*paths, *args, error=True))
        trigger = """
from contextlib import contextmanager
listing = os.scandir
@contextmanager
def view(folder):
    with listing(folder) as entries:
        item = next(entries)
        yield (item for i in range(count))
os.scandir = view
os.supports_fd = os.supports_fd | {view}
"""
        for size, count in ((5, 4097), (150, 3600)):
            with self.subTest(size=size):
                files = [self.note.parent / f"notes{i}" / ("x" * size) for i in range(2)]
                for file in files:
                    file.touch()
                result = self.run_with_hook(
                    trigger + f"count = {count}", *paths[:4], *args
                )
                for file in files:
                    file.unlink()
                self.assertEqual(result.returncode, 2, result)
                self.assertEqual(result.stdout, "")
                self.assertIn("watch limit", result.stderr)

    def test_watch_detects_mode_changes_when_timestamps_match(self):
        # Expose two permission modes for the same stable directory entry.
        trigger = """
from contextlib import contextmanager
from types import SimpleNamespace
listing = os.scandir
def item(entry):
    info = entry.stat(follow_symlinks=False)
    def version(*, follow_symlinks):
        assert not follow_symlinks
        return SimpleNamespace(
            st_mode=mode, st_dev=info.st_dev, st_ino=info.st_ino, st_size=info.st_size,
            st_mtime_ns=info.st_mtime_ns, st_ctime_ns=info.st_ctime_ns,
        )
    return SimpleNamespace(name=entry.name, stat=version)
@contextmanager
def view(folder):
    with listing(folder) as entries:
        yield (item(entry) for entry in entries)
os.scandir = view
os.supports_fd = os.supports_fd | {view}
"""
        args = ("--watch", "docs", "--anchor", "wave", "docs/source.md")
        first = self.run_with_hook(trigger + "mode = 0o100644", "--repeat", "start", *args)
        self.assertEqual(first.returncode, 0, first)
        token = first.stdout.split()[1]
        second = self.run_with_hook(trigger + "mode = 0o100600", "--repeat", token, *args)
        self.assertEqual(second.returncode, 2, second)
        self.assertIn("changed", second.stderr)
        self.assertEqual(second.stdout, "")

    def test_repeat_receipt_depends_on_counts_and_rows(self):
        import hashlib

        args = ("--anchor", "wave", "docs/source.md")
        first = self.review("--repeat", "start", *args)
        # Reconstruct the v1 envelope independently. Vary only the report.
        snapshot = first.split()[3]
        for count, last in ((1, 6), (2, 6), (1, 7)):
            case = (
                f'["dream-v1","{snapshot}",[null,"wave",null,null],'
                f'[["matches",{count},["read 1:5-{last} scope 1-2,3-4"]]]]'
            )
            token = hashlib.sha256(case.encode("ascii")).hexdigest()
            if (count, last) == (1, 6):
                self.assertEqual(first.split()[1], token)
            else:
                self.review("--repeat", token, *args, error=True)
