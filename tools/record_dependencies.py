"""Exercise trusted in-process doubles. No external service or real alert."""
from copy import deepcopy
from unittest.mock import Mock


def _check(predicate, value):
    try:
        valid = predicate(value)
    except AssertionError:
        return False
    if type(valid) is not bool:
        raise ValueError("The assertion must return a boolean")
    return valid


def attempt(caller, to, fault, exercise, check, *, observe=None):
    """Inject on the first call. A retry can obtain the normal test answer."""
    effects = {"timeout": TimeoutError, "refused": ConnectionRefusedError,
               "server": 503, "body": b"{"}
    if fault not in effects:
        raise ValueError("Unknown fault")

    calls = 0

    def reply():
        nonlocal calls
        calls += 1
        if calls > 1:
            return "ok"
        outcome = effects[fault]
        if outcome in (TimeoutError, ConnectionRefusedError):
            raise outcome()
        return outcome

    stub = Mock(side_effect=reply)
    result = exercise(stub)
    exercised = calls
    if exercised != stub.call_count:
        raise ValueError("A call did not reach the failure callback")
    assertion = "missing" if check is None else "passed" if _check(check, result) else "failed"
    row = dict(fault=fault, to=to, injected=True, hits=int(exercised > 0),
               assertion=assertion, **{"from": caller})
    if observe is not None:
        monitor = deepcopy(observe())
        monitor["retried"] = exercised > 1
        row["monitor"] = monitor
    if exercised != calls or exercised != stub.call_count:
        raise ValueError("Unexpected call while checking results")
    return row


def disable(entry, caller, to, exercise, valid):
    """Keep the helper unavailable for the whole second exercise, including retries."""
    control = Mock(return_value="ok")
    normal = exercise(control)
    control_hits = control.call_count
    healthy = control_hits > 0 and _check(valid, normal)
    unavailable = Mock(side_effect=ConnectionRefusedError)
    actual = exercise(unavailable)
    hits = unavailable.call_count
    accepted = _check(valid, actual)
    if control_hits != control.call_count or hits != unavailable.call_count:
        raise ValueError("Unexpected call while checking results")
    return dict(entry=entry, to=to, healthy=healthy, disabled=True,
                hits=hits, valid=accepted, **{"from": caller})


def record(revision, seed, attempts, blocked):
    """Call only after every fixture run completed and all observations were collected."""
    attempts, blocked = deepcopy((list(attempts), list(blocked)))
    return dict(revision=revision, ready=True, complete=True, seed=seed,
                count=len(attempts) + len(blocked), attempts=attempts, blocked=blocked)
