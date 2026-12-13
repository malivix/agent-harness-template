"""Restore Rust pack tools before the normal installer. Python 3.11+, Linux or macOS."""

import argparse
import hashlib
import json
import os
import platform
import re
import shutil
import stat
import subprocess
import tempfile
from pathlib import Path

import tomllib

TOOLS = ("cargo-deny", "cargo-llvm-cov", "cargo-nextest")


def copy_tool(source, dest):
    """Hash the private copy and make a fresh installer record for it."""
    with os.fdopen(
        os.open(source, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK), "rb"
    ) as src:
        if not stat.S_ISREG(os.fstat(src.fileno()).st_mode):
            raise ValueError("expected a regular file")
        target = dest / "bin" / source.name
        with target.open("xb") as out:
            shutil.copyfileobj(src, out)
    with target.open("rb") as saved:
        digest = hashlib.file_digest(saved, "sha256").hexdigest()
    (dest / "sha256" / source.name).write_text(digest + "\n")
    target.chmod(0o755)
    return digest


def stage(folder, dest):
    pins = Path("harness/tools.toml").read_bytes()
    rows = tomllib.loads(pins.decode())["tool"]
    for key in TOOLS:
        row = rows.get(key) if isinstance(rows, dict) else None
        if not isinstance(row, dict):
            raise TypeError("missing Rust pack tool table")
        if row.get("install", "cargo") != "cargo" or "url" in row:
            raise ValueError("expected the Rust pack Cargo pins")
    compiler = subprocess.check_output(["rustc", "-vV"], text=True, timeout=10)
    (dest / "bin").mkdir()
    (dest / "sha256").mkdir()
    identity = [
        "rust-pack-cargo-install-locked-v1",
        platform.system(),
        platform.machine(),
        compiler,
        hashlib.sha256(pins).hexdigest(),
        {key: copy_tool(folder / key, dest) for key in TOOLS},
    ]
    return hashlib.sha256(json.dumps(identity, sort_keys=True).encode()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "folder", type=Path, help="directory with the three Cargo executables"
    )
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument(
        "--fingerprint", action="store_true", help="print the trusted build digest"
    )
    mode.add_argument("--expect", help="restore only this independently pinned digest")
    args = parser.parse_args()
    if args.expect is not None and not re.fullmatch("[0-9a-f]{64}", args.expect):
        parser.error("use the SHA-256 from the trusted build")
    state = Path(".harness")
    if not args.fingerprint:
        if state.is_symlink() or os.path.lexists(state / "tools"):
            raise SystemExit(
                "use a fresh checkout without a linked .harness or existing tools"
            )
        state.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=None if args.fingerprint else state) as work:
        dest = Path(work) / "staged"
        dest.mkdir()
        try:
            actual = stage(args.folder, dest)
        except (
            OSError,
            ValueError,
            TypeError,
            KeyError,
            subprocess.SubprocessError,
        ) as error:
            if args.fingerprint:
                raise SystemExit(
                    f"cannot fingerprint the Rust pack tools: {error}. Check the pins, compiler and files."
                ) from None
            print(
                f"tool cache miss ({type(error).__name__}). Run the normal installer."
            )
            return
        if args.fingerprint:
            print(actual)
        elif actual == args.expect:
            dest.rename(state / "tools")
            print("restored three Rust pack tools. Run the normal installer.")
        else:
            print("tool cache miss (digest). Run the normal installer.")


if __name__ == "__main__":
    main()
