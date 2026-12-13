"""Compare rules, tables, authority, decisions and inline code in two docs/standards folders.

Use this optional check during a rewrite. A difference needs review.
The tool recognizes the template's Markdown format. Review the meaning separately.
"""

import argparse
import os
import re
import stat
from collections import Counter, defaultdict
from hashlib import sha256
from itertools import islice
from pathlib import Path

ID = r"[A-Z]+-[0-9]+(?:\.[A-Za-z0-9_-]+)*"
RULE = re.compile(rf"^### ({ID})(?=\b|\s|$)")
ROW = re.compile(rf"^\|\s*({ID}|T[0-9]+)(?=\b|\s|\||$)")
LABEL = re.compile(r"\*\*(?:Proposed|Decided|Retired|unverified)\*\*")
DIVIDER = re.compile(r"^\|(?:\s*:?-+:?\s*\|)+\s*$")
FENCE = re.compile(r"^ {0,3}(`{3,}|~{3,})")
AUTHORITY_HEADINGS = {"# Agent conduct", "## Autonomy tiers", "## Source order"}
HEADING = re.compile(r"^ {0,3}(#{1,6})(?:[ \t]+|$)")
SECTION = re.compile(r"^ {0,3}(#{1,2})(?:[ \t]+(.*)|$)")
LIST_MARKER = re.compile(r"^[ \t]*(?:[-*+]|[0-9]+[.)])\s")


def mask_examples(lines):
    """Replace fenced examples with blank lines. Preserve positions and table breaks."""
    fence = None
    for line in lines:
        if fence:
            if re.fullmatch(rf" {{0,3}}{fence}{fence[0]}*[ \t]*", line):
                fence = None
            yield ""
        elif opening := FENCE.match(line):
            fence = opening[1]
            yield ""
        else:
            yield line


# The template reserves these sections for references. A copied table can
# still have the original measure columns after a local retirement.
REFERENCE = re.compile(
    r"^#{1,6}\s+(?:[0-9.]+\s+)?(?:not in the template|retired(?: ids)?|"
    r"(?:rows|rules) in language packs|pack assignments|exclusions|proposed row changes)$",
    re.IGNORECASE,
)


RETIRED = re.compile(r"^Status:\s*(?:\*\*Retired\*\*|Retired)(?=$|[., \t])", re.IGNORECASE)


class Section:
    """A heading occurrence. Two headings can have the same title."""

    def __init__(self, heading="", parent=None):
        self.headings = (*parent.headings, heading) if parent else ()
        title = re.sub(r"[ \t]+#+[ \t]*$", "", heading.strip())
        self.title = " ".join(title.split())
        self.is_reference = bool(REFERENCE.fullmatch(self.title) or (parent and parent.is_reference))
        self.retirements = parent.retirements if parent else ()
        self.notes = []

    def add_note(self, number, line):
        is_new_block = not self.notes or self.notes[-1][0] != number - 1
        self.notes.append((number, line, is_new_block))

    def defines_measure(self, key, row, header):
        # The first table directly under the core catalogue lists retirements.
        cell = row.split("|", 2)[1].strip()
        return (
            not self.is_reference
            and self.title != "## 3. Catalogue"
            and cell in (key, f"{key} (**Proposed**)")
            and is_measure(row, header)
        )


def index_sections(text):
    """Keep local notes and retirements with the rows under each heading."""
    current = Section()
    ancestors = {0: current}
    sections = {}
    for number, line in enumerate(mask_examples(text.splitlines()), 1):
        heading = HEADING.match(line)
        if heading:
            depth = len(heading[1])
            ancestors = {level: item for level, item in ancestors.items() if level < depth}
            current = Section(line.rstrip(), ancestors[max(ancestors)])
            ancestors[depth] = current
        sections[number] = current
        if RETIRED.match(line):
            current.is_reference = True
            current.retirements += (number,)
        if heading or not line.strip():
            continue
        if not line.startswith(("|", "Status:", "Owner:", "Date:")):
            current.add_note(number, line)
    return sections


def find_measure_notes(sections, records):
    """Match notes to the measures in the same occurrence of the heading."""
    groups = defaultdict(list)
    for key, line, headings, body in records:
        if body.startswith("|") and is_measure(body, headings[-1]):
            groups[sections[line]].append((headings, key, body))
    seen = Counter()
    for section, measures in groups.items():
        identity = (tuple(measures), section.is_reference)
        seen[identity] += 1
        if section.notes:
            lines = tuple((text, is_new_block) for _, text, is_new_block in section.notes)
            yield section.notes[0][0], (identity, seen[identity], lines)


def find_authority(text):
    """Keep ordered section fingerprints without retaining a second copy of the words."""
    digest = None
    start = occurrence = 0
    key = ""
    is_new_block = True
    seen = Counter()
    for number, line in enumerate(mask_examples(text.splitlines()), start=1):
        heading = SECTION.match(line)
        if heading:
            if digest is not None:
                yield start, (key, occurrence), digest.digest()
            title = re.sub(r"[ \t]+#+[ \t]*$", "", heading[2] or "").strip()
            key = f"{heading[1]} {title}"
            digest = None
            if key in AUTHORITY_HEADINGS:
                seen[key] += 1
                occurrence = seen[key]
                start = number
                digest = sha256()
        if digest is None:
            continue
        # A soft wrap separates words. A new list item or code indent can change
        # what the reader sees. The newline marker cannot occur within a line.
        if not line.strip():
            is_new_block = True
            continue
        has_code_indent = is_new_block and line.startswith(("    ", "\t"))
        is_new_block = bool(heading)
        if LIST_MARKER.match(line) or has_code_indent:
            digest.update(b"\n")
        else:
            line = line.lstrip()
        digest.update(line.rstrip().encode("utf-8") + b" ")
    if digest is not None:
        yield start, (key, occurrence), digest.digest()


def entries(text, sections=None):
    """Keep the text of each occurrence. One ID can have several rows."""
    rule = None
    section = ()
    header = ""
    if sections is None:
        sections = index_sections(text)
    lines = text.splitlines()
    for i, line in enumerate(mask_examples(lines)):
        if not line.startswith("|"):
            header = ""
        headings = sections[i + 1].headings
        heading = HEADING.match(line)
        if heading and len(heading[1]) <= 3:
            if rule:
                key, start = rule
                yield key, start + 1, section, "\n".join(lines[start:i]).rstrip()
            section = headings
            match = RULE.match(line)
            rule = (match[1], i) if match else None
        if line.startswith("Status:"):
            yield "status", i + 1, headings, line.rstrip()
        elif line.startswith("Owner:"):
            yield "owner", i + 1, headings, line.rstrip()
        elif not rule and not line.startswith("|") and LABEL.search(line):
            yield "label", i + 1, headings, line.rstrip()
        elif not rule and not line.startswith("|"):
            for literal in re.findall(r"(?<!`)`[^`]+`(?!`)", line):
                yield "literal", i + 1, headings, literal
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
            yield key, i + 1, (*headings, header), line.rstrip()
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


# Working set for identity checks. Larger folders use more batches.
BATCH_SIZE = 128


class ComparisonError(ValueError):
    """Report the cause and the recovery step for an invalid comparison."""

    def __init__(self, problem, code="comparison-input", help_text=None):
        remedy = help_text or "use independent copies of both standards folders without links"
        super().__init__(f"{problem} ({code})\nhelp: {remedy}")


def walk_files(path):
    """Stream regular files. Never omit links or unreadable directories silently."""
    info = path.lstat()
    if stat.S_ISLNK(info.st_mode):
        raise ComparisonError(f"symbolic link `{path}`")
    if stat.S_ISDIR(info.st_mode):
        with os.scandir(path) as folder:
            for entry in folder:
                yield from walk_files(Path(entry.path))
    elif stat.S_ISREG(info.st_mode):
        yield path, (info.st_dev, info.st_ino)
    elif path.match("*.md"):
        raise ComparisonError(f"expected a regular Markdown file at `{path}`")


def check_shared_files(source, other):
    """A rule can share its identity with any file, including an upgrade copy."""
    documents = ((identity, path) for path, identity in walk_files(source) if path.match("*.md"))
    while batch := dict(islice(documents, BATCH_SIZE)):
        for path, identity in walk_files(other):
            if identity in batch:
                raise ComparisonError(f"same file `{batch[identity]}` and `{path}`")


def validate_inputs(before, after):
    for root in (before, after):
        mode = root.lstat().st_mode
        if stat.S_ISLNK(mode):
            raise ComparisonError(f"symbolic link `{root}`")
        if not stat.S_ISDIR(mode):
            raise ComparisonError(f"expected a standards folder at `{root}`")
    if before.samefile(after):
        raise ComparisonError(f"same folder `{before}` and `{after}`")
    check_shared_files(before, after)
    check_shared_files(after, before)


def read(root, *, baseline=False):
    """Read the Markdown files in one tree."""
    records = defaultdict(list)
    counts = Counter()
    for path, _ in walk_files(root):
        if not path.match("*.md"):
            continue
        try:
            text = path.read_text(encoding="utf-8")
        except UnicodeDecodeError as error:
            raise ComparisonError(
                f"invalid UTF-8 in `{path}` at byte `{error.start}`",
                "comparison-text",
                "save the file as UTF-8",
            ) from error
        counts["word"] += len(text.split())
        relative = path.relative_to(root)
        for line, identity, fingerprint in find_authority(text):
            records[relative, "authority", identity].append((line, fingerprint))
            counts["authority section"] += 1
        sections = index_sections(text)
        items = list(entries(text, sections))
        for line, notes in find_measure_notes(sections, items):
            records[relative, "notes", ()].append((line, notes))
            counts["measure note group"] += 1
        for key, line, section, body in items:
            scope = sections[line]
            records[relative, key, ()].append((line, (section, body, scope.is_reference)))
            if body.startswith("|"):
                name = (
                    "measure row" if scope.defines_measure(key, body, section[-1]) else "reference row"
                )
            elif key == "status":
                name = "status declaration"
            elif key in ("owner", "literal", "label"):
                name = key
            else:
                name = "rule"
            counts[name] += 1
    if baseline and not counts["measure row"]:
        raise ComparisonError(
            f"invalid baseline `{root}`: No measure rows",
            "comparison-baseline",
            "select a docs/standards folder with measure definitions",
        )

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
        "authority section",
        "measure note group",
    )
    print(f"{root}  " + ", ".join(map(count, labels)))
    return records


def compare(before, after):
    """Match identical copies first, even if their line numbers changed."""
    for identity in sorted(before.keys() | after.keys()):
        path, key, _ = identity
        old = before.get(identity, [])
        new = list(after.get(identity, []))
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
        validate_inputs(args.before, args.after)
        changes = list(compare(read(args.before, baseline=True), read(args.after)))
    except ComparisonError as error:
        parser.error(str(error))
    except OSError as error:
        parser.error(
            f"cannot read `{error.filename}`: {error.strerror} (comparison-read)\n"
            "help: check the path and read permissions"
        )
    except RecursionError:
        parser.error(
            "folder depth exceeds the Python recursion limit (comparison-depth)\n"
            "help: use shallower standards folders"
        )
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
