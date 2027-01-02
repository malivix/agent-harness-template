import unittest

from tools.record_operations import apdex, availability, burn

HEADER = ("a"*40, "tasks", 1000)


class Windows(unittest.TestCase):
    def test_exact_target_and_quick_error(self):
        r = apdex(*HEADER, 10, [(0, False), (10, True), (11, True), (40, True), (41, True)])
        self.assertEqual(r["observation"], dict(target_ms=10, satisfied=1, tolerating=2, errors=1, total=5))

    def test_same_requests_in_the_overlapping_suffix(self):
        r = burn(*HEADER, [(999, False), (899, True), (900, True)], goal_ppm=999000,
                 budget_ppm=20000, period_ms=2000, recent_ms=100)
        self.assertEqual(r["observation"]["all"], [1,3])
        self.assertEqual(r["observation"]["recent"], [1,2])

    def test_exclude_maintenance_from_traffic(self):
        r = availability(*HEADER, [(10,False), (99,False), (100,True), (101,False)],
                         [(99, None)], [(10,90),(89,100)], goal_ppm=990000)
        self.assertEqual(r["observation"]["requests"], [1,2])
        self.assertEqual(r["observation"]["incidents"], [[99,None]])
        self.assertIsNone(availability(*HEADER, None, [], [], goal_ppm=990000)["observation"]["requests"])

    def test_reject_incomplete_observations(self):
        for events in [[], [(1,1)], [(-1,True)], [(1,None)], [(0,True,True)]]:
            with self.assertRaises(ValueError):
                apdex(*HEADER, 10, events)
        for recent in [0, 100, 1000]:
            with self.assertRaises(ValueError):
                burn(*HEADER, [(0,True)], goal_ppm=999000, budget_ppm=20000, period_ms=2000, recent_ms=recent)
        for planned in [[(3, None)], [(4,3)], [(5,1001)], [(0,1000)]]:
            with self.assertRaises(ValueError):
                availability(*HEADER, None, [], planned, goal_ppm=990000)
