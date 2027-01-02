"""Measure SQL driver calls and local test-double requests independently."""
import sqlite3
import unittest

from record_calls import Entry, record


HEAD = "1" * 40
BASE = "2" * 40


class Calls(unittest.TestCase):
    def setUp(self):
        self.opened = []

    def fixture(self, db, revision, size, seed):
        self.opened.append(db)
        self.assertEqual(seed, 17)
        db.execute("CREATE TABLE orders (id INTEGER PRIMARY KEY)")
        db.executemany("INSERT INTO orders VALUES (?)", ((n,) for n in range(size)))
        db.commit()

    def run_pair(self, operation, channel="sql", **options):
        def inventory(revision):
            return {"orders": Entry("src/orders.py", 4, channel, 8, True, self.fixture, operation)}
        return record(HEAD, [BASE], inventory, sizes=options.get("sizes", (2, 6)), seed=17)

    def test_batch_and_loop_have_different_slopes_despite_constant_calls(self):
        def fetch(db, rev, size, request):
            db.execute("SELECT count(*) FROM orders").fetchone()
            rows = db.execute("SELECT id FROM orders").fetchall()
            if rev == HEAD:
                for row in rows:
                    db.execute("SELECT id FROM orders WHERE id=?", row).fetchone()
            else:
                slots = ",".join("?" * len(rows))
                db.execute(f"SELECT id FROM orders WHERE id IN ({slots})", [r[0] for r in rows]).fetchall()
            return len(rows)
        report = self.run_pair(fetch)
        calls = lambda snapshot: [r["calls"] for r in snapshot["entries"][0]["runs"]]
        self.assertEqual(calls(report["head"]), [4, 8])
        self.assertEqual(calls(report["bases"][0]), [3, 3])
        self.assertEqual(len(self.opened), 4)
        for db in self.opened:
            with self.assertRaises(sqlite3.ProgrammingError):
                db.execute("SELECT 1")

    def test_local_service_counts_exclude_sql_and_include_repeated_calls(self):
        def read(db, rev, size, request):
            rows = db.execute("SELECT id FROM orders").fetchall()
            for row in rows:
                self.assertEqual(request(lambda item: item, row), row)
                request(lambda item: item, row)
            return len(rows)
        report = self.run_pair(read, "service")
        self.assertEqual([r["calls"] for r in report["head"]["entries"][0]["runs"]], [4, 12])

    def test_driver_calls_exclude_sqlite_internal_full_text_queries(self):
        def setup(db, rev, size, seed):
            db.execute("CREATE VIRTUAL TABLE docs USING fts5(title)" if rev == HEAD
                       else "CREATE TABLE docs (title TEXT)")
            db.executemany("INSERT INTO docs VALUES (?)", [("example",)] * size)
            db.commit()

        def read(db, rev, size, request):
            where = "docs MATCH 'example'" if rev == HEAD else "title = 'example'"
            return len(db.execute("SELECT title FROM docs WHERE " + where).fetchall())

        def inventory(rev):
            return {"search": Entry("src/find.py", 2, "sql", 8, True, setup, read)}

        data = record(HEAD, [BASE], inventory, sizes=(2, 6), seed=17)
        for side in [data["head"], data["bases"][0]]:
            self.assertEqual([r["calls"] for r in side["entries"][0]["runs"]], [1, 1])

    def test_cursor_and_connection_each_count_once_even_with_leading_comments(self):
        def read(db, rev, size, request):
            cursor = db.cursor()
            cursor.execute("-- test\nSELECT 1").fetchone()
            db.execute("/* example */ SELECT 1").fetchone()
            return len(cursor.execute("SELECT id FROM orders").fetchall())
        report = self.run_pair(read)
        self.assertEqual([r["calls"] for r in report["head"]["entries"][0]["runs"]], [3, 3])

    def test_scripts_cannot_collapse_several_statements_into_one_count(self):
        def read(db, rev, size, request):
            db.executescript("SELECT 1; SELECT 2;")
            return size
        with self.assertRaises(ValueError):
            self.run_pair(read)

    def test_stopped_or_truncated_operation_never_gives_a_complete_report(self):
        def interrupted(db, rev, size, request):
            raise RuntimeError("interrupted")
        with self.assertRaises(RuntimeError):
            self.run_pair(interrupted)
        with self.assertRaises(sqlite3.ProgrammingError):
            self.opened[0].execute("SELECT 1")
        with self.assertRaises(ValueError):
            self.run_pair(lambda db, rev, size, request: size-1)
        for sizes in [(2, 2), (1, 8), (4, 3), (0, 7)]:
            with self.assertRaises(ValueError):
                self.run_pair(lambda db, rev, size, request: size, sizes=sizes)
