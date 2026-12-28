"""Stage pinned Linux releases before the regular installer. Python 3.11+."""

import argparse
import hashlib
import io
import os
import platform
import subprocess
import sys
import tarfile
import tempfile
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from enum import Enum, auto
from pathlib import Path
from time import monotonic, sleep

import tomllib

# With -I, load helpers only from the pinned template.
sys.path.insert(0, str(Path(__file__).resolve().parent))
from bounded_output import read_output
from ci_tools import (
    MAX_EXECUTABLE,
    MAX_PINS,
    check_digest,
    chunks,
    copy_tool,
    verified_copy,
)

MAX_ARCHIVE = 16 * 1024 * 1024
SECONDS = 15
CONNECT_SECONDS = 5
MAX_MESSAGE = 4096
LOCK_WAIT_SECONDS = 5


class RejectedRelease(ValueError):
    """Fixed diagnostic safe for a CI log."""


def catalog():
    return tomllib.loads(Path(__file__).resolve().with_suffix(".toml").read_text())


def matches(key, row, release, arch):
    if not isinstance(row, dict) or arch not in release:
        return False
    expected = {
        "version": release["version"],
        "source": release["source"],
        "sha256": release[arch]["binary"],
    }
    args = ["llvm-cov", "--version"] if key == "cargo-llvm-cov" else ["--version"]
    if "version_args" in row or key == "cargo-llvm-cov":
        expected["version_args"] = args
    if "install" in row:
        expected["install"] = "cargo"
    return row == expected


def fetch(release, package, folder, deadline):
    name = package["file"]
    if folder is not None:
        return b"".join(chunks(folder / name, MAX_ARCHIVE))
    url = f"{release['source']}/releases/download/{release['tag']}/{name}"
    return download(url, deadline)


def download(url, deadline=None):
    """Fetch one public release with the job's credentials removed.

    The error of a failed request holds the first message of curl, which can name a host or a
    path: read only known words from it, never print it."""
    with tempfile.TemporaryFile() as messages:
        try:
            return request(url, deadline, messages)
        except subprocess.CalledProcessError as error:
            messages.seek(0)
            error.stderr = messages.read(MAX_MESSAGE)
            raise


def request(url, deadline, messages):
    return read_output(
        [
            "curl",
            "-q",
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--max-redirs",
            "5",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            str(CONNECT_SECONDS),
            "--max-time",
            str(SECONDS),
            url,
        ],
        MAX_ARCHIVE,
        SECONDS if deadline is None else max(0, deadline - monotonic()),
        {"PATH": os.environ["PATH"]},
        messages,
    )


def unpack(data, package, target):
    if hashlib.sha256(data).hexdigest() != package["archive"]:
        raise RejectedRelease("archive digest")
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as tar:
        member = tar.getmember(package["member"])
        if not member.isfile() or not 0 < member.size <= MAX_EXECUTABLE:
            raise RejectedRelease("expected a regular executable")
        with tar.extractfile(member) as source:
            binary = source.read(MAX_EXECUTABLE + 1)
    if hashlib.sha256(binary).hexdigest() != package["binary"]:
        raise RejectedRelease("executable digest")
    target.write_bytes(binary)


def worker_cache(root, *excluded):
    name = os.environ.get("HARNESS_RELEASE_CACHE")
    if not name:
        return None
    folder = Path(name)
    try:
        if (
            folder.is_absolute()
            and folder.resolve(strict=True) == folder
            and not any(
                folder.is_relative_to(path.resolve()) for path in (root, *excluded)
            )
            and folder.is_dir()
        ):
            return folder
    except (OSError, RuntimeError):
        pass
    print("release cache unavailable, using downloads")
    return None


class CacheResult(Enum):
    HIT = auto()
    ABSENT = auto()
    REJECTED = auto()


class Claim(Enum):
    OWNER = auto()
    RECHECK = auto()
    UNAVAILABLE = auto()


def claim_download(descriptor, lock, until):
    import fcntl

    while monotonic() < until:
        try:
            fcntl.flock(descriptor, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            sleep(0.05)
            continue
        if os.path.samestat(os.fstat(descriptor), lock.lstat()):
            return Claim.OWNER
        return Claim.RECHECK
    print("release cache lock timeout, using download")
    return Claim.UNAVAILABLE


@contextmanager
def coordinate_download(entry, until):
    """The owner removes the directory before it releases the lock."""
    lock = entry.with_suffix(".lock")
    descriptor = None
    claim = Claim.UNAVAILABLE
    try:
        try:
            lock.mkdir(exist_ok=True)
            descriptor = os.open(lock, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
            claim = claim_download(descriptor, lock, until)
        except FileNotFoundError:
            # Another job finished while we opened or waited on its directory.
            if monotonic() < until and entry.parent.is_dir():
                claim = Claim.RECHECK
            else:
                print("release cache lock unavailable, using download")
        except OSError:
            print("release cache lock unavailable, using download")
        if descriptor is not None and claim is not Claim.OWNER:
            # Release the old directory so readers can verify in parallel.
            os.close(descriptor)
            descriptor = None
        yield claim
    finally:
        if descriptor is not None:
            try:
                if claim is Claim.OWNER and os.path.samestat(
                    os.fstat(descriptor), lock.lstat()
                ):
                    lock.rmdir()
            except OSError:
                print("release cache lock cleanup failed")
            finally:
                os.close(descriptor)


def read_cache(entry, target, accept):
    try:
        accept(b"".join(chunks(entry, MAX_ARCHIVE)))
    except FileNotFoundError:
        return CacheResult.ABSENT
    except (OSError, ValueError):
        return CacheResult.REJECTED
    print(f"{target.name} release cache hit")
    return CacheResult.HIT


def publish_archive(entry, data, target):
    try:
        with tempfile.TemporaryDirectory(dir=entry.parent) as work:
            source = Path(work) / "archive"
            source.write_bytes(data)
            source.replace(entry)
    except OSError:
        print(f"{target.name} release cache write failed")


def stage_release(release, package, target, folder, cache):
    if not cache:
        unpack(fetch(release, package, folder, None), package, target)
        return
    cached_download(
        cache / f"harness-{package['archive']}.tar.gz",
        target,
        lambda deadline: fetch(release, package, folder, deadline),
        lambda data: unpack(data, package, target),
    )


def cached_download(entry, target, request, accept):
    """Reuse only accepted bytes. Charge lock contention to the original download budget."""
    if read_cache(entry, target, accept) is CacheResult.HIT:
        return
    start = monotonic()
    while True:
        with coordinate_download(entry, start + LOCK_WAIT_SECONDS) as claim:
            result = read_cache(entry, target, accept)
            if result is CacheResult.HIT:
                return
            if claim is Claim.RECHECK:
                # The last owner did not publish. Compete for the next attempt.
                continue
            if result is CacheResult.REJECTED:
                print(f"{target.name} release cache rejected")
            data = request(start + SECONDS)
            accept(data)
            publish_archive(entry, data, target)
            return


def staging_folder(work, pins, go_tools):
    """Keep a partial or mismatched Go image out of the release directory."""
    if go_tools:
        folder, expected = go_tools
        candidate = work / "go"
        candidate.mkdir()
        if verified_copy(Path(folder), candidate, "go", expected, pins=pins):
            return candidate, True
    staging = work / "tools"
    (staging / "bin").mkdir(parents=True)
    (staging / "sha256").mkdir()
    return staging, False


def restore(root, folder, arch, scheduled, go_tools=None):
    state = root / ".harness"
    if state.is_symlink() or os.path.lexists(state / "tools"):
        raise SystemExit(
            "release-state: linked `.harness` or existing tools\nhelp: start with a fresh checkout"
        )
    try:
        pins = b"".join(chunks(root / "harness/tools.toml", MAX_PINS))
        rows = tomllib.loads(pins.decode()).get("tool")
    except (OSError, ValueError):
        raise SystemExit(
            "release-pins: cannot read `harness/tools.toml`\nhelp: check the file, TOML syntax and 1 MiB limit"
        ) from None
    if not isinstance(rows, dict):
        raise SystemExit(
            "release-pins: invalid `harness/tools.toml`\nhelp: add a `[tool]` table"
        )
    cache = worker_cache(root) if folder is None else None
    state.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=state) as work:
        staging, has_go = staging_folder(Path(work), pins, go_tools)

        def prepare(item):
            key, release = item
            if key == "lychee" and not scheduled:
                return None
            if key not in rows:
                return None
            if not matches(key, rows[key], release, arch):
                print(f"{key} release miss (pin or target)")
                return None
            package = release[arch]
            try:
                stage_release(release, package, Path(work) / key, folder, cache)
            except (
                OSError,
                ValueError,
                KeyError,
                tarfile.TarError,
                subprocess.SubprocessError,
            ) as error:
                reason = (
                    str(error)
                    if isinstance(error, RejectedRelease)
                    else type(error).__name__
                )
                print(f"{key} release miss ({reason})")
                return None
            return key

        approved = catalog()
        with ThreadPoolExecutor(max_workers=4) as pool:
            ready = [key for key in pool.map(prepare, approved.items()) if key]
        for key in ready:
            if copy_tool(Path(work) / key, staging) != approved[key][arch]["binary"]:
                raise SystemExit(
                    f"release-copy: `{key}` changed during staging\nhelp: check the worker and retry in an isolated checkout"
                )
        if ready or has_go:
            staging.rename(state / "tools")
        if has_go:
            print("restored three Go pack tools. Run the normal installer.")
        print(f"staged {len(ready)} releases. Run the normal installer.")


def main(system, machine):
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--archives", type=Path, help="read only local release archives")
    mode.add_argument(
        "--download", action="store_true", help="fetch from GitHub with curl"
    )
    parser.add_argument("--scheduled", action="store_true", help="also stage Lychee")
    parser.add_argument(
        "--go-tools",
        nargs=2,
        metavar=("DIR", "SHA256"),
        help="also restore the Go image with its independently trusted digest",
    )
    args = parser.parse_args()
    if args.go_tools:
        check_digest(parser, args.go_tools[1])
    if system != "Linux" or machine not in ("x86_64", "aarch64"):
        print("no releases for this host. Run the normal installer.")
        return
    scheduled = args.scheduled or os.environ.get("GITHUB_JOB") == "scheduled"
    try:
        restore(Path.cwd(), args.archives, machine, scheduled, args.go_tools)
    except (OSError, KeyError, ValueError) as error:
        raise SystemExit(
            f"release-setup: cannot prepare tools ({type(error).__name__})\nhelp: check folder access and the pinned catalog"
        ) from None


if __name__ == "__main__":
    main(platform.system(), platform.machine())
