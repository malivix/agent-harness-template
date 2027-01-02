"""Compile trusted examples against fresh SQLite schemas."""
import json
import sqlite3
import unittest

from record_queries import Query, record

HEAD = "1" * 40
BASE = "2" * 40


class Queries(unittest.TestCase):
    def setUp(self):
        self.opened = []

    def fixture(self, db, revision):
        self.opened.append(db)
        db.execute("CREATE TABLE orders (id INTEGER, qty INT, buyer TEXT)")
        db.execute("CREATE TABLE clients (id INTEGER)")
        if revision != BASE:
            db.execute("ALTER TABLE orders DROP COLUMN qty")
            db.execute("ALTER TABLE clients ADD COLUMN buyer TEXT")
            db.execute("DROP TABLE IF EXISTS old_table")
        else:
            db.execute("CREATE TABLE old_table (id INTEGER)")
        db.execute("CREATE TEMP VIEW buyers AS SELECT buyer FROM orders")
        return {
            "quantity": Query("src/a.py", 1, "SELECT qty FROM orders"),
            "gone": Query("src/b.go", 2, "SELECT id FROM old_table"),
            "join": Query("src/c.ts", 3, "SELECT buyer FROM orders JOIN clients USING(id)"),
            "qualified": Query("src/d.rs", 4, "SELECT orders.buyer FROM orders JOIN clients USING(id)"),
            "view": Query("a.sql", 7, "SELECT buyer FROM buyers", types=("TEXT",)),
            "bound": Query("src/a.py", 8, "SELECT id FROM orders WHERE id=?", (45,)),
            "dynamic": Query("src/b.go", 9, None),
            "old": Query("src/d.rs", 10, "SELECT unknown_column FROM orders"),
        }

    def test_errors_are_separate_from_dynamic_queries_and_old_failures(self):
        report = record(HEAD, [BASE], self.fixture)
        self.assertNotIn("unknown_column", json.dumps(report))
        self.assertNotIn("45", json.dumps(report["head"]))
        status = lambda s: {q["name"]: q["result"] for q in s["queries"]}
        self.assertEqual(status(report["head"]), dict(quantity="invalid", gone="invalid",
            join="invalid", qualified="fits", view="fits", bound="fits", dynamic="unknown", old="invalid"))
        self.assertEqual(status(report["bases"][0]), dict(quantity="fits", gone="fits",
            join="fits", qualified="fits", view="fits", bound="fits", dynamic="unknown", old="invalid"))
        for db in self.opened:
            with self.assertRaises(sqlite3.ProgrammingError):
                db.execute("SELECT 1")

    def test_unsupported_results_are_not_proven_type_mismatches(self):
        def setup(db, rev):
            db.execute("CREATE TABLE sample (n INTEGER, title TEXT)")
            return {key: Query("read.sql", 1, sql, types=("TEXT",)) for key, sql in [
                ("ok", "SELECT title FROM sample"), ("wrong", "SELECT n FROM sample"),
                ("expression", "SELECT lower(title) FROM sample"),
                ("unbound", "SELECT title FROM sample WHERE n=?"),
                ("function", "SELECT project_specific(n) FROM sample"),
            ]}
        data = record(HEAD, [BASE], setup)
        self.assertEqual({q["name"]: q["result"] for q in data["head"]["queries"]}, {
            "ok":"fits","wrong":"wrong_type","expression":"unknown","unbound":"unknown","function":"unknown"})

    def test_failed_migrations_teardown_and_abort_the_report(self):
        def failed(db, rev):
            self.opened.append(db)
            db.execute("ALTER TABLE missing RENAME COLUMN a TO b")
        with self.assertRaises(sqlite3.OperationalError):
            record(HEAD, [BASE], failed)
        with self.assertRaises(sqlite3.ProgrammingError):
            self.opened[0].execute("SELECT 1")

    def test_preparing_a_write_does_not_run_it(self):
        def setup(db, rev):
            db.execute("CREATE TABLE events (id INTEGER)")
            db.execute("CREATE TRIGGER stop BEFORE INSERT ON events BEGIN SELECT RAISE(FAIL,'stop'); END")
            return {"insert": Query("write.sql", 1, "INSERT INTO events VALUES(1)")}
        data = record(HEAD, [BASE], setup)
        self.assertEqual(data["head"]["queries"][0]["result"], "fits")

    def test_preparation_cannot_change_foreign_key_checks_for_later_queries(self):
        for key in ["a_mode", "z_mode"]:
            def setup(db, rev):
                db.execute("CREATE TABLE parent (n INT)")
                db.execute("CREATE TABLE child (n INT REFERENCES parent(n))")
                return {key: Query("mode.sql", 1, "/*mode*/PRAGMA foreign_keys=OFF"),
                        "insert": Query("write.sql", 3, "INSERT INTO child VALUES(1)")}
            result = record(HEAD, [BASE], setup)
            self.assertEqual([q["result"] for q in result["head"]["queries"]], ["unknown", "unknown"])

    def test_compound_result_types_are_not_a_single_column_declaration(self):
        def setup(db, rev):
            db.execute("CREATE TABLE mixed (a TEXT, b INTEGER)")
            sql = "SELECT a FROM mixed UNION ALL SELECT b FROM mixed"
            return {"mixed": Query("mixed.sql", 1, sql, types=("BLOB",))}
        data = record(HEAD, [BASE], setup)
        self.assertEqual(data["head"]["queries"][0]["result"], "unknown")
