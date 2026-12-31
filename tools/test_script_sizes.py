"""An entry is the sum of initial network transfers, one per output."""

import gzip
import json
import tempfile
import unittest
from pathlib import Path

if __package__:
    from . import script_sizes as report
else:
    import script_sizes as report


class Pages(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.outputs = {}
        self.emit("shared.js", b"shared script")
        self.emit("left.js", b"left", ["shared.js"])
        self.emit("right.js", b"right", ["shared.js"])
        self.emit("start-abc.js", b"entry", ["left.js", "right.js"], "src/index.ts")
        self.emit("help.js", b"help", ["shared.js"], "src/help.ts")

    def emit(self, name, raw, links=(), entry=None):
        (self.root / name).write_bytes(raw)
        data = {
            "bytes": len(raw),
            "imports": [{"kind": "import-statement", "path": path} for path in links],
        }
        if entry:
            data["entryPoint"] = entry
        self.outputs[name] = data

    def pages(self, entries=("src/index.ts", "src/help.ts")):
        data = json.dumps({"outputs": self.outputs}).encode()
        files, pages = report.collect(
            self.root, data, {entry: [entry] for entry in entries}, report.Work()
        )

        def totals(ids):
            if ids is None:
                return None
            return {
                "files": [files[i]["path"] for i in ids],
                "raw": sum(files[i]["raw"] for i in ids),
                "gzip": sum(files[i]["gzip"] for i in ids),
            }

        return {p["entry"]: totals(p["files"]) for p in pages}

    def test_shared_script_counts_once_for_each_page(self):
        got = self.pages()
        for name, files in [
            ("src/index.ts", ["shared.js", "left.js", "right.js", "start-abc.js"]),
            ("src/help.ts", ["help.js", "shared.js"]),
        ]:
            parts = [(self.root / f).read_bytes() for f in files]
            result = got[name]
            self.assertEqual(result["raw"], sum(map(len, parts)))
            self.assertEqual(
                result["gzip"], sum(len(gzip.compress(p, mtime=0)) for p in parts)
            )
            self.assertEqual(result["files"], sorted(files))

    def test_hashed_name_and_a_cycle_do_not_change_the_total(self):
        original = self.pages()
        self.outputs["shared.js"]["imports"].append(
            {"kind": "import-statement", "path": "left.js"}
        )
        self.outputs["start-def.js"] = self.outputs.pop("start-abc.js")
        (self.root / "start-abc.js").rename(self.root / "start-def.js")
        result = self.pages()["src/index.ts"]
        for unit in ["raw", "gzip"]:
            self.assertEqual(result[unit], original["src/index.ts"][unit])

    def test_later_fetch_is_not_an_initial_transfer(self):
        before = self.pages()
        self.outputs["left.js"]["imports"].append(
            {"kind": "dynamic-import", "path": "later.js"}
        )
        self.assertEqual(self.pages(), before)

    def test_unavailable_script_does_not_invalidate_an_unrelated_page(self):
        for edge in [
            {"kind": "import-statement", "path": "missing.js"},
            {"kind": "import-statement", "path": "shared.js", "external": True},
            {"kind": "unknown", "path": "shared.js"},
        ]:
            self.outputs["left.js"]["imports"] = [edge]
            result = self.pages()
            self.assertIsNone(result["src/index.ts"])
            self.assertEqual(result["src/help.ts"]["raw"], 17)

    def test_a_missing_or_ambiguous_entry_is_not_zero(self):
        self.emit("other.js", b"other", entry="src/index.ts")
        pages = self.pages(("src/index.ts", "src/absent.ts"))
        self.assertEqual(pages, {"src/index.ts": None, "src/absent.ts": None})

    def test_duplicate_keys_are_not_overwritten(self):
        with self.assertRaises(ValueError):
            report.collect(
                self.root,
                b'{"outputs":{},"outputs":{}}',
                {"app.ts": ["app.ts"]},
                report.Work(),
            )

    def test_paths_stay_below_the_given_root(self):
        for name in [
            "/outside.js",
            "../outside.js",
            "dir/../shared.js",
            "dir//shared.js",
        ]:
            self.outputs[name] = self.outputs.pop("shared.js")
            self.outputs["help.js"]["imports"][0]["path"] = name
            self.assertIsNone(self.pages()["src/help.ts"])
            self.outputs["shared.js"] = self.outputs.pop(name)

    def test_link_and_changed_size_prevent_a_result(self):
        (self.root / "left.js").write_bytes(b"longer")
        self.assertIsNone(self.pages()["src/index.ts"])
        (self.root / "left.js").unlink()
        (self.root / "left.js").symlink_to(self.root / "help.js")
        self.assertIsNone(self.pages()["src/index.ts"])


class Export(unittest.TestCase):
    emit = Pages.emit

    def setUp(self):
        Pages.setUp(self)
        self.head, self.base = "a" * 40, "b" * 40
        self.out = self.root / "builds"
        self.out.mkdir()
        self.index = self.root / "index.json"
        builds = []
        for revision in [self.head, self.base]:
            store = self.root / revision
            store.mkdir()
            (store / "meta.json").write_text(json.dumps({"outputs": self.outputs}))
            for name in self.outputs:
                (store / name).write_bytes((self.root / name).read_bytes())
            builds.append(
                {
                    "revision": revision,
                    "version": "0.27.4",
                    "target": "es2020",
                    "options": ["--minify"],
                    "entries": {
                        "src/index.ts": ["src/index.ts"],
                        "src/help.ts": ["src/index.ts", "src/help.ts"],
                    },
                }
            )
        self.record = {
            "format": 1,
            "complete": True,
            "head": self.head,
            "bases": [self.base],
            "builds": builds,
        }

    def write(self):
        self.index.write_text(json.dumps(self.record))
        report.export(self.index, self.out)
        return json.loads((self.out / "scripts.json").read_bytes())

    def test_receipt_has_one_row_for_every_transfer(self):
        data = self.write()
        self.assertEqual(data["head"], self.head)
        self.assertEqual(data["bases"], [self.base])
        for build in data["builds"]:
            self.assertEqual(len(build["files"]), 5)
            self.assertEqual(
                sorted(len(page["files"]) for page in build["pages"]), [4, 5]
            )
            self.assertEqual(build["settings"]["flags"], ["-9", "-n", "-c"])
            self.assertEqual(len(build["files"][0]["sha256"]), 64)

    def test_a_partial_export_never_replaces_a_usable_report(self):
        self.write()
        old = (self.out / "scripts.json").read_bytes()
        for key, bad in [
            ("format", True),
            ("complete", False),
            ("bases", [".."]),
            ("extra", 1),
            ("entries", {"a": ["../bad"]}),
        ]:
            self.index.write_text(json.dumps(self.record | {key: bad}))
            with self.assertRaises(ValueError):
                report.export(self.index, self.out)
            self.assertEqual(old, (self.out / "scripts.json").read_bytes())
        self.record["builds"][1]["target"] = "es5"
        with self.assertRaises(ValueError):
            self.write()

    def test_root_symlink_is_rejected(self):
        store = self.root / self.head
        store.rename(self.root / "elsewhere")
        store.symlink_to(self.root / "elsewhere")
        with self.assertRaises((ValueError, OSError)):
            self.write()

    def test_missing_tool_is_an_error(self):
        from unittest.mock import patch

        with patch.object(report, "GZIP", "/missing/gzip"), self.assertRaises(OSError):
            self.write()
        self.assertFalse((self.out / "scripts.json").exists())

    def test_a_page_cannot_be_measured_using_only_another_entry(self):
        for build in self.record["builds"]:
            build["entries"] = {"src/index.ts": ["src/help.ts"]}
        with self.assertRaises(ValueError):
            self.write()

    def test_a_lazy_chunk_is_not_a_prior_page(self):
        self.record["builds"][1]["entries"] = {"src/index.ts": ["src/index.ts"]}
        data = self.write()
        self.assertEqual(len(data["builds"][1]["pages"]), 1)
        self.assertEqual(len(data["builds"][0]["pages"]), 2)

    def test_failed_or_interrupted_export_stays_marked_until_success(self):
        from unittest.mock import patch

        self.write()
        pending = self.out / "scripts.pending"
        with (
            patch.object(report, "prepare", side_effect=KeyboardInterrupt),
            self.assertRaises(KeyboardInterrupt),
        ):
            self.write()
        self.assertTrue(pending.exists())
        self.write()
        self.assertFalse(pending.exists())

    def test_limit_applies_across_the_whole_comparison(self):
        work = report.Work()
        work.spend(512 << 20, 8192, 500000)
        with self.assertRaises(OverflowError):
            work.spend(1, 0, 0)
