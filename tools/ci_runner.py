"""Fingerprint a trusted build or stage its verified copy for one CI job."""

import hashlib
import os
import re
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from ci_tools import MAX_EXECUTABLE, chunks


def fingerprint(revision, binary):
    host = os.uname()
    label = f"harness-v1\n{revision}\n{host.sysname}\n{host.machine}\n"
    digest = hashlib.sha256(label.encode())
    # Refuse empty files and shell scripts. The trusted build establishes provenance.
    magic = {"Linux": b"\x7fELF", "Darwin": b"\xcf\xfa\xed\xfe"}.get(host.sysname)
    parts = chunks(binary, MAX_EXECUTABLE)
    first = next(parts, b"")
    if not magic or not first.startswith(magic):
        raise ValueError("expected a native runner")
    digest.update(first)
    for part in parts:
        digest.update(part)
    return digest.hexdigest()


def restore(revision, expected, root):
    source = Path(os.environ["HARNESS_RUNNER_FILE"])
    if not source.is_absolute():
        raise ValueError("use an absolute image path")
    with tempfile.TemporaryDirectory(dir=root) as work:
        candidate = Path(work) / "harness"
        with candidate.open("xb") as out:
            for part in chunks(source, MAX_EXECUTABLE):
                out.write(part)
        if fingerprint(revision, candidate) != expected:
            raise ValueError("runner fingerprint mismatch")
        candidate.chmod(0o755)
        (root / "bin").mkdir()
        candidate.rename(root / "bin/harness")


def main():
    if len(sys.argv) != 4 or not re.fullmatch(
        r"[a-f0-9]{40}([a-f0-9]{24})?", sys.argv[1]
    ):
        raise SystemExit(
            "runner-usage: missing arguments or invalid revision\nhelp: use `REV --fingerprint BINARY` or `REV DIGEST PRIVATE_ROOT`"
        )
    _, revision, mode, path = sys.argv
    if mode == "--fingerprint":
        try:
            print(fingerprint(revision, Path(path)))
        except (OSError, ValueError):
            raise SystemExit(
                "runner-image: cannot read a native executable\nhelp: use the regular file from the trusted build"
            ) from None
        return
    try:
        restore(revision, mode, Path(path))
    except (OSError, KeyError, ValueError):
        raise SystemExit(
            "runner-miss: no matching worker copy\nhelp: build from the pinned source"
        ) from None
    print("restored the pinned runner")


if __name__ == "__main__":
    main()
