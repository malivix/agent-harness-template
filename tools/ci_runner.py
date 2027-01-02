"""Fingerprint a trusted build or stage its verified copy for one CI job."""

import hashlib
import os
import re
import subprocess
import sys
import tempfile
import zlib
from enum import Enum
from pathlib import Path
from time import sleep
from typing import NamedTuple

sys.path.insert(0, str(Path(__file__).resolve().parent))
from bounded_output import CHUNK_BYTES, OutputTooLarge
from ci_releases import MAX_ARCHIVE, cached_download, download, worker_cache
from ci_tools import MAX_EXECUTABLE, MAX_PINS, chunks

RELEASES = "https://github.com/malivix/agent-harness-template/releases/download"
RELEASE_VERSION = "0.18.0"
TARGETS = {
    ("Linux", "x86_64"): "x86_64-unknown-linux-musl",
    ("Linux", "aarch64"): "aarch64-unknown-linux-musl",
    ("Darwin", "arm64"): "aarch64-apple-darwin",
}


def release_name(target):
    return f"harness-v{RELEASE_VERSION}-{target}"


REVISION = re.compile(r"[a-f0-9]{40}(?:[a-f0-9]{24})?")
DIGEST = re.compile(r"[a-f0-9]{64}")
ARCHIVE_PIN = re.compile(rf"(github|file|release):({DIGEST.pattern})")


# A download that the network broke is asked for so many times, with a pause between two tries.
TRIES = 3
PAUSE_SECONDS = 1
TOO_LONG = "it took too long"
# The exit codes of curl for a fault of the network, which can be gone a second later.
NETWORK = {
    5: "the host name of the proxy was not found",
    6: "the host name was not found",
    7: "the server could not be reached",
    16: "the connection broke",
    18: "the connection broke",
    28: TOO_LONG,
    35: "the secure connection failed",
    52: "the server sent no answer",
    55: "the connection broke",
    56: "the connection broke",
    92: "the connection broke",
}
HTTP_ERROR = 22
BAD_CERTIFICATE = 60
BUSY = {408, 429, 500, 502, 503, 504}
HTTP_STATUS = re.compile(rb"returned error: ([0-9]{3})\b")


class Miss(Enum):
    """Fixed messages only. The underlying exception can contain private job data."""

    PROJECT = ("project-pins", "check `runner_rev`, `runner_fingerprint` and `runner_archive` in the project file")
    REMOTE = ("local-only", "check a native copy or a file archive on the worker")
    UNSET = ("image-unset", "set `HARNESS_RUNNER_DIR` or `HARNESS_RUNNER_FILE` on the worker")
    PATH = ("image-path", "use an absolute worker directory or file path")
    MISSING = ("image-missing", "stage the pinned runner at the selected worker location")
    READ = ("image-read", "check worker read access, file type and size")
    ARCHIVE = ("archive-digest", "compare the gzip file with the reviewed archive digest")
    FORMAT = ("archive-format", "stage one complete gzip member within the size limits")
    BUILD = ("fingerprint", "check the executable, revision, OS and CPU against the trusted build")
    DOWNLOAD = ("download", "check the network of the worker and that the release has this file")
    RESTORE = ("restore", "check the private install folder and the configured source")


class ImageError(Exception):
    """Report only a fixed reason and a repair at the CLI boundary.

    `detail` is fixed text too, or a number: never the text of another error."""

    def __init__(self, reason: Miss, detail=""):
        code, repair = reason.value
        why = f": {detail}" if detail else ""
        super().__init__(f"runner-miss: no verified runner ({code}){why}\nhelp: {repair}")


def download_fault(error):
    """Why curl failed, in fixed words, and whether another try can help."""
    code = error.returncode
    if code in NETWORK:
        return NETWORK[code], True
    if code == HTTP_ERROR:
        status = HTTP_STATUS.search(error.stderr or b"")
        if not status:
            return "the server answered with an error", False
        number = int(status[1])
        return f"the server answered HTTP {number}", number in BUSY
    if code == BAD_CERTIFICATE:
        return "the certificate of the server is not trusted", False
    return f"curl ended with code {code}", False


def fetch(url, deadline=None):
    """The bytes of `url`, or a `DownloadError` that says why there are none."""
    try:
        return download(url, deadline)
    except subprocess.TimeoutExpired:
        raise DownloadError(TOO_LONG, is_network=True) from None
    except subprocess.CalledProcessError as error:
        raise DownloadError(*download_fault(error)) from None
    except OutputTooLarge:
        raise DownloadError(f"the file is larger than {MAX_ARCHIVE} bytes", is_network=False) from None
    except OSError:
        raise DownloadError("curl did not start", is_network=False) from None


class DownloadError(ImageError):
    """The file did not arrive. A file that arrived and is wrong is another miss."""

    def __init__(self, detail, is_network):
        super().__init__(Miss.DOWNLOAD, detail)
        self.is_network = is_network


def with_retries(attempt):
    """Run `attempt` again after a fault of the network. Each try has its own time limit."""
    for left in reversed(range(TRIES)):
        try:
            return attempt()
        except DownloadError as error:
            if not left or not error.is_network:
                raise
        sleep(PAUSE_SECONDS)
    raise AssertionError("the last try returns or raises")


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
            raise ImageError(Miss.PATH) from None
        return directory / name
    if "HARNESS_RUNNER_FILE" not in os.environ:
        raise ImageError(Miss.UNSET) from None
    source = Path(os.environ["HARNESS_RUNNER_FILE"])
    if not source.is_absolute():
        raise ImageError(Miss.PATH) from None
    return source


def read_local_image(name, limit):
    source = local_image(name)
    try:
        yield from chunks(source, limit)
    except FileNotFoundError:
        raise ImageError(Miss.MISSING) from None
    except (OSError, ValueError):
        raise ImageError(Miss.READ) from None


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
    # Match the Linux install trial. The unoptimized CI build needs the space.
    compressor = zlib.compressobj(level=6, wbits=31)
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


def write_verified(candidate, revision, expected, parts):
    with candidate.open("xb") as out:
        try:
            out.writelines(parts)
        except (ValueError, zlib.error):
            raise ImageError(Miss.FORMAT) from None
    try:
        actual = fingerprint(revision, candidate)
    except ValueError:
        raise ImageError(Miss.BUILD) from None
    if actual != expected:
        raise ImageError(Miss.BUILD)


def restore_archive(candidate, revision, expected, archive):
    pin = ARCHIVE_PIN.fullmatch(archive)
    if not pin:
        raise ValueError("invalid archive pin")
    source, digest = pin.groups()

    def accept(data):
        if hashlib.sha256(data).hexdigest() != digest:
            raise ValueError("archive digest")
        write_verified(candidate, revision, expected, expand(data))

    try:
        if source == "file":
            accept(b"".join(read_local_image(f"{digest}.gz", MAX_ARCHIVE)))
            return
        cache = worker_cache(
            Path(os.environ.get("GITHUB_WORKSPACE", ".")),
            Path(__file__).resolve().parents[1],
            candidate.parents[1],
        )
        if source == "release":
            host = os.uname()
            target = TARGETS.get((host.sysname, host.machine))
            if not target:
                raise ImageError(Miss.BUILD)
            url = f"{RELEASES}/v{RELEASE_VERSION}/{release_name(target)}.gz"
        else:
            url = f"{RELEASES}/runner-cache/{digest}.gz"
        if cache is None:
            accept(with_retries(lambda: fetch(url)))
        else:
            with_retries(
                lambda: cached_download(
                    cache / f"harness-runner-{digest}.gz",
                    candidate,
                    lambda deadline: fetch(url, deadline),
                    accept,
                )
            )
    except ValueError:
        raise ImageError(Miss.ARCHIVE) from None


def restore(revision, expected, root, archive=None):
    with tempfile.TemporaryDirectory(dir=root) as work:
        candidate = Path(work) / "harness"
        if archive is None:
            write_verified(
                candidate,
                revision,
                expected,
                read_local_image(expected, MAX_EXECUTABLE),
            )
        else:
            restore_archive(candidate, revision, expected, archive)
        candidate.chmod(0o755)
        (root / "bin").mkdir()
        candidate.rename(root / "bin/harness")


class RunnerPins(NamedTuple):
    revision: str
    fingerprint: str
    archive: str | None


def parse_revision(value):
    """Match Rust str::trim in the generator. Python strips four extra separators."""
    if not isinstance(value, str) or re.search(r"[\x1c-\x1f]", value):
        raise ImageError(Miss.PROJECT)
    revision = value.strip()
    if not REVISION.fullmatch(revision):
        raise ImageError(Miss.PROJECT)
    return revision


def read_local_pins(project):
    """Read only the three pins needed to check the local bytes."""
    import tomllib

    try:
        data = b"".join(chunks(project, MAX_PINS))
        settings = tomllib.loads(data.decode("utf-8"))
        revision = parse_revision(settings["harness"]["runner_rev"])
        expected = settings["ci"]["runner_fingerprint"]
        archive = settings["ci"].get("runner_archive", "")
        if not DIGEST.fullmatch(expected):
            raise ImageError(Miss.PROJECT) from None
        if archive != "":
            pin = ARCHIVE_PIN.fullmatch(archive)
            if not pin:
                raise ImageError(Miss.PROJECT) from None
            if pin[1] != "file":
                raise ImageError(Miss.REMOTE) from None
    except (OSError, KeyError, TypeError, ValueError, RecursionError):
        raise ImageError(Miss.PROJECT) from None
    return RunnerPins(revision, expected, archive or None)


def check_image(project):
    """Use the same restore in a disposable folder. Never download or run the copy."""
    pins = read_local_pins(project)
    with tempfile.TemporaryDirectory(dir=os.environ.get("RUNNER_TEMP")) as root:
        restore(pins.revision, pins.fingerprint, Path(root), pins.archive)
    print("runner-image: local copy matches the project pins")


def run_command():
    if len(sys.argv) == 3 and sys.argv[1] == "--check-image":
        check_image(Path(sys.argv[2]))
        return
    usage = (
        "runner-usage: invalid arguments\n"
        "help: use `--check-image PROJECT`, `REV --fingerprint BINARY`, `REV --stage BINARY DIRECTORY` "
        "or `REV DIGEST PRIVATE_ROOT [ARCHIVE]`"
    )
    if len(sys.argv) not in (4, 5) or not REVISION.fullmatch(sys.argv[1]):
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
    if not DIGEST.fullmatch(mode):
        raise SystemExit(usage)
    restore(revision, mode, Path(path), *extra)
    print("restored the pinned runner")


if __name__ == "__main__":
    try:
        run_command()
    except ImageError as error:
        raise SystemExit(str(error)) from None
    except OSError as error:
        # The words of the system for the error number. The error itself also names a path.
        detail = os.strerror(error.errno) if error.errno else type(error).__name__
        raise SystemExit(str(ImageError(Miss.RESTORE, detail))) from None
    except (KeyError, ValueError, zlib.error, subprocess.SubprocessError) as error:
        raise SystemExit(str(ImageError(Miss.RESTORE, type(error).__name__))) from None
