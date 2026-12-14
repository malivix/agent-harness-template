"""Reject misleading results from the local compiler cache trial."""

import unittest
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


class Restart(unittest.TestCase):
    def simulate(self, problem):
        import json
        import socket
        import tempfile
        from pathlib import Path
        from unittest.mock import patch

        starts = []
        stops = []
        hits = 0

        def command(args, _limit, _seconds, env, *, cwd, diagnostic):
            nonlocal hits
            sock = env["SCCACHE_SERVER_UDS"]
            if "--start-server" in args:
                server = socket.socket(socket.AF_UNIX)
                self.addCleanup(server.close)
                server.bind(sock)
                self.assertEqual(len(starts), len(stops))
                starts.append((sock, env["SCCACHE_DIR"]))
                hits = 0
            elif "--stop-server" in args:
                stops.append(sock)
            elif "--show-stats" in args:
                data = {
                    "use_preprocessor_cache_mode": False,
                    "stats": {"cache_hits": {"counts": {"C/C++": hits}}},
                }
                return CompletedProcess(args, 0, json.dumps(data).encode(), b"")
            else:
                value = (cwd / "value.h").read_bytes()
                if value.startswith(b"#error"):
                    return CompletedProcess(args, 1, b"", b"native_cache_fault")
                cached = args[0] == "sccache"
                restart = len(starts) == 2
                if cached and not (restart and problem in ("miss", "path")):
                    hits += 1
                if restart and (problem == "both" or (cached and problem == "stale")):
                    value = b"stale header"
                if problem == "path" and cached and not restart:
                    value = b"wrong path"
                Path(args[-1]).write_bytes(str(args[-3]).encode() + value)
            return CompletedProcess(args, 0, b"", b"")

        with tempfile.TemporaryDirectory(dir="/tmp") as work:
            root = Path(work)
            with patch.object(probe, "run_bounded", command):
                try:
                    failures = probe.trial(root, "c++", False)
                finally:
                    self.assertEqual(stops, [entry[0] for entry in starts])
        if problem == "path":
            self.assertEqual(len(starts), 1)
            return failures
        self.assertEqual(len(starts), 2)
        self.assertNotEqual(starts[0][0], starts[1][0])
        self.assertEqual(starts[0][1], starts[1][1])
        return failures

    def test_persistent_hit_after_the_repair(self):
        self.assertEqual(self.simulate(None), [])

    def test_lost_cache_cannot_pass_on_a_fresh_compile(self):
        with self.assertRaisesRegex(ValueError, "expected one cache hit"):
            self.simulate("miss")

    def test_reject_stale_repair_and_changed_control(self):
        self.assertIn("repair", self.simulate("stale"))
        with self.assertRaisesRegex(ValueError, "control"):
            self.simulate("both")

    def test_a_restart_miss_cannot_hide_a_previous_mismatch(self):
        self.assertIn("one/relative", self.simulate("path"))
