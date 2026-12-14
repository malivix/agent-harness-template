"""Fingerprint a trusted build or stage its verified copy for one CI job."""

import hashlib
import os
import re
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from bounded_output import CHUNK_BYTES
from ci_releases import MAX_ARCHIVE, download
from ci_tools import MAX_EXECUTABLE, chunks

RELEASE = (
    "https://github.com/malivix/agent-harness-template/releases/download/runner-cache"
)


def fingerprint(revision, binary):
    return fingerprint_parts(revision, chunks(binary, MAX_EXECUTABLE))


def fingerprint_parts(revision, parts):
    host = os.uname()
    label = f"harness-v1\n{revision}\n{host.sysname}\n{host.machine}\n"
    digest = hashlib.sha256(label.encode())
    # Refuse empty files and shell scripts. The trusted build establishes provenance.
    magic = {"Linux": b"\x7fELF", "Darwin": b"\xcf\xfa\xed\xfe"}.get(host.sysname)
    first = next(parts, b"")
    if not magic or not first.startswith(magic):
        raise ValueError("expected a native runner")
    digest.update(first)
    for part in parts:
        digest.update(part)
    return digest.hexdigest()


def local_image(name):
    """Prefer the exact pin in the worker directory. Older jobs use one file."""
    if "HARNESS_RUNNER_DIR" in os.environ:
        directory = Path(os.environ["HARNESS_RUNNER_DIR"])
        if not directory.is_absolute():
            raise ValueError("use an absolute runner directory")
        return directory / name
    source = Path(os.environ["HARNESS_RUNNER_FILE"])
    if not source.is_absolute():
        raise ValueError("use an absolute image path")
    return source


def verified_archive(archive):
    pin = re.fullmatch(r"(github|file):([a-f0-9]{64})", archive)
    if not pin:
        raise ValueError("invalid archive pin")
    source, digest = pin.groups()
    if source == "github":
        data = download(f"{RELEASE}/{digest}.gz")
    else:
        data = b"".join(chunks(local_image(f"{digest}.gz"), MAX_ARCHIVE))
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError("runner archive mismatch")
    return data


def expand(data):
    """Stream one gzip member. Bound the input and output of each call."""
    member = zlib.decompressobj(16 + zlib.MAX_WBITS)
    left = MAX_EXECUTABLE
    for start in range(0, len(data), CHUNK_BYTES):
        block = data[start : start + CHUNK_BYTES]
        while block:
            part = member.decompress(block, min(CHUNK_BYTES, left + 1))
            left -= len(part)
            if left < 0 or member.unused_data:
                raise ValueError("oversized runner or trailing data")
            yield part
            block = member.unconsumed_tail
    if not member.eof:
        raise ValueError("incomplete gzip member")


def stage(revision, binary, directory):
    """Prepare a complete gzip member before adding its name to the store."""
    if not directory.is_absolute():
        raise ValueError("use an absolute runner directory")
    compressor = zlib.compressobj(level=1, wbits=31)
    data = bytearray()
    for part in chunks(binary, MAX_EXECUTABLE):
        data.extend(compressor.compress(part))
        if len(data) > MAX_ARCHIVE:
            raise ValueError("oversized runner archive")
    data.extend(compressor.flush())
    if len(data) > MAX_ARCHIVE:
        raise ValueError("oversized runner archive")

    # Derive both pins from the same bytes, even if the build path changes.
    pin = fingerprint_parts(revision, expand(data))
    digest = hashlib.sha256(data).hexdigest()
    target = directory / f"{digest}.gz"
    with tempfile.TemporaryDirectory(dir=directory) as work:
        candidate = Path(work) / "harness.gz"
        candidate.write_bytes(data)
        candidate.chmod(0o444)
        try:
            os.link(candidate, target)
        except FileExistsError:
            if b"".join(chunks(target, MAX_ARCHIVE)) != data:
                raise ValueError("conflicting runner archive") from None
    return pin, digest


def restore(revision, expected, root, archive=None):
    with tempfile.TemporaryDirectory(dir=root) as work:
        candidate = Path(work) / "harness"
        with candidate.open("xb") as out:
            parts = (
                chunks(local_image(expected), MAX_EXECUTABLE)
                if archive is None
                else expand(verified_archive(archive))
            )
            out.writelines(parts)
        if fingerprint(revision, candidate) != expected:
            raise ValueError("runner fingerprint mismatch")
        candidate.chmod(0o755)
        (root / "bin").mkdir()
        candidate.rename(root / "bin/harness")


def main():
    usage = (
        "runner-usage: invalid arguments\n"
        "help: use `REV --fingerprint BINARY`, `REV --stage BINARY DIRECTORY` "
        "or `REV DIGEST PRIVATE_ROOT [ARCHIVE]`"
    )
    if len(sys.argv) not in (4, 5) or not re.fullmatch(
        r"[a-f0-9]{40}([a-f0-9]{24})?", sys.argv[1]
    ):
        raise SystemExit(usage)
    _, revision, mode, path, *extra = sys.argv
    if mode == "--fingerprint" and not extra:
        try:
            print(fingerprint(revision, Path(path)))
        except (OSError, ValueError):
            raise SystemExit(
                "runner-image: cannot read a native executable\nhelp: use the regular file from the trusted build"
            ) from None
        return
    if mode == "--stage" and extra:
        try:
            pin, digest = stage(revision, Path(path), Path(extra[0]))
        except (OSError, ValueError, zlib.error) as error:
            reason = error.strerror if isinstance(error, OSError) else str(error)
            raise SystemExit(
                f"runner-stage: {reason}\n"
                "help: check the trusted build and the absolute path to a writable local directory"
            ) from None
        print(f'runner_fingerprint = "{pin}"\nrunner_archive = "file:{digest}"')
        return
    if not re.fullmatch(r"[a-f0-9]{64}", mode):
        raise SystemExit(usage)
    try:
        restore(revision, mode, Path(path), *extra)
    except (OSError, KeyError, ValueError, zlib.error, subprocess.SubprocessError):
        raise SystemExit(
            "runner-miss: no verified runner\nhelp: stage the pinned runner for this commit, OS and CPU"
        ) from None
    print("restored the pinned runner")


if __name__ == "__main__":
    main()
