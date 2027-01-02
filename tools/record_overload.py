"""Exercise one trusted, terminating local callback with a bounded arrival stream."""
from dataclasses import asdict, dataclass

from record_load import serve_arrivals


@dataclass(frozen=True)
class Load:
    operation: str
    host: str
    build: str
    seed: int
    count: int
    period_us: int
    deadline_us: int
    dispatch_limit_us: int


def schedule(spec):
    step = spec.period_us
    span = spec.count * step
    if not (1 <= spec.count <= 4000 and step > 0 and step % 2 == 0
            and 4 * span <= 60000000 and spec.deadline_us > 0
            and spec.dispatch_limit_us >= 0):
        raise ValueError("use a bounded workload and an even period in microseconds")
    return [*range(0, span, step), *range(span, 2 * span, step // 2),
            *range(2 * span, 4 * span, step)]


def windows(arrivals, events, span):
    """Integrate worker occupancy and the pending queue across phase boundaries."""
    result = []
    for left in range(0, span * 4, span):
        right = left + span
        changes = []
        busy = waiting = 0
        for i, dispatch, queued, elapsed, _ in events:
            entered = arrivals[i] + dispatch
            started = entered + queued
            end = arrivals[i] + elapsed
            busy += max(0, min(right, end) - max(left, started))
            first, last = max(left, entered), min(right, started)
            if first < last:
                waiting += last - first
                changes.extend([(first, 1), (last, -1)])
        peak = active = 0
        for _, change in sorted(changes):
            active += change
            peak = max(active, peak)
        result.append([busy, waiting, peak])
    return result


def snapshot(revision, spec, answer, generation):
    """Read the fixture's monotonically increasing restart counter on both sides."""
    arrivals = schedule(spec)
    before = generation()
    if type(before) is not int or before < 0:
        raise ValueError("provide a restart counter")
    events, active, _, _ = serve_arrivals(spec, answer, arrivals)
    after = generation()
    if active or type(after) is not int or after < before:
        raise ValueError("incomplete worker history")
    samples = windows(arrivals, events, spec.count * spec.period_us)
    return dict(revision=revision, ready=True, complete=True, restarts=after - before,
                load=dict(**asdict(spec), resources=["worker"]), events=events,
                meters=[dict(name="worker", slots=1, samples=samples)])
