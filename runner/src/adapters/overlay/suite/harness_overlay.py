"""A plugin for pytest that writes what each test said, and where the modules came from."""

import json
import os
import sys

import pytest

SAID = {}
BROKEN = []


def lacks_name(error):
    """The code does not have the name yet that the test uses."""
    if isinstance(error, (NameError, AttributeError, ImportError, SyntaxError)):
        return True
    text = str(error)
    return isinstance(error, TypeError) and ("argument" in text or "import" in text)


@pytest.hookimpl(hookwrapper=True)
def pytest_runtest_makereport(item, call):
    outcome = yield
    report = outcome.get_result()
    old = SAID.get(item.nodeid, "green")
    if report.failed:
        # An error before the test says nothing about the code.
        is_open = report.when != "call" or lacks_name(call.excinfo.value)
        SAID[item.nodeid] = "open" if is_open or old == "open" else "red"
    elif report.skipped:
        SAID[item.nodeid] = "open"
    else:
        SAID[item.nodeid] = old


def pytest_collectreport(report):
    if report.failed:
        BROKEN.append(report.nodeid)


def pytest_sessionfinish(session):
    root, room, out = (os.environ["HARNESS_OVERLAY_" + name] for name in ("ROOT", "ROOM", "OUT"))
    files = [getattr(own, "__file__", None) for own in list(sys.modules.values())]
    files = {os.path.realpath(name) for name in files if isinstance(name, str)}
    files = [name for name in files if not name.startswith(room + os.sep)]
    with open(os.environ["HARNESS_OVERLAY_CODE"], encoding="utf-8") as file:
        code = ["/" + line for line in file.read().splitlines()]
    installed = os.sep + "site-packages" + os.sep
    outside = any(installed not in name for name in files if name.startswith(root + os.sep))
    copies = {"/" + name.rsplit(installed, 1)[1] for name in files if installed in name}
    outside = outside or any(path.endswith(tuple(copies)) for path in code)
    with open(out, "w", encoding="utf-8") as file:
        json.dump({"tests": SAID, "broken": bool(BROKEN), "outside": outside}, file)
