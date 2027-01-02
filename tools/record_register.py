"""Record calls against trusted, freshly created, zero-initialized test registers."""
import re
from threading import Lock


def _integer(value):
    if type(value) is not int or not -(2 ** 63) <= value < 2 ** 63:
        raise ValueError("Expected a signed 64-bit integer")
    return value


class _Client:
    def __init__(self, read, write):
        self._read = read
        self._write = write
        self._lock = Lock()
        self._closed = False
        self._clock = 0
        self._events = []

    def _invoke(self, key, kind, value=None):
        with self._lock:
            if self._closed:
                raise ValueError("Recording closed")
            self._clock += 1
            start = self._clock
        if not re.fullmatch(r"[a-zA-Z0-9_]{1,128}", key):
            raise ValueError("Expected a public key label")
        if kind == "read":
            value = _integer(self._read(key))
        elif self._write(key, _integer(value)) is not None:
            raise ValueError("Write must return None on success or raise on failure")
        with self._lock:
            self._clock += 1
            self._events.append([start, self._clock, key, kind, value])
        return value

    def write(self, key, value):
        self._invoke(key, "write", value)

    def read(self, key):
        return self._invoke(key, "read")

    def finish(self):
        with self._lock:
            self._closed = True
            if not self._events or self._clock != 2 * len(self._events):
                raise ValueError("Missing or unfinished operations")
            return sorted(self._events)


def record(revision, read, write, exercise):
    """The workload must join all its workers and use only this client."""
    client = _Client(read, write)
    exercise(client)
    events = client.finish()
    return dict(revision=revision, ready=True, complete=True, initial=0,
                count=len(events), events=events)
