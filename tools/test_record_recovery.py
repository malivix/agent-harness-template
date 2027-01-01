"""Synthetic stores only."""
import unittest
from unittest.mock import patch
from contextlib import closing
import sqlite3

from record_recovery import Backup, manifest, replicas, restore


def database():
    db = sqlite3.connect(":memory:", isolation_level=None)
    db.executescript("CREATE TABLE inventory(id INTEGER PRIMARY KEY, qty INTEGER, stamp_ms INTEGER);"
                     "INSERT INTO inventory VALUES(1,1,92);")
    return db


class Recovery(unittest.TestCase):
    def test_select_latest_complete_copy_before_incident(self):
        def forbidden():
            raise AssertionError("wrong copy")

        with closing(database()) as db:
            expected = manifest(db)
        backups = [Backup(99, expected, database), Backup(110, expected, forbidden),
                   Backup(97, expected, forbidden)]
        report = restore("tree", "stock", backups, incident_ms=100, time_limit_ms=9, age_limit_ms=8)
        run = report["run"]
        self.assertEqual(run["selected_ms"], 99)
        self.assertEqual(run["expected"], run["restored"])
        self.assertEqual(run["restored"][0]["newest_ms"], 92)

    def test_an_altered_value_changes_the_digest(self):
        with closing(database()) as db:
            before = manifest(db)
            db.execute("UPDATE inventory SET qty=2")
            after = manifest(db)
        self.assertNotEqual(before[0]["digest"], after[0]["digest"])
        self.assertEqual(before[0]["rows"], after[0]["rows"])

    def test_missing_tables_are_recorded(self):
        with closing(database()) as db:
            expected = manifest(db)
        copy = Backup(95, expected, lambda: sqlite3.connect(":memory:"))
        report = restore("tree", "stock", [copy], incident_ms=100, time_limit_ms=9, age_limit_ms=8)
        self.assertEqual(report["run"]["restored"], [])

    def test_duplicate_copies_are_ambiguous(self):
        copy = Backup(90, [], database)
        with self.assertRaises(ValueError):
            restore("tree", "stock", [copy,copy], incident_ms=100, time_limit_ms=9, age_limit_ms=8)

    def test_wait_for_both_copies_and_preserve_every_poll(self):
        applied = set()
        attempts = {}
        def slow(marker):
            if marker not in applied:
                return False
            attempts[marker] = attempts.get(marker,0)+1
            return attempts[marker] >= 3

        report = replicas("tree", "stock", [1,2], applied.add,
                          {"slow":slow,"ready":applied.__contains__}, limit_ms=5, max_polls=5)
        for sample in report["run"]["samples"]:
            polls = dict(sample["polls"])
            self.assertEqual([seen for _,_,seen in polls["slow"]], [False,False,True])
            self.assertEqual(len(polls["ready"]), 1)

    def test_missing_confirmations_and_reused_markers_do_not_pass(self):
        for result in [True, False, None]:
            with self.assertRaises(ValueError):
                replicas("tree", "stock", [1], lambda _: None, {"a":lambda _:result},
                         max_polls=2, limit_ms=5)

    def test_duplicate_labels_cannot_hide_a_stalled_replica(self):
        applied = set()
        readers = [("a", lambda _: False), ("a", applied.__contains__)]
        with self.assertRaises(ValueError):
            replicas("tree", "stock", [1], applied.add, readers, max_polls=2, limit_ms=5)
        self.assertFalse(applied)

    def test_submillisecond_polls_preserve_order_and_cover_confirmation(self):
        observed = iter([False, False, True])
        with patch("record_recovery.monotonic_ns", side_effect=[0, 100, 200, 300, 400]):
            data = replicas("tree", "stock", [1], lambda _: None, {"a":lambda _:next(observed)},
                            max_polls=2, limit_ms=1)
        polls = dict(data["run"]["samples"][0]["polls"])["a"]
        self.assertEqual(polls, [[0, 0, False], [0, 1, True]])


if __name__ == "__main__":
    unittest.main()
