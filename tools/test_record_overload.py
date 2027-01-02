"""An ordinary local callback is enough to observe the worker and queue."""
from dataclasses import replace
import unittest

from record_overload import Load, snapshot, windows, schedule


SPEC = Load("stock", "local", "test", 4, 2, 1000, 1000, 100000)


class Overload(unittest.TestCase):
    def test_arrival_rate_doubles_then_returns(self):
        self.assertEqual(schedule(SPEC), [0, 1000, 2000, 2500, 3000, 3500,
                                          4000, 5000, 6000, 7000])

    def test_clip_service_and_queue_to_each_half_open_interval(self):
        events = [[0, 0, 0, 17, True], [1, 0, 7, 18, False],
                  [2, 0, 8, 24, True], [3, 0, 19, 20, True]]
        self.assertEqual(windows([0, 10, 20, 25], events, 20),
                         [[20, 7, 1], [20, 23, 2], [5, 4, 1], [0, 0, 0]])

    def test_termination_and_restart_are_separate(self):
        seen = []

        def serve(i, seed):
            seen.append((i, seed))
            return i != 3

        run = snapshot("tree", SPEC, serve, lambda: len(seen) // 5)
        self.assertEqual(seen, [(i, 4) for i in range(10)])
        self.assertTrue(run["complete"])
        self.assertEqual(run["restarts"], 2)
        self.assertFalse(run["events"][3][-1])
        self.assertEqual(len(run["meters"][0]["samples"]), 4)

    def test_reject_ambiguous_intervals_before_any_call(self):
        for bad in [dict(period_us=3), dict(count=0), dict(count=100000),
                    dict(period_us=20000000), dict(deadline_us=0)]:
            with self.assertRaises(ValueError):
                snapshot("now", replace(SPEC, **bad), lambda *_: self.fail(), lambda: 1)

    def test_unverified_answer_and_missing_instance_are_unknown(self):
        with self.assertRaises(ValueError):
            snapshot("now", SPEC, lambda *_: 200, lambda: 1)
        with self.assertRaises(ValueError):
            snapshot("now", SPEC, lambda *_: True, lambda: None)
