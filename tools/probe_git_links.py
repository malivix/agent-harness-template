"""Compare GitHub blob and tree URLs from a Lychee dump with one trusted local repository."""

import argparse
import hashlib
import io
import os
import re
import subprocess
import sys
import tempfile
from collections import Counter, defaultdict
from pathlib import Path
from time import monotonic

if __package__:
    from .bounded_output import run_bounded
else:
    from bounded_output import run_bounded

OID = re.compile(r"[0-9a-f]{40}(?:[0-9a-f]{24})?")
DUMP_BYTES = 4 * 1024 * 1024
# At most 50,000 rows of a row number and a fixed reason, plus the summary.
REPORT_BYTES = 2 * 1024 * 1024
GIT_BYTES = 32 * 1024 * 1024
GIT_SECONDS = 15


class Source:
    """One budget for all tree walks and the final batch of distinct blobs."""

    def __init__(self, path):
        self.path = path.resolve(strict=True)
        self.remaining = GIT_BYTES
        self.end = monotonic() + GIT_SECONDS
        self.env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
        self.env.update(
            GIT_NO_LAZY_FETCH="1", GIT_ALLOW_PROTOCOL="", GIT_NO_REPLACE_OBJECTS="1"
        )
        if self.git("rev-parse", "--show-toplevel") != os.fsencode(self.path) + b"\n":
            raise ValueError("use the checkout root")

    def git(self, *args, stdin=subprocess.DEVNULL):
        result = run_bounded(
            ["git", *args],
            self.remaining,
            self.end - monotonic(),
            self.env,
            cwd=self.path,
            stdin=stdin,
        )
        self.remaining -= len(result.stdout)
        result.check_returncode()
        return result.stdout

    def tree(self, rev, wanted):
        if self.git("rev-parse", "--verify", rev + "^{commit}") != rev.encode() + b"\n":
            return None
        data = self.git("ls-tree", "--full-tree", "-rtz", rev)
        if data and not data.endswith(b"\0"):
            raise ValueError("incomplete tree")
        found = {"": ("040000", None)}
        for entry in data.split(b"\0")[:-1]:
            header, raw = entry.split(b"\t", 1)
            path = raw.decode("utf-8", "surrogateescape")
            if path in wanted:
                mode, _, oid = header.decode("ascii").split()
                if path in found or not OID.fullmatch(oid):
                    raise ValueError("invalid tree")
                found[path] = mode, oid
        return found

    def blobs(self, ids):
        # Only full IDs from Git enter this protocol. No paths or links go to Git.
        with tempfile.TemporaryFile() as batch:
            for oid in ids:
                batch.write(oid.encode() + b"\n")
            batch.seek(0)
            stream = io.BytesIO(self.git("cat-file", "--batch", stdin=batch))
        for oid in ids:
            header = stream.readline(128).decode("ascii")
            if header == f"{oid} missing\n":
                yield oid, None
                continue
            match = re.fullmatch(oid + r" blob ([0-9]+)\n", header)
            if not match:
                raise ValueError("unexpected batch header")
            size = int(match[1])
            data = stream.read(size)
            if len(data) != size or stream.read(1) != b"\n":
                raise ValueError("short blob")
            algorithm = "sha1" if len(oid) == 40 else "sha256"
            digest = hashlib.new(
                algorithm, f"blob {size}\0".encode(), usedforsecurity=False
            )
            digest.update(data)
            if digest.hexdigest() != oid:
                raise ValueError("different blob")
            yield oid, data
        if stream.read(1):
            raise ValueError("extra batch data")


def simple_headings(data):
    """Only suggest plain headings. Keep every anchor unverified until rendered."""
    fence = None
    for line in io.BytesIO(data):
        stripped = line.strip()
        if fence:
            if len(stripped) >= len(fence) and not stripped.strip(fence[:1]):
                fence = None
            continue
        mark = re.match(rb"(\x60{3,}|~{3,})", stripped)
        if mark:
            fence = mark[1]
        elif re.fullmatch(rb" {0,3}#{1,6} +[A-Za-z0-9-][A-Za-z0-9 -]*\r?\n?", line):
            yield stripped.split(None, 1)[1].lower().replace(b" ", b"-").decode("ascii")


def is_text(data):
    """Conservative byte evidence, not a file format detector."""
    try:
        text = data.decode("utf-8")
    except UnicodeDecodeError:
        return False
    return not re.search(r"[\x00-\x08\x0b\x0c\x0e-\x1f\x7f-\x9f]", text)


def fragments(data, targets, results):
    if data is None:
        return
    if not is_text(data):
        for row, _, _ in targets:
            results[row] = "unsupported-content"
        return
    lines = data.count(b"\n") + int(bool(data) and not data.endswith(b"\n"))
    headings = None
    for row, path, anchor in targets:
        if not anchor:
            results[row] = "found"
            continue
        match = re.fullmatch(r"L([0-9]{1,10})(?:-L([0-9]{1,10}))?", anchor)
        if match:
            start, end = match.groups()
            valid = 1 <= int(start) <= int(end or start) <= lines
            results[row] = "found" if valid else "invalid-line"
        else:
            if headings is None:
                headings = set(simple_headings(data))
            possible = path.lower().endswith(".md") and anchor in headings
            results[row] = "heading-candidate" if possible else "unconfirmed-anchor"


def probe(source, repo, rows, pin):
    prefix = f"https://github.com/{repo}/"
    groups = defaultdict(list)
    results = {}
    for row, url in enumerate(rows, 1):
        if not url.startswith((prefix + "blob/", prefix + "tree/")):
            continue
        results[row] = "unsupported"
        if (
            len(url) > 8192
            or any(c in url for c in "%?\\")
            or any(ord(c) < 33 for c in url)
        ):
            continue
        target, separator, anchor = url[len(prefix) :].partition("#")
        kind, rest = target.split("/", 1)
        rev, slash, path = rest.partition("/")
        if not OID.fullmatch(rev):
            if not pin or rev != pin[0]:
                results[row] = "unresolved-ref"
                continue
            rev = pin[1]
        if (separator and not anchor) or "#" in anchor:
            continue
        if slash and any(part in ("", ".", "..") for part in path.split("/")):
            continue
        if not slash and kind != "tree":
            continue
        groups[rev].append((row, path, kind, anchor))

    requests = defaultdict(list)
    for rev, targets in groups.items():
        try:
            tree = source.tree(rev, {path for _, path, _, _ in targets})
        except subprocess.CalledProcessError:
            tree = None
        if tree is None:
            for row, *_ in targets:
                results[row] = "unavailable-tree"
            continue
        for row, path, kind, anchor in targets:
            if path not in tree:
                results[row] = "missing-path"
                continue
            mode, oid = tree[path]
            if mode == "040000" and kind == "tree" and not anchor:
                results[row] = "found"
            elif mode in ("100644", "100755") and kind == "blob":
                results[row] = "unavailable-blob"
                requests[oid].append((row, path, anchor))
    if requests:
        for oid, data in source.blobs(requests):
            fragments(data, requests[oid], results)
    return results, len(requests)


def render(results, blobs, total, dump, repo, pin):
    """Keep row order and selection private. Hash the bytes used to assign row numbers."""
    selection = "\0".join(("git-links-v1", repo, pin or "")).encode()
    counts = Counter(results.values())
    broken = counts["missing-path"] + counts["invalid-line"]
    unknown = len(results) - counts["found"] - broken
    header = (
        f"found={counts['found']} broken={broken} unknown={unknown} "
        f"other={total - len(results)} blobs={blobs} "
        f"dump-sha256={hashlib.sha256(dump).hexdigest()} "
        f"selection-sha256={hashlib.sha256(selection).hexdigest()}\n"
    )
    details = "".join(
        f"{row} {reason}\n" for row, reason in results.items() if reason != "found"
    )
    code = 2 if unknown or not results else int(bool(broken))
    return (header + details).encode("ascii"), code


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("repo", help="owner/repository")
    parser.add_argument(
        "source", type=Path, help="trusted checkout root for that repository"
    )
    parser.add_argument("dump", type=Path, help="private Lychee --dump file")
    parser.add_argument(
        "--pin", help="map one simple branch name to a full commit ID, e.g. main=ID"
    )
    parser.add_argument(
        "--check-report", type=Path, help="recompute and require an exact saved report"
    )
    args = parser.parse_args()
    pin = args.pin.split("=", 1) if args.pin is not None else None
    if not re.fullmatch(r"[\w.-]+/[\w.-]+", args.repo, re.ASCII):
        parser.error("use owner/repository")
    if pin and (
        len(pin) != 2
        or not re.fullmatch(r"[\w.-]+", pin[0])
        or not OID.fullmatch(pin[1])
    ):
        parser.error("use BRANCH=FULL_COMMIT_ID")
    if not args.dump.is_file():
        raise ValueError("expected a file")
    with args.dump.open("rb") as stream:
        data = stream.read(DUMP_BYTES + 1)
    if not data.endswith(b"\n") or len(data) > DUMP_BYTES or data.count(b"\n") > 50000:
        raise ValueError("empty, incomplete or oversized dump")
    rows = data.decode("utf-8").replace("\r\n", "\n").removesuffix("\n").split("\n")
    results, blobs = probe(Source(args.source), args.repo, rows, pin)
    report, code = render(results, blobs, len(rows), data, args.repo, args.pin)
    if args.check_report is not None:
        if not args.check_report.is_file():
            raise ValueError("expected a report file")
        with args.check_report.open("rb") as saved:
            if saved.read(REPORT_BYTES + 1) != report:
                print(
                    "UNKNOWN: report mismatch. Check the original dump, selection and Git objects.",
                    file=sys.stderr,
                )
                return 2
    sys.stdout.buffer.write(report)
    return code


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, subprocess.SubprocessError, OverflowError):
        print(
            "UNKNOWN: check the repository, dump, report, Git version and probe limits",
            file=sys.stderr,
        )
        sys.exit(2)
