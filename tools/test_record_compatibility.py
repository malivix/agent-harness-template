"""Previous callers must still work while the new schema rolls out."""
import json
import sqlite3
import unittest

from record_queries import Query, compatibility

HEAD = "1" * 40
BASE = "2" * 40
OTHER = "3" * 40


class Compatibility(unittest.TestCase):
    def setUp(self):
        self.opened = []

    def fixture(self, db, rev):
        self.opened.append(db)
        db.execute("CREATE TABLE sample (qty INTEGER NOT NULL)")
        db.execute("INSERT INTO sample VALUES (73)")
        db.commit()
        return {"quantity": Query("old.sql", 2, "SELECT qty FROM sample", types=("INTEGER",)),
                "unknown": Query("old.sql", 4, None),
                "existing": Query("old.sql", 6, "SELECT xyz FROM sample")}

    def test_only_old_literals_are_retried_on_migrated_data(self):
        def migrate(db, old, new):
            self.assertEqual(new, HEAD)
            self.assertEqual(db.execute("SELECT qty FROM sample").fetchall(), [(73,)])
            if old == BASE:
                db.execute("ALTER TABLE sample RENAME COLUMN qty TO amount")
            else:
                db.execute("ALTER TABLE sample ADD COLUMN note TEXT")

        result = compatibility(HEAD, [BASE, OTHER], self.fixture, migrate)
        self.assertNotIn("73", json.dumps(result["trials"]))
        self.assertNotIn("SELECT", json.dumps(result))
        self.assertEqual(len(result["trials"]), 2)
        for t, expected in zip(result["trials"], ["invalid", "fits"]):
            self.assertEqual(t["seeded_rows"], 1)
            outcomes = {q["name"]: (q["before"], q["after"]) for q in t["queries"]}
            self.assertEqual(outcomes, {"quantity": ("fits", expected),
                                       "unknown": ("unknown", "unknown"), "existing": ("invalid", "invalid")})
        self.assertEqual(len(self.opened), 2)
        for db in self.opened:
            with self.assertRaises(sqlite3.ProgrammingError):
                db.execute("SELECT 1")

    def test_type_change_is_detected_on_the_preserved_row(self):
        def migrate(db, old, new):
            db.execute("ALTER TABLE sample RENAME TO original")
            db.execute("CREATE TABLE sample (qty TEXT)")
            db.execute("INSERT INTO sample SELECT qty FROM original")
            db.commit()
        result = compatibility(HEAD, [BASE], self.fixture, migrate)
        queries = result["trials"][0]["queries"]
        self.assertEqual(next(q for q in queries if q["name"] == "quantity")["after"], "wrong_type")

    def test_a_nullable_addition_still_breaks_a_positional_insert(self):
        def setup(db, rev):
            self.fixture(db, rev)
            return {"bare": Query("old.sql", 2, "INSERT INTO sample VALUES(?)", (1,)),
                    "named": Query("old.sql", 3, "INSERT INTO sample(qty) VALUES(?)", (1,))}

        def migrate(db, old, new):
            db.execute("ALTER TABLE sample ADD COLUMN note TEXT")

        result = compatibility(HEAD, [BASE], setup, migrate)
        outcomes = {q["name"]: (q["before"], q["after"]) for q in result["trials"][0]["queries"]}
        self.assertEqual(outcomes, {"bare": ("fits", "wrong_arity"), "named": ("fits", "fits")})

    def test_empty_fixture_or_uncommitted_migration_never_yields_a_compatible_report(self):
        def empty(db, old):
            inventory = self.fixture(db, old)
            db.execute("DELETE FROM sample")
            db.commit()
            return inventory
        with self.assertRaises(ValueError):
            compatibility(HEAD, [BASE], empty, lambda *_: None)
        with self.assertRaises(ValueError):
            compatibility(HEAD, [BASE], self.fixture, lambda db, *_: db.execute("UPDATE sample SET qty=42"))
        for db in self.opened:
            with self.assertRaises(sqlite3.ProgrammingError):
                db.execute("SELECT 1")
