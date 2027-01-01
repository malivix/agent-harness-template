"""Exercise trusted in-process fixtures with literal OpenAPI examples and tests."""
from dataclasses import dataclass
import json
import re
from urllib.parse import quote, urlencode

_EMPTY = object()


@dataclass(frozen=True)
class Request:
    case: str
    method: str
    path: str
    body: object = None
    valid: bool = True


@dataclass(frozen=True)
class Reply:
    status: int
    headers: dict
    body: object = _EMPTY


def _example(doc, prefix, case, method, route):
    path = doc["paths"][route]
    op = path[method.lower()]
    parameters = {}
    for p in path.get("parameters", []) + op.get("parameters", []):
        parameters[p["in"], p["name"]] = p
    query = {}
    for (where, name), p in parameters.items():
        required = where == "path" or p.get("required")
        if "example" not in p or where not in ("path", "query"):
            if required:
                raise ValueError("Missing or unsupported required parameter")
            continue
        value = p["example"]
        if type(value) not in (str, int):
            raise ValueError("Expected a text or integer example")
        if where == "path":
            route = route.replace("{" + name + "}", quote(str(value), safe=""))
        else:
            query[name] = value
    if "{" in route or "}" in route:
        raise ValueError("Missing path example")
    payload = op.get("requestBody", {})
    media = payload.get("content", {}).get("application/json", {})
    if payload and "example" not in media:
        raise ValueError("Expected a JSON body example")
    suffix = "?" + urlencode(query) if query else ""
    return Request(case, method.upper(), prefix + route + suffix, media.get("example"))


def record(callback, *, revision, spec, document, prefix, seed, ready, examples, tests):
    """Call a local fixture only. Discard the whole result on setup or transport failure."""
    if ready is not True:
        raise ValueError("Fixture not ready")
    doc = json.loads(document)
    work = [(_example(doc, prefix, case, *operation), True)
            for case, operation in examples.items()]
    work.extend((test, False) for test in tests)
    labels = {request.case for request, _ in work}
    if not labels or len(labels) != len(work) or any(
            not re.fullmatch(r"[a-zA-Z0-9_]{1,128}", label) for label in labels):
        raise ValueError("Provide distinct case labels")
    requests = []
    for request, generated in work:
        reply = callback(request.method, request.path, request.body)
        requests.append(dict(case=request.case, method=request.method, path=request.path,
                             valid=request.valid, generated=generated, status=reply.status,
                             headers=[[k, v] for k, v in reply.headers.items()],
                             body=[] if reply.body is _EMPTY else [reply.body]))
        # Freeze the reply before another call can mutate a shared result.
        requests[-1] = json.loads(json.dumps(requests[-1], allow_nan=False))
    return dict(revision=revision, spec=spec, document=document, prefix=prefix, seed=seed,
                complete=True, ready=True, count=len(requests), requests=requests)
