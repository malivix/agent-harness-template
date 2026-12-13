"""Find rule and measure excerpts in a project's local standards."""

import argparse
import os
import re
import sys
from pathlib import Path

from compare_standards import ID, RETIRED, entries, index_sections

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


PART = re.compile(rf"^[-*+] +({ID})(?=:|, (?:in |outside ))")


def read_section_notes(path, notes, ids):
    """Give each run of consecutive lines its original source position."""
    is_omitted = False
    for number, text, is_new_block in notes:
        is_source_needed = is_omitted or is_new_block
        if is_new_block or not text.startswith((" ", "\t")):
            part = PART.match(text)
            is_omitted = bool(part and part[1] not in ids)
        if is_omitted:
            continue
        if is_source_needed:
            yield f"{path}:{number}  Section notes"
        yield text


def excerpts(path, ids, found):
    try:
        text = path.read_text(encoding="utf-8")
    except UnicodeDecodeError as error:
        raise ValueError(f"invalid UTF-8 in `{path}` at byte {error.start}") from error
    sections = index_sections(text)
    records = list(entries(text, sections))
    shown = set()
    declarations = [record for record in records if record[0] in ("status", "owner")]
    for key, line, headings, body in records:
        scope = sections[line]
        notes = []
        if body.startswith("|"):
            cell = body.split("|", 2)[1].strip()
            if not mentions(cell, ids):
                continue
            header = headings[-1]
            kind = "Related row"
            if key in ids and header and scope.defines_measure(key, body, header):
                found.add(key)
                if scope not in shown:
                    notes = read_section_notes(path, scope.notes, ids)
                    shown.add(scope)
                kind = (
                    "Planned measure" if "Gate trigger" in header else "Staged measure"
                )
        elif key in ids and body.split(maxsplit=2)[1] == key:
            kind = "Related heading"
            content = body.partition("\n")[2].lstrip()
            if (
                not key.startswith("QM-")
                and not scope.is_reference
                and re.match(r"- Rule(?: \(\*\*Proposed\*\*\))?: +\S", content)
            ):
                found.add(key)
                kind = "Rule"
            headings = headings[:-1]
        else:
            continue
        context = []
        for _, number, titles, declaration in declarations:
            if RETIRED.match(declaration) and number not in scope.retirements:
                continue
            context.extend(title for title in titles if title.lstrip().startswith("##"))
            context.append(declaration)
        yield "\n".join([f"{path}:{line}  {kind}", *context, *headings, body, *notes])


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
