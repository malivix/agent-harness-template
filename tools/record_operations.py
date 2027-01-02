"""Aggregate completed local observations. No connections, wall clocks or live actions."""
import re
from bisect import bisect_right

from tools.record_data_rows import _label


def _integer(n, low=0, high=2**32-1):
    if type(n) is not int or not low <= n <= high:
        raise ValueError("invalid count or time")
    return n


def _window(revision, service, window_ms):
    if not isinstance(revision, str) or not re.fullmatch(r"[a-f0-9]{40}(?:[a-f0-9]{24})?", revision):
        raise ValueError("missing revision")
    return dict(revision=revision, service=_label(service), complete=True,
                window_ms=_integer(window_ms, 1))


def _requests(events, maximum):
    for index, (ms, ok) in enumerate(events):
        if type(ok) is not bool or index >= 1_000_000:
            raise ValueError("invalid outcome or too many events")
        yield _integer(ms, 0, maximum), ok


def apdex(revision, service, window_ms, target_ms, events):
    """Use pairs of elapsed response time in ms and success, including failed requests."""
    result = _window(revision, service, window_ms)
    target = _integer(target_ms, 1)
    satisfied = tolerating = errors = total = 0
    for elapsed, ok in _requests(events, 2**32-1):
        total += 1
        if not ok:
            errors += 1
        elif elapsed <= target:
            satisfied += 1
        elif elapsed <= 4 * target:
            tolerating += 1
    if not total:
        raise ValueError("no requests")
    result["observation"] = dict(target_ms=target, satisfied=satisfied, tolerating=tolerating,
                                 errors=errors, total=total)
    return result


def burn(revision, service, window_ms, events, *, goal_ppm, budget_ppm, period_ms, recent_ms):
    """Use pairs of request offset in ms and success from the same uninterrupted window."""
    result = _window(revision, service, window_ms)
    _integer(goal_ppm, 1, 999999)
    _integer(budget_ppm, 1, 1000000)
    _integer(period_ms, window_ms)
    cutoff = window_ms - _integer(recent_ms, 1, window_ms-1)
    bad = total = recent_bad = recent_total = 0
    for offset, ok in _requests(events, window_ms-1):
        total += 1
        bad += int(not ok)
        if offset >= cutoff:
            recent_total += 1
            recent_bad += int(not ok)
    if not recent_total:
        raise ValueError("no requests in the short window")
    result["observation"] = dict(goal_ppm=goal_ppm, budget_ppm=budget_ppm, period_ms=period_ms,
                                 recent_ms=recent_ms, all=[bad,total], recent=[recent_bad,recent_total],
                                 reset=False)
    return result


def _intervals(values, window_ms, *, closed):
    result = []
    for start, end in values:
        _integer(start, 0, window_ms-1)
        if closed or end is not None:
            _integer(end, start+1, window_ms)
        result.append([start,end])
        if len(result) > 4096:
            raise ValueError("too many intervals")
    return result


def availability(revision, service, window_ms, events, incidents, maintenance, *, goal_ppm):
    """Record actual outages and exclude planned maintenance from eligible requests."""
    result = _window(revision, service, window_ms)
    _integer(goal_ppm, 1, 1000000)
    outages = _intervals(incidents, window_ms, closed=False)
    planned = _intervals(maintenance, window_ms, closed=True)
    if len(outages) + len(planned) > 4096:
        raise ValueError("too many intervals")
    starts, ends = [], []
    for a,b in sorted(planned):
        if ends and ends[-1] >= a:
            ends[-1] = max(ends[-1], b)
        else:
            starts.append(a)
            ends.append(b)
    if starts == [0] and ends == [window_ms]:
        raise ValueError("no exposure")
    eligible = None
    if events is not None:
        bad = total = 0
        for offset, ok in _requests(events, window_ms-1):
            i = bisect_right(starts, offset)
            if i and offset < ends[i-1]:
                continue
            bad += int(not ok)
            total += 1
        eligible = [bad,total]
    result["observation"] = dict(goal_ppm=goal_ppm, requests=eligible,
                                 incidents=outages, maintenance=planned)
    return result
