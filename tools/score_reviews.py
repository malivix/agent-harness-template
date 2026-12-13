"""Count paired judgments for the 16 known defects and eight clean controls."""

import os
import re
import sys
from collections import Counter
from hashlib import sha256
from io import StringIO
from pathlib import Path

HEADER = ("case\tkind\treviewer_thread\treviewer_a\treviewer_b\t"
          "comparison_thread\tcomparison_a\tcomparison_b")
GRADES = {"fault": {"hit", "cause", "miss"}, "clean": {"alarm", "clear"}}
ASSIGNMENTS = "case\tkind\treviewer_thread\tcomparison_thread"


def register_unique_digest(digest, seen, label, number):
    if not re.fullmatch("[0-9a-f]{64}", digest) or digest in seen:
        raise ValueError(f"line {number} has an invalid or repeated {label} digest")
    seen.add(digest)


def read_table(lines, label, header):
    source = iter(lines)
    if next(source, "").rstrip("\r\n") != header:
        raise ValueError(f"{label}: use the documented columns")
    width = len(header.split("\t"))
    for number, line in enumerate(source, 2):
        fields = line.rstrip("\r\n").split("\t")
        if len(fields) != width:
            raise ValueError(f"{label}: line {number} must have {width} fields")
        yield fields


def score(lines):
    """Read the combined table used in the original trial."""
    return score_rows(read_table(lines, "grades", HEADER))


def score_rows(rows):
    """Require a complete pair per case and two matching grades per response."""
    seen = set()
    hits, alarms = Counter(), Counter()
    for number, fields in enumerate(rows, 2):
        (case, kind, reviewer_thread, review_a, review_b,
         comparison_thread, other_a, other_b) = fields
        register_unique_digest(case, seen, "case", number)
        register_unique_digest(reviewer_thread, seen, "thread", number)
        register_unique_digest(comparison_thread, seen, "thread", number)
        if (review_a != review_b or other_a != other_b
                or not {review_a, other_a} <= GRADES.get(kind, set())):
            raise ValueError(f"line {number} has inconsistent or unknown grades")
        if kind == "fault":
            hits[review_a == "hit", other_a == "hit"] += 1
        else:
            alarms[review_a == "alarm", other_a == "alarm"] += 1
    if sum(hits.values()) != 16 or sum(alarms.values()) != 8:
        raise ValueError("supply 16 fault pairs and eight clean pairs")

    return "\n".join((
        (f"reviewer: {hits[True, True] + hits[True, False]}/16 hits, "
         f"{alarms[True, True] + alarms[True, False]}/8 alarms"),
        (f"comparison: {hits[True, True] + hits[False, True]}/16 hits, "
         f"{alarms[True, True] + alarms[False, True]}/8 alarms"),
        paired("hits", hits),
        paired("alarms", alarms),
    ))


def paired(label, counts):
    return (f"{label}: both {counts[True, True]}, reviewer only {counts[True, False]}, "
            f"comparison only {counts[False, True]}, neither {counts[False, False]}")


def read_grades(source, label):
    grades = {}
    for thread, grade in read_table(source, label, "thread\tgrade"):
        if thread in grades:
            raise ValueError(f"{label}: repeated thread")
        grades[thread] = grade
    return grades


def score_blind(digest, assignment, first, second):
    """Join independently ordered grades using the original assignment bytes."""
    data = Path(assignment).read_bytes()
    if sha256(data).hexdigest() != digest:
        raise ValueError("assignment digest differs from the saved value")
    with open(first, encoding="utf-8") as a, open(second, encoding="utf-8") as b:
        if os.path.samestat(os.fstat(a.fileno()), os.fstat(b.fileno())):
            raise ValueError("use different files for the two graders")
        grades_a = read_grades(a, "grader A")
        grades_b = read_grades(b, "grader B")

    source = StringIO(data.decode("utf-8"), newline=None)
    rows = []
    assigned = set()
    for number, (case, kind, reviewer, comparison) in enumerate(
            read_table(source, "assignments", ASSIGNMENTS), 2):
        for thread in (reviewer, comparison):
            if thread not in grades_a or thread not in grades_b:
                raise ValueError(f"assignment line {number} has a missing grade")
            assigned.add(thread)
        rows.append((case, kind, reviewer, grades_a[reviewer], grades_b[reviewer],
                     comparison, grades_a[comparison], grades_b[comparison]))
    result = score_rows(rows)
    if assigned != grades_a.keys() or assigned != grades_b.keys():
        raise ValueError("extra thread in the grades")
    return result


def main(args):
    if len(args) == 5 and args[0] == "--blind":
        return score_blind(*args[1:])
    if len(args) == 1 and args[0] != "--blind":
        with open(args[0], encoding="utf-8") as source:
            return score(source)
    sys.exit("Usage: python3 tools/score_reviews.py GRADES.tsv\n"
             "   or: python3 tools/score_reviews.py --blind SHA256 ASSIGNMENTS.tsv A.tsv B.tsv")


if __name__ == "__main__":
    try:
        print(main(sys.argv[1:]))
    except OSError as error:
        sys.exit(f"Cannot read the trial files. {error.strerror}")
    except ValueError as error:
        sys.exit(f"Cannot score the trial. {error}")
