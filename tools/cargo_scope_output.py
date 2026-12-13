"""Check Cargo and libtest output for the two packages in probe_cargo_scope."""

import re

ROOT_PASS = ("check_shell", "ok")
MEMBER_PASS = ("check_consumer", "ok")
MEMBER_FAIL = ("check_consumer", "FAILED")


def cargo_errors(log):
    return [
        line.strip()
        for line in log.splitlines()
        if line.strip().lower().startswith("error")
    ]


def results(log):
    targets = []
    tests = []
    events = []
    expected = []
    for raw in log.splitlines():
        line = raw.strip()
        if line.startswith("Running "):
            executable = line.replace("\\", "/").rsplit("/", 1)[-1]
            target = re.fullmatch(
                r"(shell|consumer)-[a-f0-9]+(?:[.]exe)?[)]", executable
            )
            if not target or not line.startswith("Running unittests "):
                raise ValueError("unexpected Cargo test target")
            targets.append(target[1])
        elif line.startswith("running "):
            events.append(line)
        elif line.startswith("test result:"):
            events.append(line.partition("; finished in ")[0])
        elif line.startswith("test "):
            name, separator, outcome = line[5:].partition(" ... ")
            if not separator or outcome not in ("ok", "FAILED"):
                raise ValueError("unexpected test output")
            tests.append((name, outcome))
            events.append(name)
            expected.extend(
                [
                    "running 1 test",
                    name,
                    f"test result: {outcome}. {int(outcome == 'ok')} passed; {int(outcome == 'FAILED')} failed; 0 ignored; 0 measured; 0 filtered out",
                ]
            )
    if events != expected or [f"check_{target}" for target in targets] != [
        name for name, _ in tests
    ]:
        raise ValueError("test results disagree with the Cargo targets or summaries")
    return sorted(tests)


def check_pass(log, expected):
    if results(log) != expected or cargo_errors(log):
        raise ValueError(f"Expected only these test results: {expected}")


def detected(code, log, kind):
    if code == 0:
        check_pass(log, [ROOT_PASS])
        return False
    if code == 1:
        lines = log.splitlines()
        errors = cargo_errors(log)
        if (
            kind == "lint"
            and not results(log)
            and errors
            == [
                "error: unused variable: `trial_unused`",
                "error: could not compile `consumer` (lib test) due to 1 previous error",
            ]
            and any(
                line.strip().startswith("--> crates/consumer/src/lib.rs:")
                for line in lines
            )
        ):
            return True
        if (
            kind == "data"
            and results(log) == [MEMBER_FAIL, ROOT_PASS]
            and [
                line.strip()
                for line in lines
                if line.strip().startswith(("assertion ", "left:", "right:", "`-p "))
            ]
            == [
                "assertion `left == right` failed: shared data changed",
                'left: "bad"',
                'right: "ok"',
                "`-p consumer --lib`",
            ]
            and errors
            == [
                "error: test failed, to rerun pass `-p consumer --lib`",
                "error: 1 target failed:",
            ]
        ):
            return True
    raise ValueError(f"Expected the planted {kind} failure")


def check_control(code, log):
    if code != 0:
        raise ValueError("Expected both tests to pass")
    check_pass(log, [MEMBER_PASS, ROOT_PASS])
