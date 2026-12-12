"""Compare rules, measure rows and status declarations in two docs/standards folders.

Use this optional check during a rewrite. A difference needs review.
The tool recognizes the template's Markdown format. Review the meaning separately.
"""

import argparse
from collections import defaultdict
from pathlib import Path
import re

RULE = re.compile(r"^### ([A-Z]+-[0-9]+)\b")
ROW = re.compile(r"^\|\s*(QM-[0-9]+(?:\.[A-Za-z0-9_-]+)*)\b")
FENCE = re.compile(r"^ {0,3}(`{3,}|~{3,})")


def entries(text):
    """Keep the text of each occurrence. One ID can have several rows."""
    rule = fence = None
    section = ""
    headings = {}
    lines = text.splitlines()
    for i, line in enumerate(lines):
        if fence:
            if line.strip().startswith(fence) and not line.strip().strip(fence[0]):
                fence = None
            continue
        opening = FENCE.match(line)
        if opening:
            fence = opening[1]
            continue
        heading = re.match(r"^(#{1,6})\s", line)
        if heading:
            depth = len(heading[1])
            headings = {n: title for n, title in headings.items() if n < depth}
            headings[depth] = line.rstrip()
            if depth <= 3:
                if rule:
                    key, start = rule
                    yield key, start + 1, section, "\n".join(lines[start:i]).rstrip()
                section = line.rstrip()
                match = RULE.match(line)
                rule = (match[1], i) if match else None
        if line.startswith("Status:"):
            yield "status", i + 1, tuple(headings.values()), line.rstrip()
        row = ROW.match(line)
        if row:
            yield row[1], i + 1, section, line.rstrip()
    if rule:
        key, start = rule
        yield key, start + 1, section, "\n".join(lines[start:]).rstrip()


def read(root, *, baseline=False):
    """Inspect regular Markdown files. Skip links to other copies."""
    if not root.is_dir():
        raise ValueError(f"Cannot find the standards folder {root}.")
    records = defaultdict(list)
    words = rules = rows = statuses = 0
    for path in sorted(root.rglob("*.md")):
        if path.is_symlink() or not path.is_file():
            continue
        text = path.read_text(encoding="utf-8")
        words += len(text.split())
        for key, line, section, body in entries(text):
            records[path.relative_to(root), key].append((line, (section, body)))
            if key == "status":
                statuses += 1
            elif body.startswith("|"):
                rows += 1
            else:
                rules += 1
    if baseline and not rows:
        raise ValueError(f"No measure rows in {root}. Select a docs/standards folder.")

    def count(n, label):
        return f"{n} {label}" if n == 1 else f"{n} {label}s"

    print(f"{root}  {count(words, 'word')}, {count(rules, 'rule')}, "
          f"{count(rows, 'measure row')}, {count(statuses, 'status declaration')}")
    return records


def compare(before, after):
    """Match identical copies first, even if their line numbers changed."""
    for path, key in sorted(before.keys() | after.keys()):
        old = before.get((path, key), [])
        new = list(after.get((path, key), []))
        missing = []
        for line, body in old:
            match = next((i for i, item in enumerate(new) if item[1] == body), None)
            if match is None:
                missing.append(line)
            else:
                new.pop(match)
        shared = min(len(missing), len(new))
        for line, _ in new[:shared]:
            yield "changed", key, path, line
        for line in missing[shared:]:
            yield "removed", key, path, line
        for line, _ in new[shared:]:
            yield "added", key, path, line


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("--all", action="store_true", help="Show every difference.")
    args = parser.parse_args()
    try:
        changes = list(compare(read(args.before, baseline=True), read(args.after)))
    except (OSError, ValueError) as error:
        parser.error(str(error))
    for action, key, path, line in (changes if args.all else changes[:8]):
        print(f"{action} {key}  {path}:{line}")
    if not args.all and len(changes) > 8:
        print("Use --all to see the remaining differences.")
    print(", ".join(f"{sum(row[0] == action for row in changes)} {action}"
                    for action in ("removed", "changed", "added")))
    return int(bool(changes))


if __name__ == "__main__":
    raise SystemExit(main())
