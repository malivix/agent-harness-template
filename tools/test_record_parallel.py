"""Exercise the concurrent fixture on a real disposable store."""
from dataclasses import replace
import hashlib
import unittest
from unittest.mock import Mock, patch

from record_parallel import Rule, record

QUERY = "SELECT qty FROM stock WHERE qty < 0"


def setup(db, seed):
    db.execute("CREATE TABLE stock(qty INTEGER)")
    db.execute("INSERT INTO stock VALUES(1)")


def guarded(db, worker):
    db.execute("UPDATE stock SET qty=qty-1 WHERE qty>0")


def broken(db, worker):
    db.execute("UPDATE stock SET qty=qty-1")


def planted(db, worker, after_read):
    allowed = db.execute("SELECT qty FROM stock").fetchone()[0] > 0
    after_read()
    if allowed:
        broken(db, worker)


RULE = Rule("stock", "reserve.py", 7, QUERY, setup, guarded, planted, "reserve")


class Recording(unittest.TestCase):
    def run_pair(self, rule):
        return record("new", ["old"], lambda rev: {
            "remaining": rule if rev == "new" else RULE
        }, workers=2, rounds=2, seed=7)

    def test_control_and_application_get_fresh_state_every_round(self):
        data = self.run_pair(replace(RULE, operation=broken))
        for snap, failures in [(data["head"], 1), (data["bases"][0], 0)]:
            entry, = snap["entries"]
            self.assertEqual(entry["operation"], "reserve")
            self.assertEqual(entry["query_hash"], hashlib.sha256(QUERY.encode()).hexdigest())
            self.assertNotIn(QUERY, str(data))
            self.assertEqual(entry["actual"], [[2, failures], [2, failures]])
            self.assertEqual(entry["control"], [[2, 1], [2, 1]])

    def test_no_credit_for_missing_the_planted_error(self):
        def guarded_control(db, worker, sync):
            sync()
            guarded(db, worker)

        quiet = replace(RULE, control=guarded_control)
        with self.assertRaisesRegex(ValueError, "never broke"):
            self.run_pair(quiet)

    def test_interrupted_worker_aborts_the_other_worker_waiting_to_write(self):
        def interrupted(db, worker, sync):
            if worker == 0:
                raise RuntimeError("interrupted")
            sync()

        with self.assertRaisesRegex(RuntimeError, "interrupted"):
            self.run_pair(replace(RULE, control=interrupted))

    def test_waiter_does_not_hide_the_failure_of_a_later_worker(self):
        def interrupted(db, worker, sync):
            if worker == 1:
                raise ValueError("could not read stock")
            sync()

        with self.assertRaisesRegex(ValueError, "could not read stock"):
            self.run_pair(replace(RULE, control=interrupted))

    def test_uncommitted_work_is_incomplete(self):
        def unfinished(db, worker):
            db.execute("BEGIN")

        with self.assertRaisesRegex(ValueError, "transaction"):
            self.run_pair(replace(RULE, operation=unfinished))

    def test_missing_participant_breaks_the_read_barrier(self):
        def not_all(db, worker, sync):
            if worker:
                sync()

        with self.assertRaisesRegex(ValueError, "must synchronize after reading"):
            self.run_pair(replace(RULE, control=not_all))

    def test_initially_broken_rule_cannot_demonstrate_a_concurrency_failure(self):
        with self.assertRaisesRegex(ValueError, "before"):
            self.run_pair(replace(RULE, query="SELECT qty FROM stock"))

    def test_serial_run_is_not_a_comparison(self):
        with self.assertRaises(ValueError):
            record("a", ["b"], lambda rev: {"remaining": RULE}, workers=1, rounds=1, seed=7)

    def test_partial_submission_releases_waiters_before_pool_shutdown(self):
        gates = [Mock(), Mock()]
        observed = []
        with patch("record_parallel.Barrier", side_effect=gates), patch(
                "record_parallel.ThreadPoolExecutor") as executor:
            pool = executor.return_value
            pool.__enter__.return_value.map.side_effect = RuntimeError("thread unavailable")
            pool.__exit__.side_effect = lambda *_: observed.extend(gate.abort.called for gate in gates)
            with self.assertRaisesRegex(RuntimeError, "thread unavailable"):
                self.run_pair(RULE)
        self.assertEqual(observed, [True, True])


if __name__ == "__main__":
    unittest.main()
