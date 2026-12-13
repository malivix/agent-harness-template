"""Find rule and measure excerpts in a project's local standards."""

import argparse
import os
import re
import sys
from pathlib import Path

from compare_standards import entries, is_measure

ID = re.compile(r"([A-Z]+-)([0-9]+)((?:\.[A-Za-z0-9_-]+)*)")
SPAN = re.compile(r"([A-Z]+-)([0-9]+) to \1([0-9]+)")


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
                family, number, suffix = ID.fullmatch(key).groups()
                if (
                    family == prefix
                    and not suffix
                    and number == str(int(number)).zfill(len(low))
                    and int(low) <= int(number) <= int(high)
                ):
                    return True
        else:
            match = ID.match(item)
            if match and match[0] in ids:
                return True
    return False


def excerpts(path, ids, found):
    records = list(entries(path.read_text(encoding="utf-8")))
    context = [body for key, _, _, body in records if key in ("status", "owner")]
    for key, line, headings, body in records:
        if body.startswith("|"):
            if not mentions(body.split("|", 2)[1], ids):
                continue
            header = headings[-1]
            kind = "Related row"
            if key in ids and header and is_measure(body, header):
                found.add(key)
                kind = (
                    "Planned measure" if "Gate trigger" in header else "Staged measure"
                )
        elif key in ids:
            kind = "Related heading"
            content = body.partition("\n")[2].lstrip()
            if not key.startswith("QM-") and re.match(
                r"- Rule(?: \(\*\*Proposed\*\*\))?: +\S", content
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
        if not ID.fullmatch(key):
            parser.error(
                f"Invalid ID {key}. Use an ID such as TEST-02 or QM-40.approved."
            )
    if args.folder.is_symlink():
        parser.error("The folder is a symbolic link. Use the original folder.")
    found = set()
    try:
        results = [
            part
            for path in documents(args.folder)
            for part in excerpts(path, ids, found)
        ]
    except (OSError, ValueError) as error:
        parser.error(f"{error} Check the folder and its UTF-8 files.")
    print("Excerpts only. Read the surrounding text for exceptions and related rules.")
    for part in results:
        print("\n" + part)
    for key in sorted(ids - found):
        print(f"No definition for {key}.", file=sys.stderr)
    if ids != found:
        print("Check the IDs, installed packs and local text.", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
