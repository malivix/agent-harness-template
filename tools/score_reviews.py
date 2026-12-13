"""Count paired judgments for the 16 known defects and eight clean controls."""

import os
import re
import stat
import sys
from collections import Counter
from hashlib import sha256
from io import StringIO
from typing import NamedTuple, Optional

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


# Even 24 combined rows with three digests, four grades and CRLF fit in 6 KiB.
TRIAL_BYTES = 8 * 1024


class TrialFile(NamedTuple):
    label: str
    path: str
    digest: Optional[str] = None


class Resolution(NamedTuple):
    """The recorded original grade digests and both independent decision files."""
    digest_a: str
    digest_b: str
    third: str
    fourth: str


class TrialError(ValueError):
    def __init__(self, code, problem, remedy):
        super().__init__(f"{problem} (score-{code})\nhelp: {remedy}")


def open_input(path, flags):
    return os.open(path, flags | getattr(os, "O_NONBLOCK", 0))


def read_input(file, identities):
    """Check identity, size and digest on the same bytes used for scoring."""
    with open(file.path, "rb", opener=open_input) as stream:
        info = os.fstat(stream.fileno())
        if not stat.S_ISREG(info.st_mode):
            raise TrialError("file", f"invalid {file.label} input", "supply a regular file")
        identity = (info.st_dev, info.st_ino)
        if identity in identities:
            raise TrialError("shared", "repeated input file", "use different files for all graders")
        identities.add(identity)
        data = stream.read(TRIAL_BYTES + 1)
    if len(data) > TRIAL_BYTES:
        raise TrialError("size", f"{file.label} exceeds `{TRIAL_BYTES}` bytes",
                         "supply only the rows for one trial")
    if file.digest is not None and sha256(data).hexdigest() != file.digest:
        raise TrialError("digest", f"{file.label} digest differs", "check the original file and recorded digest")
    return StringIO(data.decode("utf-8"), newline=None)


def apply_decisions(kinds, originals, decisions):
    """Only a disagreement between valid grades can go to two more readers."""
    first, second = originals
    for thread, kind in kinds.items():
        if not {first[thread], second[thread]} <= GRADES.get(kind, set()):
            raise TrialError("grade", "unknown grade", "check the original grades and case types")
    disputed = {thread for thread in kinds if first[thread] != second[thread]}
    if not disputed:
        raise TrialError("agreement", "no disputed threads", "use `--blind`")
    for sheet in decisions:
        if sheet.keys() != disputed:
            raise TrialError("coverage", "decision rows differ from disputed threads",
                             "supply one row per disputed thread in each decision file")
    return [{**original, **sheet} for original, sheet in zip(originals, decisions)]


def score_blind(digest, assignment, first, second, *, resolution=None):
    """Join independently ordered grades using the original assignment bytes."""
    digest_a = resolution.digest_a if resolution is not None else None
    digest_b = resolution.digest_b if resolution is not None else None
    if digest is None or (resolution is not None and (digest_a is None or digest_b is None)):
        raise TrialError("digest", "missing original digest", "supply the recorded digests for this mode")
    identities = set()
    source = read_input(TrialFile("assignment", assignment, digest), identities)
    files = [TrialFile("grader `A`", first, digest_a), TrialFile("grader `B`", second, digest_b)]
    if resolution is not None:
        files.extend([TrialFile("grader `C`", resolution.third), TrialFile("grader `D`", resolution.fourth)])
    grades_a, grades_b, *readers = [
        read_grades(read_input(file, identities), file.label) for file in files
    ]
    assignments = list(read_table(source, "assignments", ASSIGNMENTS))
    kinds = {}
    for number, (_, kind, reviewer, comparison) in enumerate(assignments, 2):
        for thread in (reviewer, comparison):
            if thread not in grades_a or thread not in grades_b:
                raise ValueError(f"assignment line {number} has a missing grade")
            kinds[thread] = kind
    if resolution is not None:
        grades_a, grades_b = apply_decisions(kinds, (grades_a, grades_b), readers)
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
                           resolution=Resolution(digest_a=digest_a, digest_b=digest_b, third=third, fourth=fourth))
    if len(args) == 5 and args[0] == "--blind":
        return score_blind(*args[1:])
    if len(args) == 1 and args[0] not in ("--blind", "--resolved"):
        return score(read_input(TrialFile("grades", args[0]), set()))
    sys.exit("Usage: python3 tools/score_reviews.py GRADES.tsv\n"
             "   or: python3 tools/score_reviews.py --blind SHA256 ASSIGNMENTS.tsv A.tsv B.tsv\n"
             "   or: python3 tools/score_reviews.py --resolved SHA256 ASSIGNMENTS.tsv "
             "SHA_A A.tsv SHA_B B.tsv C.tsv D.tsv")


if __name__ == "__main__":
    try:
        print(main(sys.argv[1:]))
    except TrialError as error:
        sys.exit(str(error))
    except OSError as error:
        sys.exit(f"Cannot read the trial files. {error.strerror}")
    except ValueError as error:
        sys.exit(f"Cannot score the trial. {error}")
