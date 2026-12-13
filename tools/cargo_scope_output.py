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
            target = re.fullmatch(
                r"Running unittests src/lib[.]rs [(]target/debug/"
                r"(?:deps/|build/(shell|consumer)/([a-f0-9]+)/out/)"
                r"(shell|consumer)-([a-f0-9]+)(?:[.]exe)?[)]",
                line.replace("\\", "/"),
            )
            if not target or (target[1] and target.groups()[:2] != target.groups()[2:]):
                raise ValueError("unexpected Cargo test target")
            targets.append(target[3])
        elif line.startswith("running "):
            events.append(line)
        elif line.startswith("test result:"):
            events.append(re.sub(r"; finished in [0-9]+[.][0-9]+s$", "", line))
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


def diagnostics(log):
    """Keep the fixture diagnostics in order. Exclude progress and test rows."""
    lines = []
    for raw in log.splitlines():
        line = raw.strip()
        if not line or line.startswith(("Running ", "running ", "test ", "error")):
            continue
        if line == "--- stderr ---":
            continue
        if re.fullmatch(r"Compiling (shell|consumer) v0[.]1[.]0 [(].+[)]", line):
            continue
        if re.fullmatch(r"Finished `test` profile .+ target[(]s[)] in [0-9.]+s", line):
            continue
        lines.append(re.sub(r" [(][1-9][0-9]*[)] panicked at ", " panicked at ", line))
    return lines


def check_pass(log, expected):
    if results(log) != expected or cargo_errors(log) or diagnostics(log):
        raise ValueError(f"Expected only these test results: {expected}")


def detected(code, log, kind):
    if code == 0:
        check_pass(log, [ROOT_PASS])
        return False
    if code == 1:
        lines = diagnostics(log)
        errors = cargo_errors(log)
        if kind == "lint" and lines[-1:] == [
            "warning: build failed, waiting for other jobs to finish..."
        ]:
            lines.pop()
        if (
            kind == "lint"
            and not results(log)
            and errors
            == [
                "error: unused variable: `trial_unused`",
                "error: could not compile `consumer` (lib test) due to 1 previous error",
            ]
            and lines
            == [
                "--> crates/consumer/src/lib.rs:3:9",
                "|",
                "3 |     let trial_unused = 1;",
                "|         ^^^^^^^^^^^^ help: if this is intentional, prefix it with an underscore: `_trial_unused`",
                "|",
                "= note: requested on the command line with `-D unused-variables`",
            ]
        ):
            return True
        if (
            kind == "data"
            and results(log) == [MEMBER_FAIL, ROOT_PASS]
            and lines
            == [
                "failures:",
                "---- check_consumer stdout ----",
                "thread 'check_consumer' panicked at crates/consumer/src/lib.rs:4:5:",
                "assertion `left == right` failed: shared data changed",
                'left: "bad"',
                'right: "ok"',
                "note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace",
                "failures:",
                "check_consumer",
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
