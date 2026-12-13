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
    end = monotonic() + timeout_seconds
    data = bytearray()
    with selectors.DefaultSelector() as selector, subprocess.Popen(
        arguments, env=environment, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL
    ) as process:
        try:
            selector.register(process.stdout, selectors.EVENT_READ)
            while True:
                left = end - monotonic()
                if left <= 0 or not selector.select(left):
                    raise subprocess.TimeoutExpired(arguments, timeout_seconds)
                part = os.read(process.stdout.fileno(), min(CHUNK_BYTES, limit_bytes + 1 - len(data)))
                if not part:
                    break
                data.extend(part)
                if len(data) > limit_bytes:
                    raise OutputTooLarge(limit_bytes)
            if process.wait(timeout=end - monotonic()):
                raise subprocess.CalledProcessError(process.returncode, arguments)
        finally:
            if process.poll() is None:
                process.kill()
    return data
