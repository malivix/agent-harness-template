"""Find review candidates in selected project documents. Print positions only."""

import argparse
import hashlib
import os
import re
import stat
from contextlib import ExitStack
from datetime import date


def prose(data):
    """Mask examples without moving the remaining lines."""
    fence = None
    text = data.decode("utf-8-sig").replace("\r\n", "\n")
    if "\r" in text:
        raise ValueError("use LF or CRLF line endings")
    for line in text.removesuffix("\n").split("\n"):
        mark = re.match(r"^ {0,3}(`{3,}|~{3,})", line)
        if fence:
            if mark and mark[1].startswith(fence) and not line[mark.end() :].strip():
                fence = None
        elif mark:
            fence = mark[1]
        elif not re.match(r"^(    | {0,3}\t)", line):
            yield line
            continue
        yield ""
    if fence:
        raise ValueError("unclosed example")


def paragraphs(lines):
    """Ignore headings. Keep exact line breaks inside a paragraph."""
    start = None
    for i, line in enumerate(lines):
        if line.strip() and not re.match(r"^#{1,6}(?:[ \t]|$)", line):
            if start is None:
                start = i
        elif start is not None:
            yield start, i
            start = None
    if start is not None:
        yield start, len(lines)


def parse_date(value):
    try:
        day = date.fromisoformat(value)
        if day.isoformat() == value:
            return day
    except ValueError:
        pass
    raise ValueError("invalid date, use YYYY-MM-DD")


class Report:
    """Count all candidates, including rows beyond the display limit."""

    def __init__(self, label):
        self.label = label
        self.count = 0
        self.rows = []

    def add(self, row):
        self.count += 1
        if self.count <= 4:
            self.rows.append(row)

    def show(self):
        omitted = self.count - len(self.rows)
        print(self.count, self.label, f"({omitted} omitted)")
        for row in self.rows:
            print(row)


def scope(parents):
    return ",".join(span for _, span in parents) or "-"


def review(number, lines, day, seen, due, repeats):
    for start, end, parents in sections(lines):
        context = scope((*parents, (None, f"{start + 1}-{end}")))
        if start == 0 or lines[start].startswith("# "):
            for i in range(start, end):
                if (
                    lines[i].startswith("Recheck:")
                    and parse_date(lines[i][8:].strip()) <= day
                ):
                    due.add(f"due {number}:{i + 1} scope {context}")
        for first, last in paragraphs(lines[start:end]):
            block = "\n".join(lines[start + first : start + last])
            key = hashlib.sha256(block.encode()).digest()
            here = f"{number}:{start + first + 1}-{start + last}"
            if key in seen:
                earlier, original = seen[key]
                repeats.add(f"repeat {earlier} {here} scope {original} / {context}")
            else:
                seen[key] = here, context


HEADING = re.compile(r"^(#{1,6})(?:[ \t]|$)")


def section_end(lines, start, end):
    """Include child sections even if only the introduction matched."""
    heading = HEADING.match(lines[start])
    if not heading:
        return end
    for i in range(end, len(lines)):
        following = HEADING.match(lines[i])
        if following and len(following[1]) <= len(heading[1]):
            return i
    return len(lines)


def sections(lines):
    """Yield the direct text span and parent introductions for each heading."""
    parents = []
    level = start = 0
    for end, line in enumerate(lines, 1):
        heading = HEADING.match(line)
        if heading:
            if end > start + 1:
                yield start, end - 1, tuple(parents)
                parents.append((level, f"{start + 1}-{end - 1}"))
            level, start = len(heading[1]), end - 1
            while parents and parents[-1][0] >= level:
                parents.pop()
    if start < len(lines):
        yield start, len(lines), tuple(parents)


def locate(number, lines, terms, anchor):
    for start, end, parents in sections(lines):
        if anchor:
            if not HEADING.match(lines[start]):
                continue
            title = lines[start].lstrip("#").strip().lower()
            key = re.sub(r"[^a-z0-9 _-]", "", title).replace(" ", "-")
            if key != anchor:
                continue
        else:
            body = "\n".join(lines[start:end]).casefold()
            if not all(term.casefold() in body for term in terms):
                continue
        last = section_end(lines, start, end)
        yield f"read {number}:{start + 1}-{last} scope {scope(parents)}"


def read_document(name):
    """Walk from the checkout without following links or waiting on pipes."""
    parts = name.split("/")
    if (
        len(parts) < 2
        or parts[0] != "docs"
        or not name.endswith(".md")
        or any(not part or part.startswith(".") for part in parts)
    ):
        raise ValueError("invalid document path")
    with ExitStack() as stack:
        parent = None
        for part in parts[:-1]:
            parent = os.open(
                part, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=parent
            )
            stack.callback(os.close, parent)
        fd = os.open(
            parts[-1], os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=parent
        )
        stack.callback(os.close, fd)
        info = os.fstat(fd)
        if not stat.S_ISREG(info.st_mode):
            raise ValueError("expected a regular file")
        with open(fd, "rb", closefd=False) as source:
            data = source.read(1048577)
        if len(data) > 1048576 or b"\0" in data:
            raise ValueError("binary or oversized file")
        return (info.st_dev, info.st_ino), data


def scan(files, visit=None):
    seen = set()
    digest = hashlib.sha256()
    for number, name in enumerate(files, 1):
        identity, data = read_document(name)
        if identity in seen:
            raise ValueError("repeated file")
        seen.add(identity)
        for value in (os.fsencode(name), data):
            digest.update(len(value).to_bytes(8, "big"))
            digest.update(value)
        if visit:
            visit(number, list(prose(data)))
    return digest.hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument(
        "--find", action="append", help="match every phrase in one section"
    )
    mode.add_argument("--anchor", help="find a simple heading key without the #")
    mode.add_argument("--as-of", help="find repeats and dates due by YYYY-MM-DD")
    parser.add_argument("--expect", help="require the previous snapshot")
    parser.add_argument("files", nargs="+")
    args = parser.parse_args()
    if not hasattr(os, "O_NOFOLLOW") or os.open not in os.supports_dir_fd:
        parser.error("unsupported file access\nhelp: read the sources directly")
    if args.anchor is not None and not re.fullmatch(r"[a-z0-9_-]+", args.anchor):
        parser.error(
            "invalid anchor\nhelp: use a simple heading key or search with --find"
        )
    if len(args.files) > 16 or not all(term.strip() for term in args.find or []):
        parser.error(
            "invalid request\nhelp: use up to 16 documents and nonempty search terms"
        )

    matches, due, repeats = Report("matches"), Report("due"), Report("repeats")
    seen = {}

    def visit(number, lines):
        if args.find or args.anchor:
            for row in locate(number, lines, args.find, args.anchor):
                matches.add(row)
        else:
            review(number, lines, day, seen, due, repeats)

    try:
        day = parse_date(args.as_of) if args.as_of is not None else None
        snapshot = scan(args.files, visit)
        if (args.expect is not None and snapshot != args.expect) or scan(
            args.files
        ) != snapshot:
            parser.error(
                "sources changed\nhelp: reopen the original files and repeat the review"
            )
    except (OSError, ValueError) as error:
        cause = getattr(error, "strerror", None) or error
        parser.error(
            f"{cause}\nhelp: check distinct UTF-8 files under docs/ up to 1 MiB each"
        )
    print("snapshot", snapshot)
    for result in [matches] if args.find or args.anchor else [due, repeats]:
        result.show()


if __name__ == "__main__":
    main()
