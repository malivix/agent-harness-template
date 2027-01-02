"""Open arrivals to a bounded, in-process synthetic service with one worker."""
from concurrent.futures import ThreadPoolExecutor
from dataclasses import asdict, dataclass
from os import sched_yield
from threading import Lock
from time import monotonic_ns


@dataclass(frozen=True)
class Workload:
    operation: str
    host: str
    build: str
    seed: int
    count: int
    period_us: int
    window_us: int
    dispatch_limit_us: int
    p95_us: int | None = None
    p99_us: int | None = None
    minimum_per_s: int | None = None


def serve_arrivals(spec, answer, arrivals):
    # Independently integrate admitted work, including time in the worker queue.
    lock = Lock()
    area = active = previous = 0

    def change(delta):
        nonlocal area, active, previous
        with lock:
            now = (monotonic_ns() - origin) // 1000
            area += (now - previous) * active
            active += delta
            previous = now
            return now

    def serve(i, due, entered):
        started = (monotonic_ns() - origin) // 1000
        valid = answer(i, spec.seed)
        end = change(-1)
        if type(valid) is not bool:
            raise ValueError("the fixture must validate every reply")
        return [i, entered - due, started - entered, end - due, valid]

    with ThreadPoolExecutor(max_workers=1) as pool:
        pool.submit(lambda: None).result()
        origin = monotonic_ns()
        jobs = []
        for i, due in enumerate(arrivals):
            if i:
                while monotonic_ns() - origin < due * 1000:
                    sched_yield()
            entered = change(1)
            if entered - due > spec.dispatch_limit_us:
                raise ValueError("the load generator stalled")
            jobs.append(pool.submit(serve, i, due, entered))
        events = [job.result() for job in jobs]
    return events, active, previous, area


def _run(spec, answer, pair, steady):
    arrivals = range(0, spec.count * spec.period_us, spec.period_us)
    events, active, previous, area = serve_arrivals(spec, answer, arrivals)
    run = dict(pair=pair, complete=True, events=events)
    if steady:
        if active or previous >= spec.window_us:
            raise ValueError("the steady window must contain every completion")
        run["flow"] = dict(steady=True, active_us=area,
                           window_us=spec.window_us, finished=len(events))
    return run


def record(revision, workload, answer, *, previous=None, pairs=1, steady=False):
    """Use only terminating, stateless test callbacks accepting (index, seed)."""
    if not (1 <= workload.count <= 100000 and 0 < workload.period_us
            and (workload.count - 1) * workload.period_us < workload.window_us <= 60000000):
        raise ValueError("use a bounded interval containing all scheduled arrivals")
    if pairs != 1 and not 5 <= pairs <= 40:
        raise ValueError("use a single run or five to forty repetitions")
    if previous is None:
        previous = {}
    if not isinstance(previous, dict) or revision in previous or len(previous) > 4:
        raise ValueError("use one callback per distinct revision")
    if (len(previous) + 1) * pairs * workload.count > 100000:
        raise ValueError("reduce the number of requests")
    head = dict(revision=revision, runs=[])
    bases = [dict(revision=rev, runs=[]) for rev in previous]
    plan = [*zip(bases, previous.values()), (head, answer)]
    for pair in range(1, pairs+1):
        for series, service in (plan if pair % 2 else reversed(plan)):
            series["runs"].append(_run(workload, service, pair, steady))
    return dict(format=1, producer="local_worker", version="1", complete=True,
                **asdict(workload), head=head, bases=bases)
