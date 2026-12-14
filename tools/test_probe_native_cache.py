"""Reject misleading results from the local compiler cache trial."""

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from subprocess import CompletedProcess

if __package__:
    from . import probe_native_cache as probe
else:
    import probe_native_cache as probe


class Evidence(unittest.TestCase):
    def test_require_the_selected_mode_and_a_real_hit(self):
        def stats(mode=False, count=1):
            return {
                "use_preprocessor_cache_mode": mode,
                "stats": {"cache_hits": {"counts": {"C/C++": count}}},
            }

        self.assertEqual(probe.hits(stats(), False), 1)
        for data in [
            stats(True),
            stats("false"),
            stats(count=True),
            stats(count=-1),
            {},
        ]:
            with self.subTest(data=data), self.assertRaises(ValueError):
                probe.hits(data, False)
        with self.assertRaises(ValueError):
            probe.require_hit(3, 3)
        probe.require_hit(2, 3)

    def test_a_failed_command_alone_does_not_prove_detection(self):
        marker = b"native_cache_fault"
        for code, err, made in [
            (0, marker, False),
            (1, b"missing header", False),
            (1, marker, True),
            (-9, marker, False),
        ]:
            with self.subTest(code=code, err=err, made=made):
                self.assertFalse(
                    probe.detected(CompletedProcess([], code, b"", err), made)
                )
        self.assertTrue(probe.detected(CompletedProcess([], 1, b"", marker), False))

    def test_require_distinct_controls_for_path_and_header_changes(self):
        for previous, current in [(b"", b"ok"), (b"a", b"a"), (b"ok", b"")]:
            with self.assertRaises(ValueError):
                probe.require_change(previous, current)
        probe.require_change(b"a", b"b")

    def test_limit_diagnostics_before_accepting_a_fault_marker(self):
        import sys

        from bounded_output import OutputTooLarge, run_bounded

        code = (
            'import sys; sys.stderr.write("native_cache_fault" + "x"*512); sys.exit(1)'
        )
        with self.assertRaises(OutputTooLarge):
            run_bounded([sys.executable, "-c", code], 32, 5, diagnostic=True)
        result = run_bounded([sys.executable, "-c", code], 1024, 5, diagnostic=True)
        self.assertTrue(probe.detected(result, False))


# Both commands cross the same process, file and socket boundaries as the CLI.
COMMAND = """#!/usr/bin/env python3
import json, os, socket, sys
from pathlib import Path

root = Path(__file__).parent
problem = (root / "case").read_text()
sock = Path(os.environ["SCCACHE_SERVER_UDS"])
hits = sock.with_suffix(".hits")
restart = (root / "stopped").exists()
cached = Path(__file__).name == "sccache"
if "--start-server" in sys.argv:
    with socket.socket(socket.AF_UNIX) as server:
        server.bind(str(sock))
    hits.write_text("0")
    with (root / "events").open("a") as log:
        print("start", sock, os.environ["SCCACHE_DIR"], file=log)
elif "--stop-server" in sys.argv:
    (root / "stopped").touch()
    with (root / "events").open("a") as log:
        print("stop", sock, file=log)
elif "--show-stats" in sys.argv:
    counts = {"C/C++": int(hits.read_text())}
    print(json.dumps({"use_preprocessor_cache_mode": False,
                      "stats": {"cache_hits": {"counts": counts}}}))
else:
    value = Path("value.h").read_bytes()
    if value.startswith(b"#error"):
        sys.exit("native_cache_fault")
    hit = cached
    if restart:
        if problem == "control-hit":
            hit = not cached
        elif problem == "wrapped":
            hit = True
        elif problem in ("miss", "path"):
            hit = False
        elif problem == "both" or (problem == "stale" and cached):
            value = b"stale header"
    elif problem == "path" and cached:
        value = b"wrong path"
    if hit:
        hits.write_text(str(int(hits.read_text()) + 1))
    Path(sys.argv[-1]).write_bytes(sys.argv[-3].encode() + value)
"""


class Restart(unittest.TestCase):
    def simulate(self, problem, code):
        with tempfile.TemporaryDirectory(dir="/tmp") as work:
            root = Path(work)
            (root / "case").write_text(problem)
            for name in ("sccache", "c++"):
                path = root / name
                path.write_text(COMMAND)
                path.chmod(0o700)
            result = subprocess.run(
                [sys.executable, "-I", "-B", probe.__file__],
                env={"PATH": work + os.pathsep + os.environ["PATH"]},
                capture_output=True,
                text=True,
                timeout=30,
                check=False,
            )
            self.assertEqual(result.returncode, code, result.stderr)
            events = [
                line.split() for line in (root / "events").read_text().splitlines()
            ]
        expected = 1 if problem == "path" else 2
        self.assertEqual([e[0] for e in events], ["start", "stop"] * expected)
        self.assertEqual([e[1] for e in events[::2]], [e[1] for e in events[1::2]])
        self.assertEqual(len({e[1] for e in events}), expected)
        self.assertEqual(len({e[2] for e in events[::2]}), 1)
        return result

    def test_persistent_hit_after_the_repair(self):
        self.assertIn("9 object comparisons", self.simulate("ok", 0).stdout)

    def test_lost_cache_cannot_pass_on_a_fresh_compile(self):
        self.assertIn("CACHE-02", self.simulate("miss", 2).stderr)

    def test_control_hit_cannot_pay_for_a_repair_miss(self):
        self.assertIn("CACHE-02", self.simulate("control-hit", 2).stderr)

    def test_reject_a_control_that_also_used_the_cache(self):
        self.assertIn("CACHE-02", self.simulate("wrapped", 2).stderr)

    def test_reject_stale_repair(self):
        self.assertIn("CACHE-01 mismatch in `repair`", self.simulate("stale", 1).stderr)

    def test_require_the_original_control_after_repair(self):
        self.assertIn("CACHE-02", self.simulate("both", 2).stderr)

    def test_a_restart_miss_cannot_hide_a_previous_mismatch(self):
        self.assertIn("one/relative", self.simulate("path", 1).stderr)
