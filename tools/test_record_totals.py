"""Tests for the isolated store-pair recorder."""
import sqlite3
import unittest

from record_totals import Pair, record


QUERY = "SELECT amount FROM entries"


def scenario(stores, seed, fault):
    for db in stores.values():
        db.execute("CREATE TABLE entries(amount INTEGER)")
    stores["orders"].execute("INSERT INTO entries VALUES (?)", (seed,))
    if fault is None:
        stores["receipts"].execute("INSERT INTO entries VALUES (?)", (seed,))

    def advance(ms):
        if ms >= 2 and fault == "late":
            stores["receipts"].execute("INSERT INTO entries VALUES (?)", (seed,))
        return fault != "late" or ms >= 2

    return fault, advance


def pair(fault="late", callback=scenario, query=QUERY, wait=2):
    return Pair("paired", fault, wait, ("orders", query), ("receipts", QUERY), callback)


class Totals(unittest.TestCase):
    def test_control_and_injection_use_separate_empty_stores(self):
        snapshot = record("head", 7, [pair(), pair("dropped")])
        late, dropped = snapshot["entries"]
        self.assertEqual(late["trial"]["values"], [[7], [7]])
        self.assertEqual(dropped["trial"]["values"], [[7], []])
        self.assertEqual(dropped["control"]["values"], [[7], [7]])
        self.assertNotEqual(dropped["trial"]["id"], dropped["control"]["id"])

    def test_an_unfinished_delivery_cannot_be_a_failure(self):
        with self.assertRaises(ValueError):
            record("head", 7, [pair(wait=1)])

    def test_a_missing_failure_or_unusable_control_is_rejected(self):
        for callback in (lambda db, seed, fault: scenario(db, seed, None),
                         lambda db, seed, fault: scenario(db, seed, "dropped")):
            with self.assertRaises(ValueError):
                record("head", 7, [pair(callback=callback)])

    def test_the_read_is_one_integer_column(self):
        for query in ("SELECT NULL FROM entries", "SELECT amount, amount FROM entries",
                      "SELECT 1.5 FROM entries", "SELECT NULL, NULL WHERE 0"):
            with self.assertRaises(ValueError):
                record("head", 7, [pair(query=query)])

    def test_write_statements_cannot_change_the_fixture_during_collection(self):
        with self.assertRaises((ValueError, sqlite3.DatabaseError)):
            record("head", 7, [pair(query="DELETE FROM entries")])

    def test_two_names_for_the_same_store_are_not_independent(self):
        entry = Pair("paired", "late", 2, ("orders", QUERY), ("orders", QUERY), scenario)
        with self.assertRaises(ValueError):
            record("head", 7, [entry])
