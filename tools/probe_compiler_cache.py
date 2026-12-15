"""Measure cold and restored compiler caches on one disposable Unix worker."""

import argparse
from contextlib import contextmanager, nullcontext
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from time import monotonic_ns
import tomllib

if __package__:
    from . import probe_build_reuse as branch
    from .probe_suite_timing import ROOT, make_checkout, run_bounded, run_git
else:
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import probe_build_reuse as branch
    from probe_suite_timing import ROOT, make_checkout, run_bounded, run_git

OUTPUT_LIMIT = 1024 * 1024
CACHE_LIMIT = 512 * 1024 * 1024
COMMAND_SECONDS = 20


def counts(stats):
    """Report actual Rust activity, ignoring unrelated language counters."""
    hits = stats["cache_hits"]["counts"].get("Rust", 0)
    misses = stats["cache_misses"]["counts"].get("Rust", 0)
    if any(type(n) is not int or n < 0 for n in (hits, misses)) or hits + misses == 0:
        raise ValueError("invalid or absent Rust counters")
    return hits, misses


def match(fresh, restored, original=None):
    """Require agreement and a sensitive control for a changed input."""
    if fresh == original:
        raise ValueError("the changed input did not affect the control")
    if restored != fresh:
        raise ValueError("restored build differs from the control")


def require_fault(code, diagnostic, binary_exists):
    """Accept only the planted compiler error with no installed binary."""
    lines = diagnostic.splitlines()
    if code != 1 or binary_exists or b"branch-build: Cargo exited with `101`" not in lines:
        raise ValueError("the installer did not report a Cargo failure")
    if lines.count(b"error: cache_fault") != 1:
        raise ValueError("expected one cache_fault error")


@contextmanager
def broken(source):
    """Plant a same-size error without changing the source modification time."""
    original = b"".join(branch.chunks(source, OUTPUT_LIMIT))
    info = source.stat()
    line, tail = original.split(b"\n", 1)
    fault = b'compile_error!("cache_fault");'
    if len(line) < len(fault):
        raise ValueError("first line too short")
    times = (info.st_atime_ns, info.st_mtime_ns)
    try:
        source.write_bytes(fault.ljust(len(line)) + b"\n" + tail)
        os.utime(source, ns=times)
        yield
    finally:
        source.write_bytes(original)
        os.utime(source, ns=times)


def change_version(crate):
    """Change only the local package version in the manifest and lock."""
    manifest = crate / "Cargo.toml"
    original = b"".join(branch.chunks(manifest, OUTPUT_LIMIT)).decode()
    version = tomllib.loads(original)["package"]["version"]
    old = f'name = "harness-runner"\nversion = "{version}"'
    new = 'name = "harness-runner"\nversion = "0.0.0-trial"'
    for path in (manifest, crate / "Cargo.lock"):
        text = b"".join(branch.chunks(path, OUTPUT_LIMIT)).decode()
        if text.count(old) != 1 or old == new:
            raise ValueError("expected one local package")
        path.write_text(text.replace(old, new))


def command(root, env, *args):
    """Run one private cache or archive command with bounded output."""
    result = run_bounded(args, OUTPUT_LIMIT, COMMAND_SECONDS, env, cwd=root)
    result.check_returncode()
    return result.stdout


@contextmanager
def server(root, cold):
    """Start a fresh local daemon for one build. Keep only the initial archive."""
    cache = root / "cache"
    # A stopped daemon can leave its socket behind. Use a fresh name each time.
    sock = Path(tempfile.mkdtemp(dir=root)) / "server.sock"
    archive = root / "cache.tar"
    settings = dict(SCCACHE_SERVER_UDS=str(sock), SCCACHE_CONF=str(root / "config"),
                    SCCACHE_DIR=str(cache), SCCACHE_CACHE_SIZE="256M", SCCACHE_DIRECT="false")
    env = dict(settings, PATH=os.environ["PATH"], HOME=str(root))
    if cache.exists() or sock.exists():
        raise ValueError("cache directory or socket already exists")
    if not cold:
        command(root, env, "tar", "-xf", "cache.tar")
    try:
        command(root, env, "sccache", "--start-server")
        if not sock.is_socket():
            raise ValueError("private cache socket missing")
        yield dict(settings, RUSTC_WRAPPER="sccache"), env
    finally:
        if sock.is_socket():
            command(root, env, "sccache", "--stop-server")
    if cold:
        command(root, env, "tar", "-cf", "cache.tar", "cache")
        if not 0 < archive.stat().st_size <= CACHE_LIMIT:
            raise ValueError("invalid cache size")
    shutil.rmtree(cache)


def measure(root, revision, phase, mode, tier="fast"):
    """Build in an empty target folder and report total and install times."""
    job = root / "job"
    start = monotonic_ns()
    cached = mode != "plain"
    context = server(root, mode == "cold") if cached else nullcontext(({"RUSTC_WRAPPER": ""}, None))
    digest = None
    hits = misses = install_ms = 0
    with context as (settings, env):
        settings["RUSTC_WORKSPACE_WRAPPER"] = ""
        try:
            binary, install_ms = branch.install(root / "source", job, tier, revision, settings)
        except subprocess.CalledProcessError as error:
            if phase != "fault":
                raise
            require_fault(error.returncode, error.stderr or b"", (job / "branch.build/bin/harness").exists())
        else:
            if phase == "fault":
                raise ValueError("the planted compiler fault passed")
            digest = branch.tool_hash(binary)
        if cached:
            data = command(root, env, "sccache", "--show-stats", "--stats-format=json")
            hits, misses = counts(json.loads(data)["stats"])
            if mode == "cold" and hits:
                raise ValueError("unexpected cold hit")
            if mode == "warm" and phase in ("repeat", "repair") and not hits:
                raise ValueError("no Rust hit on identical input")
    shutil.rmtree(job)
    elapsed = (monotonic_ns() - start) // 1_000_000
    print(json.dumps(dict(phase=phase, mode=mode, tier=tier, revision=revision, sha256=digest,
                          total_ms=elapsed, install_ms=install_ms, rust_hits=hits, rust_misses=misses,
                          archive_bytes=(root / "cache.tar").stat().st_size if cached else 0)),
          flush=True)
    return digest


def trial(root, case):
    """Compare two pairs and challenge the result with a changed input."""
    revision = run_git(ROOT, "rev-parse", "HEAD")
    crate = make_checkout(root, "source", revision)
    reference = None
    for phase, mode in (("fill", "cold"), ("repeat", "warm")):
        order = ["plain", mode]
        if (case == "lock") != (phase == "repeat"):
            order.reverse()
        values = {key: measure(root, revision, phase, key) for key in order}
        match(values["plain"], values[mode])
        if reference is not None:
            match(reference, values["plain"])
        reference = values["plain"]
    if case == "source":
        with broken(crate / "src/lib.rs"):
            for mode in ("plain", "warm"):
                measure(root, revision, "fault", mode)
        match(reference, measure(root, revision, "repair", "warm"))
    else:
        if case == "lock":
            change_version(crate)
        tier = "full" if case == "profile" else "fast"
        fresh = measure(root, revision, case, "plain", tier)
        match(fresh, measure(root, revision, case, "warm", tier), reference)
    print(f"verified {case} at {revision}", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("case", choices=["source", "lock", "profile"])
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="rust-", dir="/tmp") as work:
        trial(Path(work).resolve(), args.case)


if __name__ == "__main__":
    main()
