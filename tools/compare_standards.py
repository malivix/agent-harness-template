"""Compare rules, tables, decisions and inline code in two docs/standards folders.

Use this optional check during a rewrite. A difference needs review.
The tool recognizes the template's Markdown format. Review the meaning separately.
"""

import argparse
import re
import stat
from collections import Counter, defaultdict
from pathlib import Path

ID = r"[A-Z]+-[0-9]+(?:\.[A-Za-z0-9_-]+)*"
RULE = re.compile(rf"^### ({ID})(?=\b|\s|$)")
ROW = re.compile(rf"^\|\s*({ID}|T[0-9]+)(?=\b|\s|\||$)")
LABEL = re.compile(r"\*\*(?:Proposed|Decided|Retired|unverified)\*\*")
DIVIDER = re.compile(r"^\|(?:\s*:?-+:?\s*\|)+\s*$")
FENCE = re.compile(r"^ {0,3}(`{3,}|~{3,})")


def entries(text):
    """Keep the text of each occurrence. One ID can have several rows."""
    rule = fence = None
    section = ()
    header = ""
    headings = {}
    lines = text.splitlines()
    for i, line in enumerate(lines):
        if not line.startswith("|"):
            header = ""
        if fence:
            if re.fullmatch(rf" {{0,3}}{fence}{fence[0]}*[ \t]*", line):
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
                section = tuple(headings.values())
                match = RULE.match(line)
                rule = (match[1], i) if match else None
        if line.startswith("Status:"):
            yield "status", i + 1, tuple(headings.values()), line.rstrip()
        elif line.startswith("Owner:"):
            yield "owner", i + 1, tuple(headings.values()), line.rstrip()
        elif not rule and not line.startswith("|") and LABEL.search(line):
            yield "label", i + 1, tuple(headings.values()), line.rstrip()
        elif not rule and not line.startswith("|"):
            for literal in re.findall(r"(?<!`)`[^`]+`(?!`)", line):
                yield "literal", i + 1, tuple(headings.values()), literal
        if not line.startswith("|"):
            continue
        # A heading alone cannot distinguish two tables in one section.
        if i + 1 < len(lines) and DIVIDER.fullmatch(lines[i + 1]):
            header = line.rstrip()
            continue
        if DIVIDER.fullmatch(line):
            continue
        row = ROW.match(line)
        if row or (header and not rule):
            key = row[1] if row else "table"
            yield key, i + 1, (*headings.values(), header), line.rstrip()
    if rule:
        key, start = rule
        yield key, start + 1, section, "\n".join(lines[start:]).rstrip()


def is_measure(row, header):
    """The template uses five fields for a plan and seven for a staged measure."""
    if not re.match(r"^\|\s*QM-[0-9]", row):
        return False
    fields = len(re.split(r"(?<!\\)\|", row.strip().strip("|")))
    if not header:
        return fields in (5, 7)
    columns = tuple(cell.strip() for cell in header.strip("|").split("|"))
    return len(columns) == fields and columns in (
        ("ID", "Measure", "Tool", "Step", "Gate trigger"),
        ("ID", "Measure", "Tool", "Tier", "Stage", "Threshold", "Step"),
    )


def documents(root):
    """Report links and directory errors instead of silently omitting records."""
    pending = [root]
    files = []
    while pending:
        path = pending.pop()
        info = path.lstat()
        if stat.S_ISLNK(info.st_mode):
            raise ValueError(f"symbolic link: {path}")
        if stat.S_ISDIR(info.st_mode):
            pending.extend(sorted(path.iterdir(), reverse=True))
        elif path == root:
            raise ValueError(f"expected a standards folder: {root}")
        elif path.match("*.md"):
            if not stat.S_ISREG(info.st_mode):
                raise ValueError(f"expected a regular Markdown file: {path}")
            files.append((path, (info.st_dev, info.st_ino)))
    return files


def independent_inputs(before, after):
    """An edit to a shared file can change both sides of the comparison."""
    first = documents(before)
    second = documents(after)
    if before.samefile(after):
        raise ValueError(f"same folder: {before} and {after}")
    originals = {identity: path for path, identity in first}
    for path, identity in second:
        if identity in originals:
            raise ValueError(f"same file: {originals[identity]} and {path}")
    return first, second


def read(root, files, *, baseline=False):
    """Read the Markdown files in one inventory."""
    records = defaultdict(list)
    counts = Counter()
    for path, _ in files:
        text = path.read_text(encoding="utf-8")
        counts["word"] += len(text.split())
        for key, line, section, body in entries(text):
            records[path.relative_to(root), key].append((line, (section, body)))
            if body.startswith("|"):
                name = (
                    "measure row" if is_measure(body, section[-1]) else "reference row"
                )
            elif key == "status":
                name = "status declaration"
            elif key in ("owner", "literal", "label"):
                name = key
            else:
                name = "rule"
            counts[name] += 1
    if baseline and not counts["measure row"]:
        raise ValueError(f"No measure rows in {root}. Select a docs/standards folder.")

    def count(label):
        n = counts[label]
        return f"{n} {label}" if n == 1 else f"{n} {label}s"

    labels = (
        "word",
        "rule",
        "measure row",
        "reference row",
        "status declaration",
        "owner",
        "label",
        "literal",
    )
    print(f"{root}  " + ", ".join(map(count, labels)))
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
        first, second = independent_inputs(args.before, args.after)
        before = read(args.before, first, baseline=True)
        changes = list(compare(before, read(args.after, second)))
    except (OSError, ValueError) as error:
        parser.error(f"{error}\nhelp: use independent copies of both standards folders")
    for action, key, path, line in changes if args.all else changes[:8]:
        print(f"{action} {key}  {path}:{line}")
    if not args.all and len(changes) > 8:
        print("Use --all to see the remaining differences.")
    print(
        ", ".join(
            f"{sum(row[0] == action for row in changes)} {action}"
            for action in ("removed", "changed", "added")
        )
    )
    return int(bool(changes))


if __name__ == "__main__":
    raise SystemExit(main())
