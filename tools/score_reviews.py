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


def read_sheets(files):
    """Check each identity and digest on the same open file used for grading."""
    sheets = []
    identities = set()
    for label, path, digest in files:
        with open(path, "rb") as stream:
            info = os.fstat(stream.fileno())
            identity = (info.st_dev, info.st_ino)
            if identity in identities:
                raise ValueError("use different files for all graders")
            identities.add(identity)
            data = stream.read()
        if digest is not None and sha256(data).hexdigest() != digest:
            raise ValueError(f"{label} digest differs from the saved value. Check the original file.")
        sheets.append(read_grades(StringIO(data.decode("utf-8"), newline=None), label))
    return sheets


def apply_decisions(kinds, originals, decisions):
    """Only a disagreement between valid grades can go to two more readers."""
    first, second = originals
    for thread, kind in kinds.items():
        if not {first[thread], second[thread]} <= GRADES.get(kind, set()):
            raise ValueError("unknown grade. Check the original grades and case types.")
    disputed = {thread for thread in kinds if first[thread] != second[thread]}
    if not disputed:
        raise ValueError("no disputed threads. Use --blind.")
    for sheet in decisions:
        if sheet.keys() != disputed:
            raise ValueError("supply exactly the disputed threads in each decision file")
    return [{**original, **sheet} for original, sheet in zip(originals, decisions)]


def score_blind(digest, assignment, first, second, *, resolution=None):
    """Join independently ordered grades using the original assignment bytes."""
    data = Path(assignment).read_bytes()
    if sha256(data).hexdigest() != digest:
        raise ValueError("assignment digest differs from the saved value")
    files = [("grader A", first, None), ("grader B", second, None)]
    if resolution is not None:
        digest_a, digest_b, third, fourth = resolution
        files = [("grader A", first, digest_a), ("grader B", second, digest_b),
                 ("grader C", third, None), ("grader D", fourth, None)]
    grades_a, grades_b, *decisions = read_sheets(files)
    source = StringIO(data.decode("utf-8"), newline=None)
    assignments = list(read_table(source, "assignments", ASSIGNMENTS))
    kinds = {}
    for number, (_, kind, reviewer, comparison) in enumerate(assignments, 2):
        for thread in (reviewer, comparison):
            if thread not in grades_a or thread not in grades_b:
                raise ValueError(f"assignment line {number} has a missing grade")
            kinds[thread] = kind
    if decisions:
        grades_a, grades_b = apply_decisions(kinds, (grades_a, grades_b), decisions)
    result = score_rows(
        (case, kind, reviewer, grades_a[reviewer], grades_b[reviewer],
         comparison, grades_a[comparison], grades_b[comparison])
        for case, kind, reviewer, comparison in assignments
    )
    if kinds.keys() != grades_a.keys() or kinds.keys() != grades_b.keys():
        raise ValueError("extra thread in the grades")
    return result


def main(args):
    if len(args) == 9 and args[0] == "--resolved":
        _, digest, assignment, digest_a, first, digest_b, second, third, fourth = args
        return score_blind(digest, assignment, first, second,
                           resolution=(digest_a, digest_b, third, fourth))
    if len(args) == 5 and args[0] == "--blind":
        return score_blind(*args[1:])
    if len(args) == 1 and args[0] not in ("--blind", "--resolved"):
        with open(args[0], encoding="utf-8") as source:
            return score(source)
    sys.exit("Usage: python3 tools/score_reviews.py GRADES.tsv\n"
             "   or: python3 tools/score_reviews.py --blind SHA256 ASSIGNMENTS.tsv A.tsv B.tsv\n"
             "   or: python3 tools/score_reviews.py --resolved SHA256 ASSIGNMENTS.tsv "
             "SHA_A A.tsv SHA_B B.tsv C.tsv D.tsv")


if __name__ == "__main__":
    try:
        print(main(sys.argv[1:]))
    except OSError as error:
        sys.exit(f"Cannot read the trial files. {error.strerror}")
    except ValueError as error:
        sys.exit(f"Cannot score the trial. {error}")
