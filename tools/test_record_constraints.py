"""Exercise SQLite itself, including refusal by another rule."""
import json
import sqlite3
import unittest

from record_constraints import Boundary, record

HEAD = "1" * 40
BASE = "2" * 40


class Constraints(unittest.TestCase):
    def run_pair(self, rule, *, op=">=", limit=1, anchor=73, change="qty", extra=""):
        self.opened = []

        def schema(db, revision):
            self.opened.append(db)
            names = {"valid_id": 1}
            added = ""
            if revision == HEAD:
                names["positive"] = 2
                added = ", CONSTRAINT positive CHECK (" + rule + ")"
            db.execute("CREATE TABLE orders (id, qty, CONSTRAINT valid_id CHECK (id > 0)" + added + ")")
            if extra and revision == HEAD:
                db.execute(extra)
            return names

        case = Boundary("orders", change, op, limit, {"id": anchor})
        return record("orders.sql", HEAD, [BASE], schema, {"positive": case})

    def test_loose_boundary_accepts_both_rows_but_strict_rule_names_itself(self):
        data = self.run_pair("qty >= 0")
        self.assertNotIn("73", json.dumps(data["tests"]))
        self.assertEqual(data["tests"], [{
            "rule": "positive", "line": 2, "valid": "accepted",
            "invalid": "accepted", "rolled_back": [True, True]}])
        for db in self.opened:
            with self.assertRaises(sqlite3.ProgrammingError):
                db.execute("SELECT 1")
        self.assertEqual(self.run_pair("qty > 0")["tests"][0]["invalid"], {"refused": "positive"})

    def test_a_rejected_control_does_not_count_as_coverage(self):
        case = self.run_pair("qty > 0", anchor=-1)["tests"][0]
        self.assertEqual(case["valid"], {"refused": "valid_id"})
        self.assertEqual(case["invalid"], {"refused": "valid_id"})

    def test_the_first_row_cannot_survive_into_the_second(self):
        case = self.run_pair("qty > 0", extra="CREATE UNIQUE INDEX one ON orders(id)")["tests"][0]
        self.assertEqual(case["invalid"], {"refused": "positive"})

    def test_deferred_references_must_hold_before_rollback(self):
        def schema(db, rev):
            db.execute("CREATE TABLE parent (id INTEGER PRIMARY KEY)")
            db.execute("INSERT INTO parent VALUES (1)")
            db.commit()
            check = ", CONSTRAINT positive CHECK (qty > 0)" if rev == HEAD else ""
            db.execute("CREATE TABLE orders (id REFERENCES parent(id) DEFERRABLE "
                       "INITIALLY DEFERRED, qty INTEGER" + check + ")")
            return {"positive": 1} if rev == HEAD else {}

        for parent, outcome in [(2, "unknown"), (1, "accepted")]:
            case = Boundary("orders", "qty", ">=", 1, {"id": parent})
            data = record("orders.sql", HEAD, [BASE], schema, {"positive": case})
            self.assertEqual(data["tests"][0]["valid"], outcome)
            self.assertEqual(data["tests"][0]["invalid"], {"refused": "positive"})

    def test_ignored_inserts_and_missing_controls_are_not_successes(self):
        trigger = "CREATE TRIGGER skip BEFORE INSERT ON orders BEGIN SELECT RAISE(IGNORE); END"
        with self.assertRaises(ValueError):
            self.run_pair("qty > 0", extra=trigger)
        with self.assertRaises(ValueError):
            self.run_pair("qty > 0", change="id")
        with self.assertRaises(ValueError):
            record("orders.sql", HEAD, [BASE], lambda db, rev: {"fresh": 1} if rev == HEAD else {}, {})

    def test_generate_both_sides_of_each_integer_boundary(self):
        for op, pair in [(">", (4, 3)), (">=", (3, 2)), ("<", (2, 3)), ("<=", (3, 4))]:
            self.assertEqual(Boundary("orders", "qty", op, 3, {}).values(), pair)

    def test_sqlite_detects_loose_limits_at_both_ends(self):
        for op, loose in [(">", ">= 3"), (">=", ">= 2"), ("<", "<= 3"), ("<=", "<= 4")]:
            with self.subTest(op=op):
                for condition, expected in [(loose, "accepted"), (op + " 3", {"refused": "positive"})]:
                    result = self.run_pair("qty " + condition, op=op, limit=3)["tests"][0]
                    self.assertEqual(result["valid"], "accepted")
                    self.assertEqual(result["invalid"], expected)
                    self.assertEqual(result["rolled_back"], [True, True])

    def test_each_base_gets_a_fresh_store_and_reused_names_do_not_count(self):
        def schema(db, rev):
            db.execute("CREATE TABLE example (n INTEGER)")
            return {} if rev == BASE else {"old": 1}

        result = record("schema.sql", HEAD, [BASE, "3" * 40], schema, {})
        self.assertEqual(result["tests"], [])
        self.assertEqual([s["count"] for s in result["bases"]], [0, 1])
