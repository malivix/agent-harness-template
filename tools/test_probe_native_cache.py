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
