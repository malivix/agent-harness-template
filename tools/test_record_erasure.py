"""Exercise the same local deletion through synthetic record operations."""
import hashlib
import json
import sqlite3
import unittest

from record_erasure import record


def create(stores, marker):
    for db in stores.values():
        with db:
            db.execute("INSERT INTO copies VALUES (1,?)", (marker,))
    return True


def remove(stores):
    for db in stores.values():
        with db:
            db.execute("DELETE FROM copies WHERE id=1")
    return True


class Erasure(unittest.TestCase):
    def test_detect_text_and_derived_copies_without_recording_the_data(self):
        seen = []

        def insert(stores, marker):
            seen.append(marker)
            create(stores, marker)
            h = hashlib.sha256(marker.encode())
            db = stores["index"]
            with db:
                db.executemany("INSERT INTO copies VALUES (?,?)", [
                    (2, "text " + marker), (3, h.digest()), (4, h.hexdigest()),
                    (5, h.hexdigest().upper()), (6, b"\0" + marker.encode())])
            return True

        for _ in range(2):
            run = record("tree", ["primary", "index"], insert, remove)
            counts = {s["name"]: s["after"] for s in run["stores"]}
            self.assertEqual(counts, {"primary": 0, "index": 5})
            output = json.dumps(run)
            self.assertNotIn(seen[-1], output)
            self.assertNotIn(hashlib.sha256(seen[-1].encode()).hexdigest(), output)
        self.assertNotEqual(seen[0], seen[1])

    def test_a_missing_control_or_unread_store_is_not_a_clean_deletion(self):
        def erase(stores):
            with stores["main"]:
                stores["main"].execute("DELETE FROM copies")
            stores["other"].close()
            return True

        run = record("tree", ["main", "other"], create, erase)
        first, second = run["stores"]
        self.assertFalse(first["control"])
        self.assertIsNone(second["after"])

    def test_release_every_store_after_an_exception(self):
        handles = []

        def abort(stores):
            handles.extend(stores.values())
            raise RuntimeError("interrupted")

        with self.assertRaises(RuntimeError):
            record("tree", ["main", "index"], create, abort)
        self.assertEqual(len(handles), 2)
        for db in handles:
            with self.assertRaises(sqlite3.ProgrammingError):
                db.execute("SELECT 1")

    def test_no_success_for_a_missing_operation_or_duplicate_store(self):
        for names in [[], ["one", "one"]]:
            with self.assertRaises(ValueError):
                record("tree", names, create, remove)
        with self.assertRaises(ValueError):
            record("tree", ["one"], lambda *_: False, remove)
        with self.assertRaises(ValueError):
            record("tree", ["one"], create, lambda _: 1)

    def test_uncommitted_work_cannot_count_as_deleted(self):
        def unfinished(stores):
            stores["one"].execute("DELETE FROM copies WHERE id=1")
            return True

        run = record("tree", ["one"], create, unfinished)
        self.assertIsNone(run["stores"][0]["after"])
