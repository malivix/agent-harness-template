"""An in-process test service. No sockets or external processes."""
import unittest
from unittest.mock import patch

from record_load import Workload, record


def setup(**kwargs):
    args = dict(operation="stock", host="local", build="debug", seed=4,
                count=60, period_us=70, window_us=1000000, dispatch_limit_us=100000,
                p95_us=10000, minimum_per_s=40)
    return Workload(**(args | kwargs))


class Load(unittest.TestCase):
    def test_validity_is_recorded_separately_and_time_includes_the_queue(self):
        def answer(i, seed):
            return (i+seed) % 2 == 0
        data = record("tree", setup(), answer)
        run, = data["head"]["runs"]
        self.assertEqual(len(run["events"]), 60)
        self.assertEqual(sum(event[4] for event in run["events"]), 30)
        for i, (key, dispatch, queued, elapsed, valid) in enumerate(run["events"]):
            self.assertEqual(key, i)
            self.assertGreaterEqual(elapsed, dispatch+queued)
        self.assertTrue(data["complete"])

    def test_never_use_a_partial_or_uncertain_recording(self):
        def fail(i, seed):
            if i == 8:
                raise RuntimeError("interrupted")
            return True
        with self.assertRaises(RuntimeError):
            record("tree", setup(), fail)
        with self.assertRaises(ValueError):
            record("tree", setup(), lambda *_: None)

    def test_wrong_window_and_generator_delays(self):
        with self.assertRaises(ValueError):
            record("tree", setup(window_us=4000), lambda *_: True)
        with patch("record_load.monotonic_ns", side_effect=[0, 10000000]):
            with self.assertRaises(ValueError):
                record("tree", setup(dispatch_limit_us=1), lambda *_: True)

    def test_only_admitted_work_is_inside_the_service(self):
        clock = [0, 20000, 30000, 100000]
        with patch("record_load.monotonic_ns", side_effect=clock):
            data = record("tree", setup(count=1), lambda *_: True, steady=True)
        run, = data["head"]["runs"]
        self.assertEqual(run["events"], [[0, 20, 10, 100, True]])
        self.assertEqual(run["flow"]["active_us"], 80)

    def test_compare_each_pair_with_the_same_workload(self):
        order = []
        def factory(name):
            def service(i, seed):
                if not i:
                    order.append((name,seed))
                return True
            return service
        data = record("current", setup(), factory("a"), previous={"old":factory("b")}, pairs=6)
        self.assertEqual(order, [(name,4) for name in "baabbaabbaab"])
        self.assertEqual(data["bases"][0]["revision"], "old")
        self.assertEqual(len(data["head"]["runs"]), 6)
        self.assertEqual([r["pair"] for r in data["bases"][0]["runs"]], list(range(1,7)))


if __name__ == "__main__":
    unittest.main()
