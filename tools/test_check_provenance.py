"""Run the optional inventory check against disposable Git commits."""

import os
import subprocess
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

PROCESS_SECONDS = 10
CHECK = Path(__file__).with_name("check_provenance.py").resolve()


class ReferenceInventory(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory(prefix="reference check ")
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.git("init", "--quiet", "--template=")
        self.git("config", "user.name", "Trial")
        self.git("config", "user.email", "trial@example.invalid")
        for name, content in {
            ".agents/agents/reviewer.md": "",
            ".agents/skills/ship-a-change/SKILL.md": "",
            "docs/standards/quality-measures.md": "## STD-01 A rule\nQM-01\n",
            "harness/gates.toml": '[[fast]]\nid = "links"\n[[full]]\nid = "test"\n',
            "xtask/src/commands.rs": 'if name == "tools" { }',
            "xtask/src/main.rs": 'if name == "verify" { }',
            "xtask/src/hook.rs": '    "doctor" => (),',
        }.items():
            self.write(name, content)
        self.original = self.commit()
        self.candidate = self.root / "trial.toml"

    def git(self, *arguments):
        return subprocess.check_output(
            ["git", *arguments],
            cwd=self.root,
            text=True,
            timeout=PROCESS_SECONDS,
            env={
                key: value
                for key, value in os.environ.items()
                if not key.startswith("GIT_") or key == "GIT_DEFAULT_HASH"
            },
        ).strip()

    def write(self, name, content):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content, encoding="utf-8")

    def commit(self):
        self.git("add", ".")
        self.git(
            "-c", "commit.gpgSign=false", "commit", "-qm", "test: add reference inputs"
        )
        return self.git("rev-parse", "HEAD")

    def check(self, revision, expected, *options, **environment):
        result = subprocess.run(
            [sys.executable, "-B", CHECK, self.root, revision, *options],
            cwd=self.root,
            env={**os.environ, **environment},
            text=True,
            capture_output=True,
            timeout=PROCESS_SECONDS,
            check=False,
        )
        self.assertEqual(result.returncode, expected, result.stdout + result.stderr)
        return result.stdout.splitlines(), result.stderr

    def test_compare_every_category_after_a_missing_file(self):
        self.write("new file", "")
        self.write(
            "docs/standards/quality-measures.md", "### SAMPLE-75b New\nQM-999.extra\n"
        )
        self.write("harness/gates.toml", '[[scheduled]]\nid = "later"\n')
        self.write(".agents/skills/trial/SKILL.md", "")
        self.write(".agents/agents/trial.md", "")
        self.write("xtask/src/main.rs", 'if name == "trial" { }')
        self.write("xtask/src/hook.rs", '    "trial" => (),')
        revision = self.commit()
        lines, _ = self.check(revision, 1)
        self.assertIn(f"Source {revision}", lines)
        self.assertIn("file 10 observed, 3 missing", lines)
        for kind in ("rule", "measure", "step", "hook"):
            self.assertIn(f"{kind} 1 observed, 1 missing", lines)
        for kind in ("command", "skill", "agent"):
            self.assertIn(f"{kind} 2 observed, 1 missing", lines)
        self.assertNotIn("new file", "\n".join(lines))

    def test_require_the_exact_commit_even_with_replacements_and_local_edits(self):
        self.write("extra", "")
        later = self.commit()
        self.git("replace", self.original, later)
        self.write("harness/gates.toml", "invalid")
        lines, _ = self.check(self.original, 0)
        self.assertIn("file 7 observed, 0 missing", lines)
        self.assertIn("step 2 observed, 0 missing", lines)
        self.assertIn("command 2 observed, 0 missing", lines)
        self.assertIn("hook 1 observed, 0 missing", lines)
        self.assertRegex(lines[1], r"^Inventory SHA-256 [a-f0-9]{64}$")
        for value in (
            "HEAD",
            self.original[:10],
            self.git("rev-parse", "HEAD^{tree}"),
            "0" * 40,
        ):
            with self.subTest(value=value):
                output, error = self.check(value, 2)
                self.assertEqual(output, [])
                self.assertIn("commit", error)

    def test_reject_incomplete_or_unreadable_inputs_before_any_report(self):
        for name, text in (
            ("harness/gates.toml", "[[fast]]\nid=42"),
            ("harness/gates.toml", "invalid"),
            ("xtask/src/hook.rs", ""),
            ("docs/standards/quality-measures.md", None),
        ):
            with self.subTest(name=name, text=text):
                self.git("restore", "--source", self.original, "--", ".")
                if text is None:
                    (self.root / name).unlink()
                else:
                    self.write(name, text)
                output, error = self.check(self.commit(), 2)
                self.assertEqual(output, [])
                self.assertNotIn("Traceback", error)
                self.assertIn(")\nhelp: check", error)

    def test_list_exact_missing_names_only_on_request(self):
        self.write("odd\nfile", "")
        self.write("xtask/src/main.rs", 'if name == "other" { }')
        revision = self.commit()
        output, _ = self.check(
            revision, 1, "--names", GIT_DIR=str(self.root / "absent")
        )
        self.assertIn('  file "odd\\nfile"', output)
        self.assertIn('  command "other"', output)
        self.assertNotIn('  command "tools"', output)

    def test_report_the_missing_category_for_an_independent_edit(self):
        self.write(
            "docs/standards/quality-measures.md", "## STD-01 Old\nQM-01 QM-999.extra\n"
        )
        lines, _ = self.check(self.commit(), 1, "--names")
        self.assertIn("file 7 observed, 0 missing", lines)
        self.assertIn("measure 2 observed, 1 missing", lines)
        self.assertIn('  measure "QM-999.extra"', lines)

    def test_compare_a_private_copy_without_changing_the_default(self):
        self.write("extra", "")
        revision = self.commit()
        table = (CHECK.parents[1] / "docs/provenance.toml").read_bytes()
        self.candidate.write_bytes(
            table + b'\n[[file]]\npath = "extra"\naction = "proposed"\n'
        )
        original, _ = self.check(revision, 1)
        lines, _ = self.check(revision, 0, "--inventory", self.candidate)
        self.assertIn("file 8 observed, 0 missing", lines)
        self.assertNotEqual(lines[1], original[1])
        repeated, _ = self.check(revision, 1)
        self.assertEqual(original, repeated)
        for action in ("review", "unknown"):
            with self.subTest(action=action):
                self.candidate.write_bytes(
                    table
                    + f'\n[[file]]\npath = "extra"\naction = "{action}"\n'.encode()
                )
                output, error = self.check(revision, 2, "--inventory", self.candidate)
                self.assertEqual(output, [])
                self.assertIn("action", error)

    def test_refuse_a_symlink_in_place_of_a_standard(self):
        path = self.root / "docs/standards/quality-measures.md"
        path.rename(self.root / "outside")
        path.symlink_to("../../outside")
        lines, error = self.check(self.commit(), 2)
        self.assertEqual(lines, [])
        self.assertIn("regular file", error)

    def test_reject_ambiguous_or_malformed_inventory_rows(self):
        table = (CHECK.parents[1] / "docs/provenance.toml").read_text(encoding="utf-8")
        for extra in (
            '[[file]]\npath = "harness/gates.toml"\naction = "drop"',
            '[[item]]\nkind = 7\nid = "item"\naction = "drop"',
            '[[file]]\npath = "bad"',
        ):
            with self.subTest(extra=extra):
                self.candidate.write_text(table + "\n" + extra, encoding="utf-8")
                lines, error = self.check(
                    self.original, 2, "--inventory", self.candidate
                )
                self.assertEqual(lines, [])
                self.assertIn(")\nhelp: check", error)

    def test_refuse_partial_results_on_oversize_inputs(self):
        table = (CHECK.parents[1] / "docs/provenance.toml").read_bytes()
        self.candidate.write_bytes(table + b" " * (4 * 1024 * 1024))
        lines, error = self.check(self.original, 2, "--inventory", self.candidate)
        self.assertEqual(lines, [])
        self.assertIn("inventory exceeds", error)
        self.candidate.unlink()
        for name in ("first", "second"):
            self.write(f"docs/standards/{name}.md", " " * (5 * 1024 * 1024))
        lines, error = self.check(self.commit(), 2)
        self.assertEqual(lines, [])
        self.assertIn("Git output exceeds", error)

    def test_deeply_nested_toml_is_incomplete_in_both_inputs(self):
        nested = "value = " + "[" * 2000 + "1" + "]" * 2000
        self.write("harness/gates.toml", nested)
        revision = self.commit()
        self.candidate.write_text(nested, encoding="utf-8")
        for commit, options in (
            (revision, ()),
            (self.original, ("--inventory", self.candidate)),
        ):
            with self.subTest(commit=commit):
                lines, error = self.check(commit, 2, *options)
                self.assertEqual(lines, [])
                self.assertNotIn("Traceback", error)
                self.assertIn(")\nhelp: check", error)

    def test_explain_an_invalid_commit_without_repeating_the_input(self):
        lines, error = self.check("private-branch", 2)
        self.assertEqual(lines, [])
        self.assertIn("(inventory-commit)\nhelp: ", error)
        self.assertNotIn("private-branch", error)

    def test_match_hooks_after_a_long_blank_section(self):
        self.write(
            "xtask/src/hook.rs", "\n" * 140000 + '// other code\n   "doctor" => (),'
        )
        lines, _ = self.check(self.commit(), 0)
        self.assertIn("hook 1 observed, 0 missing", lines)

    def test_digest_identifies_exact_inventory_bytes(self):
        self.candidate.write_bytes(b"file=[]\nrule=[]\nmeasure=[]\nitem=[]\n")
        lines, _ = self.check(self.original, 1, "--inventory", self.candidate)
        self.assertIn(
            "Inventory SHA-256 b7aa0c47962fc16c2938ba94e181a031638532e5afde8c5047805ac761a3ecb0",
            lines,
        )

    def test_require_arrays_of_tables_even_when_another_group_has_names(self):
        for value in ('""', "{}", '["step"]', "false"):
            with self.subTest(value=value):
                self.candidate.write_text(
                    f"file={value}\nrule=[]\nmeasure=[]\nitem=[]\n", encoding="utf-8"
                )
                lines, error = self.check(
                    self.original, 2, "--inventory", self.candidate
                )
                self.assertEqual(lines, [])
                self.assertIn("(inventory-rows)", error)
                self.candidate.unlink()
                self.write(
                    "harness/gates.toml", f'fast={value}\n[[full]]\nid="links"\n'
                )
                lines, error = self.check(self.commit(), 2)
                self.assertEqual(lines, [])
                self.assertIn("(inventory-rows)", error)
