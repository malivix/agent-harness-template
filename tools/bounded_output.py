"""Read the complete output from one local process or fail without returning a prefix."""

import os
import selectors
import subprocess
from time import monotonic

CHUNK_BYTES = 64 * 1024


class OutputTooLarge(ValueError):
    """The process wrote more bytes than the caller can accept."""


def read_output(arguments, limit_bytes, timeout_seconds, environment=None):
    """Read a bounded pipe. The same deadline covers silence, output and process exit."""
    result = run_bounded(arguments, limit_bytes, timeout_seconds, environment)
    result.check_returncode()
    return result.stdout


def run_bounded(
    arguments, limit_bytes, timeout_seconds, environment=None, *, cwd=None, diagnostic=False, stdin=None
):
    """Keep only the selected pipe. Preserve a failed exit for diagnostic checks."""
    output = subprocess.DEVNULL if diagnostic else subprocess.PIPE
    error = subprocess.PIPE if diagnostic else subprocess.DEVNULL
    end = monotonic() + timeout_seconds
    data = bytearray()
    with selectors.DefaultSelector() as selector, subprocess.Popen(
        arguments, env=environment, cwd=cwd, stdin=stdin, stdout=output, stderr=error
    ) as process:
        pipe = process.stderr if diagnostic else process.stdout
        try:
            selector.register(pipe, selectors.EVENT_READ)
            while True:
                left = end - monotonic()
                if left <= 0 or not selector.select(left):
                    raise subprocess.TimeoutExpired(arguments, timeout_seconds)
                part = os.read(pipe.fileno(), min(CHUNK_BYTES, limit_bytes + 1 - len(data)))
                if not part:
                    break
                data.extend(part)
                if len(data) > limit_bytes:
                    raise OutputTooLarge(limit_bytes)
            code = process.wait(timeout=end - monotonic())
        finally:
            if process.poll() is None:
                process.kill()
    return subprocess.CompletedProcess(arguments, code, None if diagnostic else data, data if diagnostic else None)
