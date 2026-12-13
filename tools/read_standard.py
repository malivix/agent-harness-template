"""Find rule and measure excerpts in a project's local standards."""

import argparse
import os
import re
import sys
from pathlib import Path

from compare_standards import ID, entries, is_measure

SPAN = re.compile(r"([A-Z]+-)([0-9]+) to \1([0-9]+)")


# The template reserves these sections for references. A copied table can
# still have the original measure columns after a local retirement.
REFERENCE = re.compile(
    r"^#{1,6}\s+(?:[0-9.]+\s+)?(?:not in the template|retired(?: ids)?|"
    r"(?:rows|rules) in language packs|pack assignments|exclusions|proposed row changes)$",
    re.IGNORECASE,
)


def documents(root):
    """Report directory errors. Do not follow links to other copies."""
    with os.scandir(root) as folder:
        paths = sorted(folder, key=lambda item: item.name)
    for path in paths:
        if path.is_dir(follow_symlinks=False):
            yield from documents(Path(path.path))
        elif path.name.endswith(".md") and path.is_file(follow_symlinks=False):
            yield Path(path.path)


def mentions(cell, ids):
    """Include pack assignments and retired IDs even inside a list or range."""
    for item in cell.split(","):
        item = item.strip()
        span = SPAN.fullmatch(item)
        if span:
            prefix, low, high = span.groups()
            for key in ids:
                number = key.removeprefix(prefix)
                if (
                    number.isdecimal()
                    and number == str(int(number)).zfill(len(low))
                    and int(low) <= int(number) <= int(high)
                ):
                    return True
        elif item.partition(" ")[0] in ids:
            return True
    return False


def excerpts(path, ids, found):
    try:
        text = path.read_text(encoding="utf-8")
    except UnicodeDecodeError as error:
        raise ValueError(f"invalid UTF-8 in `{path}` at byte {error.start}") from error
    records = list(entries(text))
    context = []
    for key, _, scope, body in records:
        if key in ("status", "owner"):
            context.extend(title for title in scope if title.startswith("##"))
            context.append(body)
    for key, line, headings, body in records:
        if body.startswith("|"):
            cell = body.split("|", 2)[1].strip()
            if not mentions(cell, ids):
                continue
            header = headings[-1]
            kind = "Related row"
            single = cell in (key, f"{key} (**Proposed**)")
            section = headings[:-1]
            # In the core catalogue the first table lists retired IDs.
            retired = section and section[-1] == "## 3. Catalogue"
            if (
                key in ids
                and single
                and header
                and is_measure(body, header)
                and not retired
                and not any(map(REFERENCE.fullmatch, section))
            ):
                found.add(key)
                kind = (
                    "Planned measure" if "Gate trigger" in header else "Staged measure"
                )
        elif key in ids and body.split(maxsplit=2)[1] == key:
            kind = "Related heading"
            content = body.partition("\n")[2].lstrip()
            if (
                not key.startswith("QM-")
                and not any(map(REFERENCE.fullmatch, headings))
                and re.match(r"- Rule(?: \(\*\*Proposed\*\*\))?: +\S", content)
            ):
                found.add(key)
                kind = "Rule"
            headings = headings[:-1]
        else:
            continue
        yield "\n".join([f"{path}:{line}  {kind}", *context, *headings, body])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "folder", type=Path, help="Use the project's docs/standards folder."
    )
    parser.add_argument("ids", nargs="+", metavar="ID")
    args = parser.parse_args()
    ids = set(args.ids)
    for key in ids:
        if not re.fullmatch(ID, key):
            parser.error(
                f"invalid ID `{key}` (lookup-id)\nhelp: use `TEST-02` or `QM-40.approved` as a model"
            )
    if args.folder.is_symlink():
        parser.error(
            "folder is a symbolic link (lookup-folder)\nhelp: use the original folder"
        )
    found = set()
    try:
        results = [
            part
            for path in documents(args.folder)
            for part in excerpts(path, ids, found)
        ]
    except (OSError, ValueError) as error:
        parser.error(
            f"cannot read standards (lookup-read)\n{error}\nhelp: check the folder and its UTF-8 files"
        )
    print("Excerpts only. Read the surrounding text for exceptions and related rules.")
    for part in results:
        print("\n" + part)
    for key in sorted(ids - found):
        print(f"no definition for `{key}` (lookup-missing)", file=sys.stderr)
    if ids != found:
        print("help: check the IDs, installed packs and local text", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
