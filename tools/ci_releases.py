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
from pathlib import Path

import tomllib

# With -I, load helpers only from the pinned template.
sys.path.insert(0, str(Path(__file__).resolve().parent))
from bounded_output import read_output
from ci_tools import MAX_EXECUTABLE, MAX_PINS, chunks, copy_tool

MAX_ARCHIVE = 16 * 1024 * 1024
SECONDS = 15


class RejectedRelease(ValueError):
    """Fixed diagnostic safe for a CI log."""


def catalog():
    return tomllib.loads(Path(__file__).resolve().with_suffix(".toml").read_text())


def matches(key, row, release):
    if not isinstance(row, dict):
        return False
    expected = {"version": release["version"], "source": release["source"]}
    args = ["llvm-cov", "--version"] if key == "cargo-llvm-cov" else ["--version"]
    if "version_args" in row or key == "cargo-llvm-cov":
        expected["version_args"] = args
    if "install" in row:
        expected["install"] = "cargo"
    return row == expected


def fetch(release, package, folder):
    name = package["file"]
    if folder is not None:
        return b"".join(chunks(folder / name, MAX_ARCHIVE))
    url = f"{release['source']}/releases/download/{release['tag']}/{name}"
    return read_output(
        [
            "curl",
            "-q",
            "--fail",
            "--silent",
            "--location",
            "--max-redirs",
            "5",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "5",
            "--max-time",
            str(SECONDS),
            url,
        ],
        MAX_ARCHIVE,
        SECONDS,
        {"PATH": os.environ["PATH"]},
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


def restore(root, folder, arch, scheduled):
    state = root / ".harness"
    if state.is_symlink() or os.path.lexists(state / "tools"):
        raise SystemExit(
            "use a fresh checkout without a linked .harness or existing tools"
        )
    try:
        pins = b"".join(chunks(root / "harness/tools.toml", MAX_PINS))
        rows = tomllib.loads(pins.decode()).get("tool")
    except (OSError, ValueError):
        raise SystemExit("check harness/tools.toml and its size") from None
    if not isinstance(rows, dict):
        raise SystemExit("expected a tool table in harness/tools.toml")
    state.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=state) as work:
        staging = Path(work) / "tools"
        (staging / "bin").mkdir(parents=True)
        (staging / "sha256").mkdir()

        def prepare(item):
            key, release = item
            if key == "lychee" and not scheduled:
                return None
            if key not in rows:
                return None
            if not matches(key, rows[key], release) or arch not in release:
                print(f"{key} release miss (pin or target)")
                return None
            package = release[arch]
            try:
                data = fetch(release, package, folder)
                unpack(data, package, Path(work) / key)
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
                raise SystemExit(f"{key} changed during staging")
        if ready:
            staging.rename(state / "tools")
        print(f"staged {len(ready)} releases. Run the normal installer.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--archives", type=Path, help="read only local release archives")
    mode.add_argument(
        "--download", action="store_true", help="fetch from GitHub with curl"
    )
    parser.add_argument("--scheduled", action="store_true", help="also stage Lychee")
    args = parser.parse_args()
    if platform.system() != "Linux" or platform.machine() not in ("x86_64", "aarch64"):
        print("no releases for this host. Run the normal installer.")
        return
    scheduled = args.scheduled or os.environ.get("GITHUB_JOB") == "scheduled"
    restore(Path.cwd(), args.archives, platform.machine(), scheduled)


if __name__ == "__main__":
    main()
