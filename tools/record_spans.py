"""Record explicit in-process fixture calls on one monotonic clock."""
import ast
from contextlib import contextmanager
from dataclasses import dataclass
from threading import Lock
from time import monotonic_ns


def source_links(sources):
    """Literal trace.client("caller", "peer", parent) in known fixture sources."""
    links = set()
    for source in sources:
        parsed = ast.parse(source)
        direct = set()
        for node in ast.walk(parsed):
            if not isinstance(node, ast.Call) or not isinstance(node.func, ast.Attribute):
                continue
            receiver = node.func.value
            if not isinstance(receiver, ast.Name) or receiver.id != "trace":
                if node.func.attr == "client":
                    return None
                continue
            direct.add(receiver)
            if node.func.attr in ("entry", "consumer"):
                continue
            if node.func.attr != "client":
                return None
            if len(node.args) != 3 or node.keywords:
                return None
            if not all(isinstance(a, ast.Constant) and type(a.value) is str for a in node.args[:2]):
                return None
            links.add((node.args[0].value, node.args[1].value))
        # An escaped receiver or bound method could be called elsewhere.
        if any(isinstance(n, ast.Name) and n.id == "trace" and n not in direct
               for n in ast.walk(parsed)):
            return None
    return sorted(links)


@dataclass(frozen=True)
class Context:
    recording: object
    trace: int
    span: int


class Recording:
    def __init__(self):
        self.lock = Lock()
        self.spans = []
        self.started = 0
        self.failed = False

    def entry(self, service):
        return self._span("entry", service, None, None)

    def client(self, caller, recipient, parent):
        return self._span("client", caller, recipient, parent)

    def consumer(self, caller, recipient, parent):
        return self._span("consumer", caller, recipient, parent)

    @contextmanager
    def _span(self, kind, caller, recipient, parent):
        with self.lock:
            self.started += 1
            key = self.started
        if parent is not None and parent.recording is not self:
            raise ValueError("use a parent from this run")
        context = Context(self, parent.trace if parent else key, key)
        begin = monotonic_ns() // 1000
        try:
            yield context
        except BaseException:
            with self.lock:
                self.failed = True
            raise
        end = monotonic_ns() // 1000
        if end <= begin:
            raise ValueError("the clock cannot resolve this interval")
        with self.lock:
            self.spans.append([context.trace,key,kind,parent.span if parent else None,
                               caller,recipient,begin,end])


def record(workload, slow_us, seed, fixtures, sources, *, head):
    """Each trusted fixture must join all its work before returning."""
    if not isinstance(fixtures, dict) or head not in fixtures or not 2 <= len(fixtures) <= 5:
        raise ValueError("supply the current fixture and each distinct base")
    snapshots = {}
    for revision, run in fixtures.items():
        trace = Recording()
        run(trace)
        if trace.failed or trace.started == 0 or trace.started != len(trace.spans):
            raise ValueError("the recording did not finish")
        code = source_links(sources[revision]) if revision in sources else None
        snapshots[revision] = dict(revision=revision, complete=True, full=True, count=trace.started,
                                   workload=workload, seed=seed, slow_us=slow_us,
                                   code=code, spans=trace.spans)
    return dict(format=1, producer="local_spans", version="1", complete=True,
                head=snapshots.pop(head), bases=list(snapshots.values()))
