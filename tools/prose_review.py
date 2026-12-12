"""Find prose for a second read. No gate, dictionary check or compliance verdict.

With no paths, read all tracked Markdown in this checkout. With paths, read
those files. Use --lines to print the start of each affected block. These
are estimates. Lists and tables, identifiers and nested markup can fool them.
"""

import argparse
from collections import Counter
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]
ITEM = re.compile(r"^(?:(\d+[.)])|[-*+])\s+(?:\[[ xX]\]\s+)?")
INLINE = re.compile(r"`[^`]*`|https?://\S+|\([^()]*\)|[“\"][^\"”]+[”\"]")


def blocks(text):
    """Keep wrapped sentences together. Ignore code, headings and skill metadata."""
    body = []
    fence = None
    start, limit = 1, 25
    for n, line in enumerate(text.splitlines() + [""], 1):
        indented = line.startswith((" ", "\t"))
        line = line.strip()
        if fence:
            if line.startswith(fence):
                fence = None
            continue
        if n == 1 and line == "---":
            fence = "---"
            continue
        if line.startswith(("```", "~~~")):
            fence = line[:3]
        item = ITEM.match(line)
        table = line.startswith("|")
        skip = fence or not line or line.startswith(("#", "<!--", "---"))
        if body and (skip or table or item or (limit == 20 and not indented)):
            yield start, limit, "\n".join(body)
            body = []
        if skip:
            continue
        if table:
            for cell in re.split(r"(?<!\\)\|", line):
                yield n, 25, cell
            continue
        if not body:
            start = n
            limit = 20 if item and item.group(1) else 25
        body.append(line[item.end():] if item else line)


def findings(text):
    for line, limit, block in blocks(text):
        visible = re.sub(r"\[([^]]+)\]\([^)]+\)", r"\1", block)
        visible = INLINE.sub(" term ", visible)
        for sentence in re.split(r"[.?!:](?:\s|$)", visible):
            if len(re.findall(r"\b[\w'-]+(?:[./-]\w+)*", sentence)) > limit:
                yield line, f"over {limit}"
        if ";" in visible:
            yield line + visible.partition(";")[0].count("\n"), "semicolon"



def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lines", action="store_true")
    parser.add_argument("paths", nargs="*", type=Path)
    args = parser.parse_args()
    paths = args.paths
    if not paths:
        files = subprocess.check_output(["git", "ls-files", "-z", "--", "*.md"], cwd=ROOT)
        paths = [ROOT / name for name in files.decode().split("\0") if name]
    counts = Counter()
    for path in paths:
        name = path.resolve().relative_to(ROOT) if path.resolve().is_relative_to(ROOT) else path
        for line, reason in findings(path.read_text()):
            counts[reason] += 1
            if args.lines:
                print(f"{name}:{line} {reason}")
    print(f"{len(paths)} files. Estimated review items {sum(counts.values())}.", dict(counts))


if __name__ == "__main__":
    main()
