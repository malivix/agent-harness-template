"""Check the evidence needed to compare two sets of independent reviews."""

import os
import subprocess
import sys
import unittest
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory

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

    def test_original_command_reads_the_combined_table(self):
        with TemporaryDirectory() as folder:
            grades = Path(folder) / "grades.tsv"
            grades.write_text("\n".join(self.records()), encoding="utf-8")
            cmd = [sys.executable, "-B", score_reviews.__file__, grades]
            result = subprocess.run(cmd, check=True, capture_output=True, text=True, timeout=5)
        self.assertEqual(result.stdout, (
            "reviewer: 13/16 hits, 1/8 alarms\n"
            "comparison: 12/16 hits, 0/8 alarms\n"
            "hits: both 9, reviewer only 4, comparison only 3, neither 0\n"
            "alarms: both 0, reviewer only 1, comparison only 0, neither 7\n"
        ))
        self.assertEqual(result.stderr, "")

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


class BlindScoreTest(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        root = Path(folder.name)
        self.assignment = root / "assignments"
        self.first = root / "first"
        self.second = root / "second"
        self.pairs = ["case\tkind\treviewer_thread\tcomparison_thread"]
        grades = []
        for i in range(24):
            kind = "fault" if i < 16 else "clean"
            reviewer, comparison = f"{100+i:064x}", f"{200+i:064x}"
            self.pairs.append(f"{i:064x}\t{kind}\t{reviewer}\t{comparison}")
            if kind == "fault":
                reviewer_grade = "hit" if i < 13 else "miss"
                comparison_grade = "hit" if i >= 4 else "cause"
            else:
                reviewer_grade = "alarm" if i == 16 else "clear"
                comparison_grade = "clear"
            grades.extend([f"{reviewer}\t{reviewer_grade}", f"{comparison}\t{comparison_grade}"])
        self.save_pairs()
        self.grades = ["thread\tgrade", *grades]
        self.write(self.first, self.grades)
        self.write(self.second, ["thread\tgrade", *reversed(grades)])

    @staticmethod
    def write(path, lines):
        path.write_bytes(("\n".join(lines) + "\n").encode())

    def save_pairs(self):
        self.write(self.assignment, self.pairs)
        self.digest = sha256(self.assignment.read_bytes()).hexdigest()

    def invoke(self, error=None):
        cmd = [sys.executable, "-B", score_reviews.__file__, "--blind", self.digest,
               self.assignment, self.first, self.second]
        return self.check_output(cmd, error)

    def check_output(self, cmd, error):
        result = subprocess.run(cmd, check=False, capture_output=True, text=True, timeout=5)
        if error is None:
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stderr, "")
            return result.stdout
        self.assertEqual(result.returncode, 1)
        self.assertEqual(result.stdout, "")
        self.assertIn(error, result.stderr)
        self.assertNotIn("Traceback", result.stderr)
        self.assertNotIn("private", result.stderr)

    def test_blind_grades_follow_threads_even_when_orders_differ(self):
        self.assertEqual(self.invoke().splitlines(), [
            "reviewer: 13/16 hits, 1/8 alarms",
            "comparison: 12/16 hits, 0/8 alarms",
            "hits: both 9, reviewer only 4, comparison only 3, neither 0",
            "alarms: both 0, reviewer only 1, comparison only 0, neither 7",
        ])

    def test_reversing_the_prompt_assignments_invalidates_the_digest(self):
        lines = [self.pairs[0]]
        for row in self.pairs[1:]:
            case, kind, reviewer, comparison = row.split("\t")
            lines.append(f"{case}\t{kind}\t{comparison}\t{reviewer}")
        self.write(self.assignment, lines)
        self.invoke("digest")

    def test_do_not_count_the_same_file_twice(self):
        self.second.unlink()
        os.link(self.first, self.second)
        self.invoke("different files")

    def test_missing_extra_duplicate_or_disputed_grade_cannot_count(self):
        for path in (self.first, self.second):
            for rows, reason in [
                    (self.grades[:-1], "missing"),
                    (self.grades + [f"{800:064x}\thit"], "extra"),
                    (self.grades + [self.grades[1]], "repeated"),
                    (self.grades[:-1] + [self.grades[1]], "repeated"),
                    (self.grades[:-1] + [f"{223:064x}\talarm"], "inconsistent"),
                    ([self.grades[0], f"{100:064x}\tmiss", *self.grades[2:]], "inconsistent"),
                    (self.grades + ["private"], "fields")]:
                with self.subTest(path=path.name, reason=reason):
                    self.write(path, rows)
                    self.invoke(reason)
            self.write(path, self.grades)

    def test_assignments_still_require_valid_independent_pairs(self):
        self.pairs[2] = self.pairs[1]
        self.save_pairs()
        self.invoke("repeated")

    def test_require_the_exact_bytes_including_line_endings(self):
        old = self.assignment.read_bytes()
        self.assignment.write_bytes(old.replace(b"\n", b"\r\n"))
        self.invoke("digest")
        self.digest = sha256(self.assignment.read_bytes()).hexdigest()
        self.assertIn("reviewer: 13/16", self.invoke())

    def test_wrong_headers_cannot_exchange_roles_or_grades(self):
        self.pairs[0] = "case\tkind\tcomparison_thread\treviewer_thread"
        self.save_pairs()
        self.invoke("columns")
        self.pairs[0] = "case\tkind\treviewer_thread\tcomparison_thread"
        self.save_pairs()
        self.write(self.first, ["grade\tthread", *self.grades[1:]])
        self.invoke("columns")

    def test_bad_grade_cannot_pass_even_when_both_graders_agree(self):
        self.grades[1] = f"{100:064x}\tclear"
        for path in (self.first, self.second):
            self.write(path, self.grades)
        self.invoke("inconsistent")

    def test_missing_sheet_never_discloses_its_path(self):
        self.first = self.first.with_name("private-grader")
        self.invoke("Cannot read")

    def resolution_files(self):
        self.third = self.first.with_name("private-third")
        self.fourth = self.first.with_name("private-fourth")
        # A and B disagree on the first fault and the last clean response.
        self.write(self.first, [*self.grades[:-1], f"{223:064x}\talarm"])
        self.write(self.second, [self.grades[0], f"{100:064x}\tmiss", *self.grades[2:]])
        self.decisions = [f"{100:064x}\tmiss", f"{223:064x}\tclear"]
        self.write(self.third, [self.grades[0], *self.decisions])
        self.write(self.fourth, [self.grades[0], *reversed(self.decisions)])
        self.originals = [self.digest, self.assignment,
                          sha256(self.first.read_bytes()).hexdigest(), self.first,
                          sha256(self.second.read_bytes()).hexdigest(), self.second]

    def resolve(self, error=None):
        cmd = [sys.executable, "-B", score_reviews.__file__, "--resolved",
               *self.originals, self.third, self.fourth]
        return self.check_output(cmd, error)

    def test_only_disputed_responses_can_change(self):
        self.resolution_files()
        self.assertEqual(self.resolve().splitlines(), [
            "reviewer: 12/16 hits, 1/8 alarms",
            "comparison: 12/16 hits, 0/8 alarms",
            "hits: both 9, reviewer only 3, comparison only 3, neither 1",
            "alarms: both 0, reviewer only 1, comparison only 0, neither 7",
        ])
        self.invoke("inconsistent")
        for digest, path in zip(self.originals[::2], self.originals[1::2]):
            self.assertEqual(sha256(path.read_bytes()).hexdigest(), digest)

    def test_require_the_original_assignment_and_both_original_grades(self):
        self.resolution_files()
        for path in self.originals[1::2]:
            data = path.read_bytes()
            path.write_bytes(data.replace(b"\n", b"\r\n"))
            self.resolve("digest")
            path.write_bytes(data)

    def test_reject_repeated_decisions(self):
        self.resolution_files()
        self.write(self.third, [self.grades[0], *self.decisions, self.decisions[0]])
        self.resolve("repeated thread")

    def test_keep_a_second_disagreement_open(self):
        self.resolution_files()
        self.write(self.fourth, [self.grades[0], f"{100:064x}\thit", self.decisions[1]])
        self.resolve("inconsistent")

    def test_decisions_must_use_different_files(self):
        self.resolution_files()
        self.fourth.unlink()
        os.link(self.third, self.fourth)
        self.resolve("different files")

    def test_an_invalid_original_grade_is_not_a_dispute(self):
        self.resolution_files()
        self.write(self.first, [self.grades[0], f"{100:064x}\tclear", *self.grades[2:-1],
                                f"{223:064x}\talarm"])
        self.originals[2] = sha256(self.first.read_bytes()).hexdigest()
        self.resolve("unknown grade")

    def test_invalid_decisions_cannot_pass_even_when_both_readers_agree(self):
        self.resolution_files()
        for path in (self.third, self.fourth):
            self.write(path, [self.grades[0], f"{100:064x}\talarm", self.decisions[1]])
        self.resolve("unknown grade")

    def test_decisions_cannot_reuse_an_original_sheet(self):
        self.resolution_files()
        self.third = self.first
        self.resolve("different files")

    def test_resolution_requires_a_disagreement(self):
        self.resolution_files()
        for path in (self.first, self.second):
            self.write(path, self.grades)
        for path in (self.third, self.fourth):
            self.write(path, [self.grades[0]])
        self.originals[2] = self.originals[4] = sha256(self.first.read_bytes()).hexdigest()
        self.resolve("no disputed threads")

    def test_a_grade_digest_failure_identifies_the_sheet(self):
        self.resolution_files()
        self.originals[4] = "0" * 64
        self.resolve("grader `B` digest differs (score-digest)")

    def test_limit_each_grade_file_to_eight_kibibytes(self):
        self.resolution_files()
        for path in (self.first, self.second, self.third, self.fourth):
            data = path.read_bytes()
            path.write_bytes(b"x" * 8193)
            self.resolve("score-size")
            path.write_bytes(data)

    def test_an_assignment_at_the_limit_still_reaches_the_digest_check(self):
        self.assignment.write_bytes(b"x" * 8192)
        self.invoke("digest")
        self.assignment.write_bytes(b"x" * 8193)
        self.invoke("score-size")

    def test_reject_a_pipe_without_waiting_for_a_writer(self):
        if hasattr(os, "mkfifo"):
            self.second = self.first.with_name("private-pipe")
            os.mkfifo(self.second)
        else:
            self.second = Path(os.devnull)
        self.invoke("score-file")

    def test_assignment_digest_is_mandatory_for_direct_callers(self):
        with self.assertRaisesRegex(ValueError, "score-digest"):
            score_reviews.score_blind(None, self.assignment, self.first, self.second)

    def test_decisions_always_require_both_grade_digests(self):
        self.resolution_files()
        for missing in ("digest_a", "digest_b"):
            digests = {"digest_a": self.originals[2], "digest_b": self.originals[4]}
            digests[missing] = None
            with self.subTest(missing=missing), self.assertRaisesRegex(ValueError, "score-digest"):
                evidence = score_reviews.Resolution(third=self.third, fourth=self.fourth, **digests)
                score_reviews.score_blind(*self.originals[:2], self.first, self.second,
                                          resolution=evidence)

    def test_limit_combined_grades_before_parsing(self):
        self.first.write_bytes(b"x" * 8193)
        with self.assertRaisesRegex(ValueError, "score-size"):
            score_reviews.main([str(self.first)])

    def test_cli_rejects_an_agreed_grade_on_both_decision_sheets(self):
        self.resolution_files()
        for path in (self.third, self.fourth):
            self.write(path, [self.grades[0], *self.decisions, f"{101:064x}\thit"])
        self.resolve("score-coverage")


class DecisionTest(unittest.TestCase):
    def test_each_reader_must_cover_only_the_disputed_threads(self):
        kinds = {"one": "fault", "two": "clean"}
        originals = ({"one": "hit", "two": "clear"}, {"one": "miss", "two": "clear"})
        for invalid in ({}, {"one": "hit", "two": "clear"}):
            for readers in [(invalid, {"one": "hit"}), ({"one": "hit"}, invalid)]:
                with self.subTest(readers=readers):
                    with self.assertRaisesRegex(ValueError, "disputed threads .*score-coverage"):
                        score_reviews.apply_decisions(kinds, originals, readers)
