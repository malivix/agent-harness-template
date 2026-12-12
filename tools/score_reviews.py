"""Count paired judgments for the 16 known defects and eight clean controls."""

from collections import Counter
import re
import sys


HEADER = ("case\tkind\treviewer_thread\treviewer_a\treviewer_b\t"
          "comparison_thread\tcomparison_a\tcomparison_b")
GRADES = {"fault": {"hit", "cause", "miss"}, "clean": {"alarm", "clear"}}


def register_unique_digest(digest, seen, label, number):
    if not re.fullmatch("[0-9a-f]{64}", digest) or digest in seen:
        raise ValueError(f"line {number} has an invalid or repeated {label} digest")
    seen.add(digest)


def score(lines):
    """Require a complete pair per case and two matching grades per response."""
    records = iter(lines)
    if next(records, "").rstrip("\r\n") != HEADER:
        raise ValueError("use the eight trial columns in the documented order")
    seen = set()
    hits, alarms = Counter(), Counter()
    for number, line in enumerate(records, 2):
        fields = line.rstrip("\r\n").split("\t")
        if len(fields) != 8:
            raise ValueError(f"line {number} must have eight fields")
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
        f"reviewer: {hits[True, True] + hits[True, False]}/16 hits, "
        f"{alarms[True, True] + alarms[True, False]}/8 alarms",
        f"comparison: {hits[True, True] + hits[False, True]}/16 hits, "
        f"{alarms[True, True] + alarms[False, True]}/8 alarms",
        paired("hits", hits),
        paired("alarms", alarms),
    ))


def paired(label, counts):
    return (f"{label}: both {counts[True, True]}, reviewer only {counts[True, False]}, "
            f"comparison only {counts[False, True]}, neither {counts[False, False]}")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("Usage: python3 tools/score_reviews.py GRADES.tsv")
    try:
        with open(sys.argv[1], encoding="utf-8") as source:
            print(score(source))
    except (OSError, ValueError) as error:
        sys.exit(f"Cannot score the trial. {error}")
