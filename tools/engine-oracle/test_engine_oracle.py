"""The four second readers against small sources whose answers were written by hand."""

import json
import shlex
import subprocess
import sys
import tempfile
import tomllib
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
TOOL = HERE / "engine_oracle.py"
CASES = HERE / "cases"
LANGUAGES = ("rust", "go", "python", "typescript")


def run(*args):
    return subprocess.run(
        [sys.executable, "-I", str(TOOL), *map(str, args)], capture_output=True, text=True, check=False
    )


def read(*args):
    done = run(*args)
    if done.returncode != 0:
        raise AssertionError(f"exit {done.returncode}: {done.stderr}")
    return [json.loads(line) for line in done.stdout.split("\n") if line]


def expected(path):
    """A line such as `function first=1 name=f`; a field that is not named is empty or 0."""
    rows = []
    for line in path.read_text().splitlines():
        kind, *fields = shlex.split(line)
        rows.append({"kind": kind} | dict(field.split("=", 1) for field in fields))
    return rows


def written(record):
    """The same shape as `expected`, so that a difference is easy to read."""
    texts = {"path": None, "kind": record["kind"]}
    for name, value in record.items():
        if name not in texts and value not in ("", 0, False):
            texts[name] = "true" if value is True else str(value)
    del texts["path"]
    return texts


def of(records, name, *kinds):
    return [written(r) for r in records if r["kind"] in kinds and r["path"].startswith(name)]


def in_order(rows):
    return sorted(rows, key=lambda row: sorted(row.items()))


class HandWritten(unittest.TestCase):
    maxDiff = None

    def test_functions(self):
        for language in LANGUAGES:
            with self.subTest(language=language):
                got = of(read(language, CASES / language), "shape.", "function", "gap")
                self.assertEqual(got, expected(CASES / language / "shape.functions"))

    def test_facts(self):
        for language in LANGUAGES:
            with self.subTest(language=language):
                records = read(language, CASES / language, "--facts")
                got = of(records, "facts.", "import", "call", "literal", "type", "gap")
                self.assertEqual(in_order(got), in_order(expected(CASES / language / "facts.facts")))


class Files(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)

    def test_a_refused_file_is_listed_with_its_line_and_reason(self):
        for language in LANGUAGES:
            with self.subTest(language=language):
                records = read(language, CASES / language)
                files = {r["path"]: r for r in records if r["kind"] == "file"}
                broken = [r for path, r in files.items() if path.startswith("broken")]
                self.assertEqual([r["status"] for r in broken], ["refused"])
                self.assertGreaterEqual(broken[0]["line"], 2)
                self.assertTrue(broken[0]["reason"])
                self.assertEqual(of(records, "broken", "function"), [])
                self.assertEqual(len(files), 3)
                self.assertEqual(records[-1], {"kind": "end", "files": 3})

    def test_each_file_is_read_or_named(self):
        (self.root / "b.py").write_text("def f(): pass\n")
        (self.root / "link.py").symlink_to("b.py")
        (self.root / "gone.py").symlink_to("nowhere.py")
        (self.root / "vendor").mkdir()
        (self.root / "vendor" / "a.pyi").write_text("def g(): ...\n")
        (self.root / "notes.txt").write_text("no source\n")
        files = [r for r in read("python", self.root) if r["kind"] == "file"]
        self.assertEqual(
            {r["path"]: r["status"] for r in files},
            {"b.py": "read", "vendor/a.pyi": "read", "link.py": "skipped", "gone.py": "skipped"},
        )

    def test_git_lists_the_files_but_not_those_of_an_ignored_folder(self):
        subprocess.run(["git", "init", "--quiet", self.root], check=True)
        (self.root / ".gitignore").write_text("/copy/\n")
        (self.root / "copy" / "deep").mkdir(parents=True)
        (self.root / "copy" / "deep" / "a.py").write_text("def f(): pass\n")
        (self.root / "b.py").write_text("def g(): pass\n")
        cases = (("", "git", ["b.py"]), ("copy", "walk", ["deep/a.py"]), ("copy/deep", "walk", ["a.py"]))
        for folder, by, paths in cases:
            with self.subTest(folder=folder):
                records = read("python", self.root / folder)
                self.assertEqual(records[0]["listed_by"], by)
                self.assertEqual([r["path"] for r in records if r["kind"] == "file"], paths)

    def test_a_folder_without_sources_gives_an_empty_answer_with_an_end(self):
        for language in LANGUAGES:
            with self.subTest(language=language):
                kinds = [r["kind"] for r in read(language, self.root)]
                self.assertEqual(kinds, ["reader", "end"])

    def test_bytes_that_are_not_utf8(self):
        sources = {
            "go": ("a.go", b"package a\n// \xff\n"),
            "python": ("a.py", b"# coding: latin-1\nx = '\xff'\n"),
            "rust": ("a.rs", b"// \xff\n"),
            "typescript": ("a.ts", b"// \xff\n"),
        }
        status = {"go": "refused", "python": "read", "rust": "refused", "typescript": "read"}
        for language, (name, source) in sources.items():
            with self.subTest(language=language):
                (self.root / name).write_bytes(source)
                file = next(r for r in read(language, self.root) if r["kind"] == "file")
                self.assertEqual((file["status"], file["utf8"]), (status[language], False))

    def test_only_a_line_feed_ends_a_line(self):
        sources = {
            "go": ("a.go", "package a\r\n\r\nfunc f() {\r\n}\r\n", (3, 4)),
            "python": ("a.py", "x = 1\rx = 2\r\n\r\ndef f():\r\n  pass\r\n", (3, 4)),
            "rust": ("a.rs", "\ufeff#!/bin/x\r\n\r\nfn f() {\r\n}\r\n", (3, 4)),
            "typescript": ("a.ts", "x = 1\rx = '\u2028'\r\n\r\nfunction f() {\r\n}\r\n", (3, 4)),
        }
        for language, (name, source, lines) in sources.items():
            with self.subTest(language=language):
                (self.root / name).write_bytes(source.encode())
                function = next(r for r in read(language, self.root) if r["kind"] == "function")
                self.assertEqual((function["first"], function["last"]), lines)

    def test_python_literals_keep_the_line_ends_of_the_source(self):
        (self.root / "a.py").write_bytes(b"a = '''x\ry\r\nz'''\rb = f'''{a}\rc'''\r\nd = 1\n")
        found = [r for r in read("python", self.root, "--facts") if r["kind"] == "literal"]
        self.assertEqual(
            [(r["line"], r["text"]) for r in found],
            [(1, "'''x\ry\r\nz'''"), (2, "f'''{a}\rc'''"), (3, "1")],
        )

    def test_more_than_a_pipe_holds_goes_in_and_out(self):
        sources = {"go": "package a\nfunc f() {}\n", "python": "def f(): pass\n",
                   "rust": "fn f() {}\n", "typescript": "function f() {}\n"}
        endings = {"go": ".go", "python": ".py", "rust": ".rs", "typescript": ".ts"}
        for language, source in sources.items():
            with self.subTest(language=language):
                folder = self.root / language / ("long" * 40)
                folder.mkdir(parents=True)
                for number in range(1500):
                    (folder / f"{number}{endings[language]}").write_text(source)
                (counts,) = read(language, self.root / language, "--count")
                self.assertEqual((counts["files"], counts["function"]), ({"read": 1500}, 1500))

    def test_deep_input_ends_with_an_answer(self):
        depth = 20_000
        sources = {
            "go": ("a.go", "package a\nvar x = " + "1 + " * depth + "1\n"),
            "python": ("a.py", "x = " + "1 + " * depth + "1\n"),
            "rust": ("a.rs", "const X: u32 = " + "1 + " * depth + "1;\n"),
            "typescript": ("a.ts", "x = " + "1 + " * depth + "1;\n"),
        }
        for language, (name, source) in sources.items():
            with self.subTest(language=language):
                (self.root / name).write_text(source)
                files = [r for r in read(language, self.root) if r["kind"] == "file"]
                self.assertEqual(len(files), 1)
                self.assertTrue(files[0]["status"] == "read" or files[0]["reason"])

    def test_rust_syntax_that_the_parser_keeps_raw_is_a_gap(self):
        (self.root / "a.rs").write_text("trait A {}\n\nfn f() { let x = builtin # offset_of(A, b); }\n")
        records = read("rust", self.root)
        self.assertEqual([r["line"] for r in records if r["kind"] == "gap"], [3])


class Use(unittest.TestCase):
    def test_the_rust_reader_names_the_version_that_it_is_built_with(self):
        manifest = tomllib.loads((HERE / "readers" / "rust" / "Cargo.toml").read_text())
        pinned = manifest["dependencies"]["syn"]["version"].removeprefix("=")
        (counts,) = read("rust", CASES / "rust", "--count")
        self.assertEqual(counts["parser"], f"syn {pinned}")

    def test_wrong_use_is_told_and_exits_2(self):
        for args in ([], ["cobol", CASES], ["go"], ["go", CASES / "nowhere"], ["go", ""], ["go", CASES, "--more"]):
            with self.subTest(args=args):
                done = run(*args)
                self.assertEqual((done.returncode, done.stdout), (2, ""))
                self.assertTrue(done.stderr)

    def test_count_gives_the_totals(self):
        (counts,) = read("go", CASES / "go", "--count")
        self.assertEqual(counts["files"], {"read": 2, "refused": 1})
        self.assertEqual(counts["function"], 7 + 3)
        self.assertEqual(counts["refused"][0]["path"], "broken.go")


if __name__ == "__main__":
    unittest.main()
