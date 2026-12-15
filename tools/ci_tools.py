"""Restore Rust or Go pack tools before the normal installer. Python 3.11+, Linux or macOS."""

import argparse
import errno
import hashlib
import json
import os
import platform
import re
import stat
import subprocess
import sys
import tempfile
from pathlib import Path

import tomllib

# Isolated mode omits the trusted script directory. Load its pipe reader.
sys.path.insert(0, str(Path(__file__).resolve().parent))
from bounded_output import CHUNK_BYTES, read_output

MAX_PINS = 1024 * 1024
MAX_EXECUTABLE = 128 * 1024 * 1024
MAX_COMPILER_REPORT = 16 * 1024
COMPILER_SECONDS = 10
TOOLS = ("cargo-deny", "cargo-llvm-cov", "cargo-nextest")
GO_TOOLS = ("golangci-lint", "gotestsum", "govulncheck")
MAX_GO_BUILD = 128 * 1024
BUILD_ERRORS = (
    OSError,
    ValueError,
    TypeError,
    KeyError,
    RecursionError,
    subprocess.SubprocessError,
)


def chunks(source, limit):
    """Refuse special files and growth past the limit after opening."""
    flags = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK
    with os.fdopen(os.open(source, flags), "rb") as src:
        info = os.fstat(src.fileno())
        if not stat.S_ISREG(info.st_mode) or info.st_size > limit:
            raise ValueError(f"expected a regular file up to {limit} bytes")
        left = limit
        while part := src.read(min(left + 1, CHUNK_BYTES)):
            left -= len(part)
            if left < 0:
                raise ValueError(f"file grew past {limit} bytes")
            yield part


def tool_hash(path):
    digest = hashlib.sha256()
    for part in chunks(path, MAX_EXECUTABLE):
        digest.update(part)
    return digest.hexdigest()


def copy_tool(source, dest):
    """Hash the private copy and make a fresh installer record for it."""
    target = dest / "bin" / source.name
    with target.open("xb") as out:
        for part in chunks(source, MAX_EXECUTABLE):
            out.write(part)
    value = tool_hash(target)
    (dest / "sha256" / source.name).write_text(value + "\n")
    target.chmod(0o755)
    return value


def read_go_report(arguments, limit):
    """Use the selected compiler without fetching a toolchain or loading user flags."""
    allowed = ("HOME", "PATH", "GOTOOLCHAIN", "GOPATH", "GOMODCACHE")
    environment = {name: os.environ[name] for name in allowed if name in os.environ}
    environment.update(GOENV="off", GOPROXY="off", GOWORK="off", GOTELEMETRY="off")
    return read_output(
        ["go", "version", *arguments], limit, COMPILER_SECONDS, environment
    ).decode()


def check_go_build(program, pin, compiler):
    """Check trusted build inputs before issuing a pin. Never inspect unverified cache metadata."""
    report = read_go_report(["-m", "-json", str(program.absolute())], MAX_GO_BUILD)
    info = json.loads(report)
    if not isinstance(info, dict) or not isinstance(info.get("Main"), dict):
        raise TypeError("missing Go module information")
    module = info["Main"]
    settings = {}
    for entry in info["Settings"]:
        if not isinstance(entry, dict) or entry["Key"] in settings:
            raise ValueError("invalid or duplicate Go build setting")
        settings[entry["Key"]] = entry.get("Value")
    package = pin.get("package", program.name)
    built = f"go version {info['GoVersion']} {settings['GOOS']}/{settings['GOARCH']}"
    if not (
        isinstance(package, str)
        and info["Path"] == package
        and (package == module["Path"] or package.startswith(module["Path"] + "/"))
        and module["Version"] == "v" + pin["version"]
        and "Replace" not in module
        and compiler.strip() == built
    ):
        raise ValueError(
            f"{program.name} does not match the Go package, version or compiler"
        )


def read_rust_report():
    allowed = ("HOME", "PATH", "RUSTUP_HOME", "RUSTUP_TOOLCHAIN")
    environment = {name: os.environ[name] for name in allowed if name in os.environ}
    return read_output(
        ["rustc", "-vV"], MAX_COMPILER_REPORT, COMPILER_SECONDS, environment
    ).decode()


def stage(folder, dest, pack, is_fingerprinting, *, pins=None):
    if pins is None:
        pins = b"".join(chunks(Path("harness/tools.toml"), MAX_PINS))
    rows = tomllib.loads(pins.decode())["tool"]
    if pack == "go":
        tools, kind, recipe = GO_TOOLS, "go", "go-pack-install-v1"
    else:
        tools, kind, recipe = TOOLS, "cargo", "rust-pack-cargo-install-locked-v1"
    for key in tools:
        row = rows.get(key) if isinstance(rows, dict) else None
        if not isinstance(row, dict):
            raise TypeError("missing pack tool table")
        if row.get("install", "cargo") != kind or "url" in row:
            raise ValueError(f"expected {kind} tool pins")
    compiler = (
        read_go_report([], MAX_COMPILER_REPORT) if pack == "go" else read_rust_report()
    )
    (dest / "bin").mkdir()
    (dest / "sha256").mkdir()
    digests = {key: copy_tool(folder / key, dest) for key in tools}
    if pack == "go" and is_fingerprinting:
        for key in tools:
            check_go_build(dest / "bin" / key, rows[key], compiler)
    identity = [
        recipe,
        platform.system(),
        platform.machine(),
        compiler,
        hashlib.sha256(pins).hexdigest(),
        digests,
    ]
    pin = hashlib.sha256(json.dumps(identity, sort_keys=True).encode()).hexdigest()
    return pin, digests


def publish_image(store, work, pin, digests):
    """Cooperating builders only add complete objects and nonempty directories."""
    objects = store / "objects"
    objects.mkdir(exist_ok=True)
    if not stat.S_ISDIR(objects.lstat().st_mode):
        raise ValueError("invalid objects directory")
    ready = work / "image"
    ready.mkdir()
    for key, digest in digests.items():
        source = work / "bin" / key
        source.chmod(0o444)
        object_path = objects / digest
        try:
            os.link(source, object_path)
        except FileExistsError:
            if (
                stat.S_IMODE(object_path.lstat().st_mode) != 0o444
                or tool_hash(object_path) != digest
            ):
                raise ValueError("conflicting object") from None
        os.link(object_path, ready / key)
    ready.chmod(0o755)
    target = store / pin
    if not os.path.lexists(target):
        try:
            ready.rename(target)
            return
        except OSError as error:
            if error.errno not in (errno.EEXIST, errno.ENOTEMPTY):
                raise
    # A previous build or a concurrent writer must have made the same image.
    if not stat.S_ISDIR(target.lstat().st_mode):
        raise ValueError("invalid image directory")
    remaining_names = set(digests)
    with os.scandir(target) as entries:
        for entry in entries:
            if entry.name not in remaining_names:
                raise ValueError("unexpected image entry")
            remaining_names.remove(entry.name)
            if not os.path.samestat(
                entry.stat(follow_symlinks=False), (ready / entry.name).lstat()
            ):
                raise ValueError("conflicting image")
    if remaining_names:
        raise ValueError("incomplete image")


def stage_image(folder, store, pack):
    try:
        if not store.is_absolute() or not stat.S_ISDIR(store.lstat().st_mode):
            raise ValueError("invalid store")
        with tempfile.TemporaryDirectory(dir=store) as work:
            pin, digests = stage(folder, Path(work), pack, True)
            publish_image(store, Path(work), pin, digests)
    except BUILD_ERRORS as error:
        raise SystemExit(
            f"tool-stage: cannot stage the {pack} image ({type(error).__name__})\n"
            "help: check the build and use an absolute store with hard links and no conflicts"
        ) from None
    print(pin)


def miss(reason, required_digest):
    if required_digest is not None:
        raise SystemExit(
            f"tool-image: required restore failed (`{reason}`)\n"
            "help: check the worker image, compiler and trusted digest"
        )
    print(f"tool cache miss ({reason}). Run the normal installer.")


def check_digest(parser, expected):
    if not re.fullmatch("[0-9a-f]{64}", expected):
        parser.error("use the SHA-256 from the trusted build")


def verified_copy(folder, dest, pack, expected, *, pins=None, required=None):
    """Only publish dest on success. A miss can leave unverified files there."""
    try:
        actual, _ = stage(folder, dest, pack, False, pins=pins)
    except BUILD_ERRORS as error:
        miss(type(error).__name__, required)
        return False
    if actual != expected:
        miss("digest", required)
        return False
    return True


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pack", choices=("rust", "go"), default="rust")
    parser.add_argument(
        "folder", type=Path, help="directory with the three pack executables"
    )
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument(
        "--fingerprint", action="store_true", help="print the trusted build digest"
    )
    mode.add_argument(
        "--stage",
        type=Path,
        metavar="STORE",
        help="stage a trusted build and print its digest",
    )
    mode.add_argument("--expect", help="restore only this independently pinned digest")
    mode.add_argument("--require", help="require a restore with this pinned digest")
    args = parser.parse_args()
    if args.stage is not None:
        stage_image(args.folder, args.stage, args.pack)
        return
    expected = args.require if args.require is not None else args.expect
    if expected is not None:
        check_digest(parser, expected)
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
        name = "Go" if args.pack == "go" else "Rust"
        if args.fingerprint:
            try:
                actual, _ = stage(args.folder, dest, args.pack, True)
            except BUILD_ERRORS as error:
                raise SystemExit(
                    f"tool-fingerprint: cannot fingerprint the {name} pack tools ({error})\n"
                    "help: check the pins, compiler and files"
                ) from None
            print(actual)
        elif verified_copy(
            args.folder, dest, args.pack, expected, required=args.require
        ):
            dest.rename(state / "tools")
            print(f"restored three {name} pack tools. Run the normal installer.")


if __name__ == "__main__":
    main()
