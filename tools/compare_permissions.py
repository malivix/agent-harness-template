"""Compare project Claude settings before and after a disposable installation."""

import argparse
import json
import os
import sys
from collections import Counter
from pathlib import Path

if __package__:
    from .check_existing import REPORT_LIMIT, TrialError, read_file
    from .report_gate import reject_constant, unique_fields
else:
    from check_existing import REPORT_LIMIT, TrialError, read_file
    from report_gate import reject_constant, unique_fields

RULES = ("ask", "deny", "allow")
FILE = "settings.json"


def read_settings(project):
    directory = os.open(project / ".claude", os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        identity = os.stat(FILE, dir_fd=directory, follow_symlinks=False)
        data = read_file(directory, FILE)
        current = os.stat(FILE, dir_fd=directory, follow_symlinks=False)
        if (data is None or not os.path.samestat(identity, current)
                or identity.st_ctime_ns != current.st_ctime_ns or identity.st_size != len(data)):
            raise OSError
        return identity, data
    finally:
        os.close(directory)


def keep_number(text):
    """Preserve exact JSON number text. Python equates true and 1 and rounds long decimals."""
    return (text,)


def parse_settings(data):
    settings = json.loads(
        data.decode("utf-8-sig"), object_pairs_hook=unique_fields,
        parse_constant=reject_constant, parse_int=keep_number, parse_float=keep_number,
    )
    if not isinstance(settings, dict) or not isinstance(settings.get("permissions", {}), dict):
        raise TypeError
    for name in RULES:
        rules = settings.get("permissions", {}).get(name, [])
        if not isinstance(rules, list) or not all(isinstance(rule, str) and rule.strip() for rule in rules):
            raise ValueError
    return settings


def pair_rules(source, target):
    """Match repeated entries in order. Retain the original one-based positions."""
    available = Counter(target)
    retained = []
    unmatched = []
    for index, rule in enumerate(source, 1):
        if available[rule]:
            available[rule] -= 1
            retained.append((index, rule))
        else:
            unmatched.append(index)
    return retained, unmatched


def report_positions(label, indices):
    count = 0
    positions = []
    for index in indices:
        count += 1
        if count <= REPORT_LIMIT:
            positions.append(str(index))
    if count:
        yield f"{label} {count} at {', '.join(positions)}"


def overlaps(permissions):
    return set(permissions.get("ask", [])) & set(permissions.get("deny", []))


def compare_rules(name, before, after):
    if (name in before) != (name in after):
        yield f"{name} list {'removed' if name in before else 'added'}"
    old = before.get(name, [])
    new = after.get(name, [])
    if old == new:
        return
    original, removed = pair_rules(old, new)
    candidate, added = pair_rules(new, old)
    yield from report_positions(f"{name} removed", removed)
    yield from report_positions(f"{name} added", added)
    pairs = zip(original, candidate, strict=True)
    moved = (index for (_, prior), (index, current) in pairs if prior != current)
    yield from report_positions(f"{name} order changed", moved)


def exclude(mapping, names):
    return {key: value for key, value in mapping.items() if key not in names}


def compare(before, after):
    old = before.get("permissions", {})
    new = after.get("permissions", {})
    for name in RULES:
        yield from compare_rules(name, old, new)
    added = overlaps(new) - overlaps(old)
    yield from report_positions("new ask and deny overlap",
                                (i for i, rule in enumerate(new.get("ask", []), 1) if rule in added))
    if ("permissions" in before) != ("permissions" in after):
        yield "permissions block changed"
    if exclude(old, RULES) != exclude(new, RULES):
        yield "other permissions changed"
    if ("hooks" in before) != ("hooks" in after) or before.get("hooks") != after.get("hooks"):
        yield "hooks changed"
    if exclude(before, ("permissions", "hooks")) != exclude(after, ("permissions", "hooks")):
        yield "other settings changed"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("original", type=Path, help="unchanged project root")
    parser.add_argument("candidate", type=Path, help="separate trial project root")
    arguments = parser.parse_args()
    try:
        first, original = read_settings(arguments.original)
        second, candidate = read_settings(arguments.candidate)
        if os.path.samestat(first, second):
            raise TrialError("same", "same settings file", "use separate project copies")
        changes = list(compare(parse_settings(original), parse_settings(candidate)))
    except TrialError as error:
        print(error, file=sys.stderr)
        return 2
    except (OSError, NotImplementedError, AttributeError):
        print("cannot read both settings files (settings-read)\n"
              "help: use regular `.claude/settings.json` files on POSIX without links", file=sys.stderr)
        return 2
    except (TypeError, ValueError, RecursionError):
        print("invalid project settings (settings-json)\n"
              "help: check UTF-8 JSON, repeated keys and permission lists", file=sys.stderr)
        return 2
    if not changes:
        print("project settings match")
        return 0
    print(*changes, sep="\n")
    print("inspect changes privately before adoption")
    return 1


if __name__ == "__main__":
    sys.exit(main())
