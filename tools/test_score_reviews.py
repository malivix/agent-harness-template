"""Check the evidence needed to compare two sets of independent reviews."""

import unittest

if __package__:
    from . import score_reviews
else:
    import score_reviews


class ScoreTest(unittest.TestCase):
    def setUp(self):
        self.rows = []
        for i in range(24):
            kind = "fault" if i < 16 else "clean"
            first = ("hit" if i < 13 else "cause") if i < 16 else ("alarm" if i == 16 else "clear")
            second = ("hit" if i >= 4 else "miss") if i < 16 else "clear"
            self.rows.append([f"{i:064x}", kind, f"{100+i:064x}", first, first,
                              f"{200+i:064x}", second, second])

    def score(self):
        lines = [score_reviews.HEADER] + ["\t".join(row) for row in self.rows]
        return score_reviews.score(lines)

    def test_paired_counts_keep_fault_and_consequence_together(self):
        result = self.score()
        self.assertIn("reviewer: 13/16 hits, 1/8 alarms", result)
        self.assertIn("comparison: 12/16 hits, 0/8 alarms", result)
        self.assertIn("hits: both 9, reviewer only 4, comparison only 3, neither 0", result)
        self.assertIn("alarms: both 0, reviewer only 1, comparison only 0, neither 7", result)

    def test_cannot_reuse_case_or_thread_across_prompts(self):
        for column, other in ((0, 0), (2, 2), (5, 5), (2, 5), (5, 2)):
            with self.subTest(column=column, other=other):
                original = self.rows[0][column]
                self.rows[0][column] = self.rows[1][other]
                with self.assertRaises(ValueError):
                    self.score()
                self.rows[0][column] = original

    def test_incomplete_or_disputed_grades_cannot_count(self):
        for column, value in ((0, "0"), (1, "other"), (2, "f" * 63 + "G"),
                              (3, "miss"), (4, ""), (5, ""), (6, "hit"), (7, "unknown")):
            with self.subTest(column=column):
                original = self.rows[0][column]
                self.rows[0][column] = value
                with self.assertRaises(ValueError):
                    self.score()
                self.rows[0][column] = original
        self.rows[0][3:5] = ["clear", "clear"]
        with self.assertRaises(ValueError):
            self.score()

    def test_check_denominators_even_with_24_pairs(self):
        row = self.rows.pop()
        with self.assertRaises(ValueError):
            self.score()
        self.rows.append(row)
        row[1] = "fault"
        row[3:5] = row[6:8] = ["hit", "hit"]
        with self.assertRaises(ValueError):
            self.score()
