"""Run changed SELECT statements only against disposable in-memory fixtures."""
import json
import sqlite3
import unittest

from record_query_edits import Query, edits, record

HEAD = "1" * 40
BASE = "2" * 40
OTHER = "3" * 40


class Mutations(unittest.TestCase):
    def setUp(self):
        self.opened = []

    def setup(self, db):
        self.opened.append(db)
        db.executescript("""
        CREATE TABLE purchases(id INTEGER PRIMARY KEY, buyer INT, region INT, discount INT);
        CREATE TABLE buyers(id INTEGER PRIMARY KEY);
        INSERT INTO purchases VALUES(1,1,1,NULL),(2,2,2,1),(3,3,2,2);
        INSERT INTO buyers VALUES(1),(2);
        """)

    def evaluate(self, sql, *checks, **kwargs):
        case = Query("src/orders.py", 3, sql, checks, **kwargs)
        report = record(HEAD, [BASE], lambda rev: {"orders": case} if rev == HEAD else {}, self.setup)
        self.assertNotIn("purchases", json.dumps(report))
        return report["head"]["queries"][0]["edits"]

    def test_four_operators_on_real_statements(self):
        for op, sql, count in [
            ("join", "SELECT p.id FROM purchases p LEFT JOIN buyers b ON b.id=p.buyer", 3),
            ("null", "SELECT id FROM purchases WHERE discount IS NULL", 1),
            ("limit", "SELECT id FROM purchases LIMIT 2", 2),
            ("group", "SELECT count(*) FROM purchases GROUP BY region", 2),
        ]:
            with self.subTest(op=op):
                def checked(run):
                    return len(run(sql)) == count

                def weak(run):
                    return bool(run(sql))
                [caught] = self.evaluate(sql, weak, checked)
                self.assertEqual((caught["operator"], caught["outcome"], caught["rerun"]), (op, "caught", 2))
                [survivor] = self.evaluate(sql, weak)
                self.assertEqual(survivor["outcome"], "survived")
        for db in self.opened:
            with self.assertRaises(sqlite3.ProgrammingError):
                db.execute("SELECT 1")

    def test_only_reaching_tests_are_rerun(self):
        visited = []
        sql = "SELECT id FROM purchases LIMIT 2"

        def misses(run):
            visited.append("miss")
            return run("SELECT count(*) FROM purchases") == [(3,)]
        [missed] = self.evaluate(sql, misses)
        self.assertEqual(missed["outcome"], "unreached")
        self.assertEqual(missed["rerun"], 0)
        visited.clear()
        [hit] = self.evaluate(sql, misses, lambda run: len(run(sql)) == 2)
        self.assertEqual(hit["outcome"], "caught")
        self.assertEqual(visited, ["miss"])

    def test_neither_a_failing_control_nor_a_broken_test_is_a_detection(self):
        sql = "SELECT id FROM purchases LIMIT 2"
        with self.assertRaises(ValueError):
            self.evaluate(sql, lambda run: len(run(sql)) == 7)

        def unrelated(run):
            if len(run(sql)) == 1:
                raise RuntimeError("unrelated failure")
            return True
        with self.assertRaises(RuntimeError):
            self.evaluate(sql, unrelated)
        with self.assertRaises(sqlite3.ProgrammingError):
            self.opened[-1].execute("SELECT 1")

    def test_a_sorted_caller_can_declare_equivalent_order_but_not_a_changed_subset(self):
        sql = "SELECT id FROM purchases ORDER BY id DESC"
        [item] = self.evaluate(sql, lambda run: sorted(run(sql)) == [(1,), (2,), (3,)], order_independent=True)
        self.assertEqual(item["outcome"], "equivalent")
        [item] = self.evaluate(sql, lambda run: bool(run(sql)))
        self.assertEqual(item["outcome"], "survived")
        sql += " LIMIT 2"
        trials = self.evaluate(sql, lambda run: bool(run(sql)), order_independent=True)
        self.assertNotIn("equivalent", [trial["outcome"] for trial in trials])

    def test_literals_and_comments_never_become_edit_sites(self):
        sql = """SELECT 'LEFT JOIN', "LIMIT 3", 'it''s IS NULL' FROM purchases
                 /* GROUP BY region */ WHERE buyer IS NOT NULL -- LIMIT 4"""
        [item] = edits(sql)
        self.assertEqual(item.operator, "null")
        self.assertEqual(item.sql, sql.replace("buyer IS NOT NULL", "buyer IS NULL"))

    def test_a_failure_without_a_changed_observation_is_not_a_detection(self):
        sql = "SELECT id FROM purchases LIMIT 10"
        checks = iter([True, False, True])

        def flaky(run):
            run(sql)
            return next(checks)
        with self.assertRaises(ValueError):
            self.evaluate(sql, flaky)

    def test_an_invalid_sql_edit_is_not_a_failed_assertion(self):
        sql = "SELECT region FROM purchases GROUP BY region HAVING region > 0"
        [item] = self.evaluate(sql, lambda run: len(run(sql)) == 2)
        self.assertEqual(item["outcome"], "invalid")

    def test_equal_numbers_of_different_sqlite_types_can_be_observed(self):
        sql = "SELECT amount FROM purchases WHERE discount IS NULL"

        def setup(db):
            db.executescript("CREATE TABLE purchases(amount, discount INTEGER);"
                             "INSERT INTO purchases VALUES (1,NULL),(1.0,1);")

        def check(run):
            return type(run(sql)[0][0]) is int

        query = Query("src/orders.py", 1, sql, (check,))
        report = record(HEAD, [BASE], lambda rev: {"orders": query} if rev == HEAD else {}, setup)
        [trial] = report["head"]["queries"][0]["edits"]
        self.assertEqual(trial["outcome"], "caught")

    def test_unchanged_queries_are_excluded_even_when_base_order_changes(self):
        query = Query("src/a.py", 1, "SELECT id FROM purchases LIMIT 2", ())
        report = record(HEAD, [BASE, OTHER], lambda rev: {} if rev == BASE else {"orders": query}, self.setup)
        self.assertEqual(report["head"]["queries"][0]["edits"], [])
        self.assertEqual(self.opened, [])
