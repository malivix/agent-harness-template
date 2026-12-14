"""Compare sccache with a local C++ compiler. Use a disposable Unix worker."""

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path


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
    sock = root / "server.sock"
    env = {
        "PATH": os.environ["PATH"],
        "HOME": str(root),
        "TMPDIR": str(root),
        "SCCACHE_CONF": str(root / "config"),
        "SCCACHE_DIR": str(root / "cache"),
        "SCCACHE_SERVER_UDS": str(sock),
        "SCCACHE_DIRECT": str(direct).lower(),
    }

    def call(*args, cwd=root, check=True):
        return subprocess.run(
            args, cwd=cwd, env=env, capture_output=True, check=check, timeout=15
        )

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
        data = obj.read_bytes()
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

    call("sccache", "--start-server")
    if not sock.is_socket():
        raise ValueError("private server socket missing")
    try:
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
        stamp = header.stat()
        header.write_text(header.read_text().replace("7", "9"))
        os.utime(header, ns=(stamp.st_atime_ns, stamp.st_mtime_ns))
        require_change(original, compare(folder, relative, "edit/relative"))
        require_change(absolute, compare(folder, source, "edit/absolute"))
        header.write_text("#error native_cache_fault\n")
        if not build(folder, relative, False, fault=True):
            raise ValueError("control missed the planted failure")
        if not build(folder, relative, True, fault=True):
            mismatches.append("fault")
        print(f"8 object comparisons, 1 planted error, {count()} total hits")
        return mismatches
    finally:
        call("sccache", "--stop-server")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compiler", default="c++")
    parser.add_argument(
        "--direct", action="store_true", help="enable preprocessor caching"
    )
    args = parser.parse_args()
    compiler = shutil.which(args.compiler)
    if compiler is None:
        parser.error("C++ compiler missing")
    try:
        with tempfile.TemporaryDirectory(dir="/tmp") as work:
            failures = trial(
                Path(work).resolve(), os.path.abspath(compiler), args.direct
            )
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        print(
            f"Incomplete trial. Check the compiler and sccache. {error}",
            file=sys.stderr,
        )
        return 2
    if failures:
        print("Mismatch in", ", ".join(failures))
        return 1
    print("Both repeated compiles hit. All controls matched.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
