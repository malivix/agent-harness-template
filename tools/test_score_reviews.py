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

    def records(self):
        header = ("case\tkind\treviewer_thread\treviewer_a\treviewer_b\t"
                  "comparison_thread\tcomparison_a\tcomparison_b")
        return [header] + ["\t".join(row) for row in self.rows]

    def score(self):
        return score_reviews.score(self.records())

    def test_paired_counts_keep_fault_and_consequence_together(self):
        result = self.score()
        self.assertIn("reviewer: 13/16 hits, 1/8 alarms", result)
        self.assertIn("comparison: 12/16 hits, 0/8 alarms", result)
        self.assertIn("hits: both 9, reviewer only 4, comparison only 3, neither 0", result)
        self.assertIn("alarms: both 0, reviewer only 1, comparison only 0, neither 7", result)

    def test_partial_overlap_on_faults_and_controls(self):
        self.rows[0][3:5] = ["miss", "miss"]
        for index in (17, 18):
            self.rows[index][3:5] = ["alarm", "alarm"]
        for index in (16, 19, 20, 21):
            self.rows[index][6:8] = ["alarm", "alarm"]
        self.assertEqual(self.score().splitlines(), [
            "reviewer: 12/16 hits, 3/8 alarms",
            "comparison: 12/16 hits, 4/8 alarms",
            "hits: both 9, reviewer only 3, comparison only 3, neither 1",
            "alarms: both 1, reviewer only 2, comparison only 3, neither 2",
        ])

    def test_wrong_header_cannot_relabel_grades(self):
        with self.assertRaisesRegex(ValueError, "columns"):
            score_reviews.score(["kind\tcase"])

    def test_swapped_prompt_columns_cannot_reverse_the_result(self):
        lines = self.records()
        fields = lines[0].split("\t")
        lines[0] = "\t".join(fields[:2] + fields[5:] + fields[2:5])
        with self.assertRaisesRegex(ValueError, "columns"):
            score_reviews.score(lines)

    def reject_field(self, column, value):
        original = self.rows[0][column]
        self.rows[0][column] = value
        try:
            with self.assertRaises(ValueError):
                self.score()
        finally:
            self.rows[0][column] = original

    def test_cannot_reuse_case_or_thread_across_prompts(self):
        for column in (0, 2, 5):
            for other in (0, 2, 5):
                with self.subTest(column=column, other=other):
                    self.reject_field(column, self.rows[1][other])
        self.reject_field(2, self.rows[0][0])
        self.reject_field(5, self.rows[0][2])

    def test_incomplete_or_disputed_grades_cannot_count(self):
        for column, value in ((0, "0"), (1, "other"), (2, "f" * 63 + "G"),
                              (3, "miss"), (4, ""), (5, ""), (6, "hit"), (7, "unknown")):
            with self.subTest(column=column):
                self.reject_field(column, value)
        self.rows[0][3:5] = ["clear", "clear"]
        with self.assertRaises(ValueError):
            self.score()

    def test_each_prompt_requires_a_grade_for_the_case_type(self):
        for index, invalid in ((0, ("clear", "alarm", "", "unknown")),
                               (16, ("hit", "cause", "miss", "", "unknown"))):
            for start in (3, 6):
                for grade in invalid:
                    with self.subTest(index=index, start=start, grade=grade):
                        row = self.rows[index]
                        original = row[start:start + 2]
                        row[start:start + 2] = [grade, grade]
                        with self.assertRaises(ValueError):
                            self.score()
                        row[start:start + 2] = original

    def test_require_every_fault_even_with_eight_clean_pairs(self):
        self.rows.pop(0)
        with self.assertRaises(ValueError):
            self.score()

    def test_extra_field_or_record_cannot_shift_a_grade(self):
        self.rows[0].append("hit")
        with self.assertRaises(ValueError):
            self.score()
        self.rows[0].pop()
        self.rows.append([f"{300:064x}", "fault", f"{301:064x}", "hit", "hit",
                          f"{302:064x}", "miss", "miss"])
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
