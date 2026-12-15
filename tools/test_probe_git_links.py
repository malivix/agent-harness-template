"""Plant private link faults in real local repositories. Never contact the forge."""

import hashlib
import os
import subprocess
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

from tools.probe_git_links import Source

PROBE = Path(__file__).with_name("probe_git_links.py").resolve()


class GitLinks(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory(prefix="git links ")
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.dump = self.root / "private.txt"
        self.git("init", "--quiet", "--template=", "-b", "main")
        self.git("config", "user.name", "Trial")
        self.git("config", "user.email", "test@example.invalid")
        self.doc = self.root / "docs" / "private.md"
        self.doc.parent.mkdir()
        self.doc.write_text("# Start here\n\n~~~\n## In code\n~~~\nlast")
        self.commit = self.save()
        self.base = "https://github.com/team/sample/"
        self.file = f"{self.base}blob/{self.commit}/docs/private.md"

    def git(self, *args):
        return subprocess.check_output(
            ["git", *args],
            cwd=self.root,
            text=True,
            timeout=5,
            env={k: v for k, v in os.environ.items() if not k.startswith("GIT_")},
        ).strip()

    def save(self):
        self.git("add", "docs")
        self.git("commit", "-qm", "test: add fixture")
        return self.git("rev-parse", "HEAD")

    def probe(self, rows, code, *extra):
        self.dump.write_text("\n".join(rows) + "\n")
        result = subprocess.run(
            [sys.executable, "-B", PROBE, "team/sample", self.root, self.dump, *extra],
            check=False,
            env=dict(os.environ, GIT_DIR=str(self.root / "absent")),
            capture_output=True,
            text=True,
            timeout=10,
        )
        self.assertEqual(result.returncode, code, result)
        self.assertNotIn("private", result.stdout + result.stderr)
        return result.stdout

    def test_pinned_lines_ignore_checkout_and_replacements(self):
        self.doc.write_text("changed")
        self.git("replace", self.commit, self.save())
        links = [self.file, self.file + "#L1-L6", self.file + "#L6"] * 100
        links += [
            f"{self.base}tree/{self.commit}",
            f"{self.base}tree/{self.commit}/docs",
        ]
        report = self.probe(links, 0)
        self.assertIn("found=302", report)
        self.assertIn("blobs=1", report)

    def replay(self, saved, *options, repo="team/sample"):
        report = self.root / "prior.txt"
        report.write_bytes(saved)
        return subprocess.run(
            [
                sys.executable,
                "-B",
                PROBE,
                repo,
                self.root,
                self.dump,
                "--check-report",
                report,
                *options,
            ],
            check=False,
            capture_output=True,
            timeout=10,
        )

    def assert_rejected(self, result):
        self.assertEqual(result.returncode, 2, result)
        self.assertEqual(result.stdout, b"")
        self.assertIn(b"report mismatch", result.stderr)
        self.assertNotIn(b"private", result.stderr)

    def test_replay_preserves_all_verdicts_and_binds_raw_bytes(self):
        for suffix, code in [("", 0), ("#L7", 1), ("#start-here", 2)]:
            report = self.probe([self.file + suffix], code)
            digest = hashlib.sha256(self.dump.read_bytes()).hexdigest()
            self.assertIn(f"dump-sha256={digest}", report)
            result = self.replay(report.encode())
            self.assertEqual(
                (result.returncode, result.stdout), (code, report.encode())
            )
            self.dump.write_bytes(self.dump.read_bytes().replace(b"\n", b"\r\n"))
            self.assert_rejected(self.replay(report.encode()))

    def test_reordering_same_verdict_rows_invalidates_report(self):
        rows = [self.file + "#L7", self.file + "#L8"]
        report = self.probe(rows, 1)
        self.assertNotEqual(report, self.probe(rows[::-1], 1))
        self.assert_rejected(self.replay(report.encode()))

    def test_replay_rejects_different_selection_with_identical_totals(self):
        branch = self.file.replace(self.commit, "main")
        rows = [branch, branch.replace("team/sample", "team/other")]
        pin = ("--pin", f"main={self.commit}")
        report = self.probe(rows, 0, *pin).encode()
        self.assert_rejected(self.replay(report, *pin, repo="team/other"))
        self.doc.write_text("changed")
        second = self.save()
        self.assert_rejected(self.replay(report, "--pin", f"main={second}"))

    def test_matching_hashes_do_not_excuse_changed_or_missing_findings(self):
        report = self.probe([self.file + "#L7"], 1).encode()
        for changed in [
            report.splitlines(keepends=True)[0],
            report + b"private\n",
            report.replace(b"1 invalid-line", b"2 invalid-line"),
            report.replace(b"broken=1", b"broken=0"),
            b"x" * (2**21 + 1),
        ]:
            self.assert_rejected(self.replay(changed))

    def test_reports_absent_paths_and_invalid_lines_by_row(self):
        report = self.probe(
            [
                self.file,
                self.file + ".gone",
                self.file + "#L7",
                self.file + "#L4-L1",
                self.file + "#L0",
            ],
            1,
        )
        self.assertIn("broken=4", report)
        self.assertIn("2 missing-path", report)
        self.assertIn("3 invalid-line", report)

    def test_unknown_revision_and_unpinned_branch_are_not_missing_paths(self):
        branch = self.file.replace(self.commit, "main")
        unknown = self.file.replace(self.commit, "a" * 40)
        report = self.probe([branch, unknown, self.file, self.file + ".gone"], 2)
        self.assertIn("found=1 broken=1 unknown=2", report)
        self.assertIn(
            "found=1", self.probe([branch], 0, "--pin", f"main={self.commit}")
        )

    def test_heading_evidence_is_separate_from_rendered_anchor_proof(self):
        report = self.probe(
            [self.file + "#start-here", self.file + "#in-code", self.file + "#absent"],
            2,
        )
        self.assertIn("1 heading-candidate", report)
        self.assertIn("2 unconfirmed-anchor", report)
        self.assertIn("3 unconfirmed-anchor", report)
        self.assertIn("unknown=3", report)

    def test_non_targets_cannot_produce_a_clean_verdict(self):
        report = self.probe(
            [
                self.file.replace("sample/", "sample-other/"),
                self.base + "actions/runs/12",
                "file:///private",
            ],
            2,
        )
        self.assertIn("other=3", report)
        self.assertIn("found=0", report)

    def test_ambiguous_urls_and_links_are_not_regular_blobs(self):
        (self.doc.parent / "alias").symlink_to("private.md")
        rev = self.save()
        prefix = f"{self.base}blob/{rev}/docs/"
        urls = ["alias", "../private.md", "a%2fb", "a?private", "private.md#L1-Lx"]
        self.assertIn("unknown=5", self.probe([prefix + name for name in urls], 2))

    def test_incomplete_input_and_non_root_source_are_unknown(self):
        for data, root in [
            (b"\xff", self.root),
            (b"x" * (4 * 1024 * 1024 + 1), self.root),
            (self.file.encode(), self.root),
            (self.file.encode() + b"\n", self.doc.parent),
        ]:
            self.dump.write_bytes(data)
            result = subprocess.run(
                [sys.executable, "-B", PROBE, "team/sample", root, self.dump],
                check=False,
                capture_output=True,
                text=True,
                timeout=5,
            )
            self.assertEqual(result.returncode, 2, result)
            self.assertIn("UNKNOWN", result.stderr)
            self.assertNotIn("private", result.stderr)
            self.assertEqual(result.stdout, "")

    def test_empty_markdown_heading_does_not_create_evidence(self):
        self.doc.write_text("#     \n## Visible\n")
        target = self.file.replace(self.commit, self.save())
        self.assertIn("1 heading-candidate", self.probe([target + "#visible"], 2))

    def test_missing_blob_is_unknown(self):
        oid = self.git("rev-parse", "HEAD:docs/private.md")
        (self.root / ".git" / "objects" / oid[:2] / oid[2:]).unlink()
        self.assertIn("1 unavailable-blob", self.probe([self.file], 2))

    def test_require_text_for_both_file_and_line_evidence(self):
        for data in (b"P6\n1 1\n255\n\xff\xfe\xfd", b"\x08\x01", b"\0", b"\xc2\x85"):
            self.doc.write_bytes(data)
            url = self.file.replace(self.commit, self.save())
            self.assertIn("unknown=2", self.probe([url, url + "#L1"], 2))
        self.doc.write_bytes("café\t你好\r\n".encode())
        url = self.file.replace(self.commit, self.save())
        self.assertIn("found=2", self.probe([url, url + "#L1"], 0))

    def test_bad_batch_never_returns_a_clean_result(self):
        source = Source(self.root)
        oid = self.git("rev-parse", "HEAD:docs/private.md")
        for data in [b"bad", b"bad\n", b"bad\nextra", b""]:
            reply = oid.encode() + b" blob 3\n" + data
            with (
                self.subTest(data=data),
                patch.object(source, "git", return_value=reply),
                self.assertRaises(ValueError),
            ):
                list(source.blobs([oid]))

    def test_control_separator_does_not_inject_another_record(self):
        disguised = self.file + "\x0b" + self.file
        self.assertIn("found=0", self.probe([disguised], 2))

    def test_sha256_source_uses_full_ids(self):
        repo = self.root / "other"
        self.git("init", "--quiet", "--template=", "--object-format=sha256", str(repo))
        self.root = repo
        self.git("config", "user.name", "Trial")
        self.git("config", "user.email", "test@example.invalid")
        (repo / "docs").mkdir()
        (repo / "docs" / "private.md").write_text("first\n")
        rev = self.save()
        self.assertEqual(len(rev), 64)
        self.assertIn("found=1", self.probe([self.file.replace(self.commit, rev)], 0))
        self.assertIn(
            "unknown=1", self.probe([self.file.replace(self.commit, rev[:40])], 2)
        )
