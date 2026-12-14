"""Compare sccache with a local C++ compiler. Use a disposable Unix worker."""

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
from contextlib import contextmanager
from pathlib import Path

# Isolated mode omits the trusted script directory.
sys.path.insert(0, str(Path(__file__).resolve().parent))
from bounded_output import run_bounded
from ci_tools import chunks

MAX_OBJECT = 1024 * 1024
MAX_OUTPUT = 128 * 1024
COMMAND_SECONDS = 15


def hits(report, direct):
    """Count hits only when the server confirms the requested mode."""
    try:
        if report["use_preprocessor_cache_mode"] is not direct:
            raise ValueError("unexpected preprocessor cache mode")
        counts = report["stats"]["cache_hits"]["counts"]
    except (KeyError, TypeError) as error:
        raise ValueError("missing cache statistics") from error
    if not isinstance(counts, dict) or any(
        type(n) is not int or n < 0 for n in counts.values()
    ):
        raise ValueError("invalid hit counts")
    return sum(counts.values())


def require_change(previous, current):
    if not previous or not current or previous == current:
        raise ValueError("the uncached control did not change")


def require_hit(before, after):
    if after != before + 1:
        raise ValueError("expected one cache hit on the repeated compile")


def detected(result, made_object):
    return (
        result.returncode > 0
        and b"native_cache_fault" in result.stderr
        and not made_object
    )


def trial(root, compiler, direct):
    env = {
        "PATH": os.environ["PATH"],
        "HOME": str(root),
        "TMPDIR": str(root),
        "SCCACHE_CONF": str(root / "config"),
        "SCCACHE_DIR": str(root / "cache"),
        "SCCACHE_DIRECT": str(direct).lower(),
    }

    def call(*args, cwd=root, check=True):
        result = run_bounded(
            args, MAX_OUTPUT, COMMAND_SECONDS, env, cwd=cwd, diagnostic=not check
        )
        if check:
            result.check_returncode()
        return result

    def count():
        stats = call("sccache", "--show-stats", "--stats-format=json")
        return hits(json.loads(stats.stdout), direct)

    def build(folder, source, cached, fault=False):
        obj = folder / "result.o"
        obj.unlink(missing_ok=True)
        args = [compiler, "-c", source, "-o", obj]
        if cached:
            args.insert(0, "sccache")
        result = call(*args, cwd=folder, check=not fault)
        if fault:
            return detected(result, obj.exists())
        data = b"".join(chunks(obj, MAX_OBJECT))
        if not data:
            raise ValueError("empty object")
        return data

    mismatches = []

    def compare(folder, path, case, repeat=False):
        plain = build(folder, path, False)
        before = count() if repeat else None
        if plain != build(folder, path, True):
            mismatches.append(case)
        if repeat:
            require_hit(before, count())
        return plain

    @contextmanager
    def server(name):
        sock = root / name
        env["SCCACHE_SERVER_UDS"] = str(sock)
        try:
            call("sccache", "--start-server")
            if not sock.is_socket():
                raise ValueError("private server socket missing")
            yield
        finally:
            if sock.is_socket():
                call("sccache", "--stop-server")

    with server("server.sock"):
        for name in ("one", "two"):
            folder = root / name
            folder.mkdir()
            source = folder / "unit.cpp"
            source.write_text('#include "value.h"\nconst char *unit = __FILE__;\n')
            header = folder / "value.h"
            header.write_text("const char *file = __FILE__; int value = 7;\n")
            relative = source.name
            absolute = compare(folder, source, f"{name}/absolute")
            original = compare(folder, relative, f"{name}/relative")
            require_change(absolute, original)
            compare(folder, relative, f"{name}/repeat", repeat=True)
        initial = header.read_bytes()
        stamp = header.stat()
        header.write_text("const char *file = __FILE__; int value = 9;\n")
        os.utime(header, ns=(stamp.st_atime_ns, stamp.st_mtime_ns))
        changed = header.stat()
        if (stamp.st_size, stamp.st_mtime_ns) != (changed.st_size, changed.st_mtime_ns):
            raise ValueError("could not preserve header size and modification time")
        require_change(original, compare(folder, relative, "edit/relative"))
        require_change(absolute, compare(folder, source, "edit/absolute"))
        header.write_text("#error native_cache_fault\n")
        if not build(folder, relative, False, fault=True):
            raise ValueError("control missed the planted failure")
        if not build(folder, relative, True, fault=True):
            mismatches.append("fault")
        first_hits = count()

    if mismatches:
        print(f"8 object comparisons, 1 planted error, {first_hits} total hits")
        return mismatches

    # A new socket prevents a final request from reaching the first server.
    header.write_bytes(initial)
    with server("repair.sock"):
        if build(folder, relative, False) != original:
            raise ValueError("the repaired control differs from the original")
        before = count()
        if before:
            raise ValueError("unexpected hit before the repair")
        if build(folder, relative, True) != original:
            mismatches.append("repair")
        after = count()
        if not mismatches:
            require_hit(before, after)
        print(f"9 object comparisons, 1 planted error, {first_hits + after} total hits")
        return mismatches


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compiler", default="c++")
    parser.add_argument(
        "--direct", action="store_true", help="enable preprocessor caching"
    )
    args = parser.parse_args()
    compiler = shutil.which(args.compiler)
    if compiler is None:
        parser.error(
            "CACHE-02 missing C++ compiler\nhelp: set `--compiler` to an installed compiler"
        )
    try:
        with tempfile.TemporaryDirectory(dir="/tmp") as work:
            failures = trial(
                Path(work).resolve(), os.path.abspath(compiler), args.direct
            )
    except (ValueError, OSError, subprocess.SubprocessError, RecursionError):
        print(
            "CACHE-02 incomplete trial\nhelp: check the compiler, `sccache` and trial limits",
            file=sys.stderr,
        )
        return 2
    if failures:
        print(
            "CACHE-01 mismatch in",
            ", ".join(f"`{case}`" for case in failures),
            file=sys.stderr,
        )
        print(
            "help: reject this mode and compare with the uncached compiler",
            file=sys.stderr,
        )
        return 1
    print("Both repeats and the repair hit. All controls matched.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
