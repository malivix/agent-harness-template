"""Reject cache results that cannot establish a correct build."""

import os
import tempfile
import unittest
from pathlib import Path

from tools import probe_compiler_cache as probe


class CompilerCache(unittest.TestCase):
    def test_stats_need_valid_rust_counts(self):
        for value in (True, -1, "36", None):
            with self.subTest(value=value), self.assertRaises(ValueError):
                probe.counts({"cache_hits": {"counts": {"Rust": value}},
                              "cache_misses": {"counts": {}}})

    def test_missing_rust_activity_is_not_a_warm_hit(self):
        with self.assertRaises(ValueError):
            probe.counts({"cache_hits": {"counts": {"C/C++": 14}},
                          "cache_misses": {"counts": {}}})

    def test_mixed_hits_are_reported(self):
        self.assertEqual(probe.counts({"cache_hits": {"counts": {"Rust": 35}},
                                      "cache_misses": {"counts": {"Rust": 1}}}), (35, 1))

    def test_cached_output_must_match_the_fresh_build(self):
        with self.assertRaises(ValueError):
            probe.match("abc", "abd", "old")

    def test_changed_inputs_must_affect_the_control(self):
        with self.assertRaises(ValueError):
            probe.match("abc", "abc", "abc")
        probe.match("abc", "abc", "xyz")

    def test_fault_preserves_size_and_timestamp(self):
        with tempfile.TemporaryDirectory() as work:
            source = Path(work) / "lib.rs"
            source.write_bytes(b"// original library source file for the trial\npub fn f() {}\n")
            os.utime(source, ns=(123000000000, 123000000000))
            with probe.broken(source):
                self.assertEqual(source.stat().st_size, 60)
                self.assertEqual(source.stat().st_mtime_ns, 123000000000)
                self.assertTrue(source.read_bytes().startswith(b'compile_error!("cache_fault");'))
            self.assertEqual(source.read_bytes(), b"// original library source file for the trial\npub fn f() {}\n")

    def test_unrelated_failure_cannot_count_as_detection(self):
        for code, log, exists in [(1, b"cargo not found", False), (0, b"error: cache_fault", False),
                                  (1, b"error: cache_fault", True), (1, b"cache_fault", False)]:
            with self.subTest(code=code, log=log, exists=exists), self.assertRaises(ValueError):
                probe.require_fault(code, log + b"\nbranch-build: Cargo exited with `101`", exists)

    def test_fault_requires_one_diagnostic(self):
        log = b"error: cache_fault\nbranch-build: Cargo exited with `101`"
        probe.require_fault(1, log, False)
        with self.assertRaises(ValueError):
            probe.require_fault(1, b"error: cache_fault\n" + log, False)

    def test_marker_without_cargo_failure_does_not_count(self):
        with self.assertRaises(ValueError):
            probe.require_fault(1, b"error: cache_fault\nbranch-timeout: install exceeded limit", False)

    def test_local_package_changes_in_both_files(self):
        with tempfile.TemporaryDirectory() as work:
            crate = Path(work)
            before = 'name = "harness-runner"\nversion = "1.2.3"\n'
            (crate / "Cargo.toml").write_text("[package]\n" + before)
            (crate / "Cargo.lock").write_text('[[package]]\n' + before)
            probe.change_version(crate)
            self.assertEqual((crate / "Cargo.toml").read_text(),
                             '[package]\nname = "harness-runner"\nversion = "0.0.0-trial"\n')
            self.assertEqual((crate / "Cargo.lock").read_text(),
                             '[[package]]\nname = "harness-runner"\nversion = "0.0.0-trial"\n')

    def test_unknown_mode_is_not_a_warm_trial(self):
        with self.assertRaises(ValueError):
            probe.Mode("other")

    def test_trial_rejects_another_publisher_or_version(self):
        digest = "178e37c0b0d48f8f95f72b6ea9e1f2c1327be93822dc98de36d25c851dc65c80"
        row = dict(version="0.21.0", source="https://github.com/mozilla/sccache",
                   sha256=digest, install="binary",
                   url="https://github.com/mozilla/sccache/releases/download/v0.21.0/"
                       "sccache-v0.21.0-x86_64-unknown-linux-musl.tar.gz")
        self.assertEqual(probe.archive_digest(row), digest)
        for key, wrong in [("source", "https://example.test"), ("version", "0.22.0"),
                           ("url", "https://example.test/tool"), ("sha256", digest[:-1]),
                           ("install", "cargo")]:
            with self.subTest(key=key), self.assertRaises(ValueError):
                probe.archive_digest({**row, key: wrong})

    def test_archive_limit_stops_writes(self):
        with tempfile.TemporaryFile() as output:
            writer = probe.ArchiveWriter(output, 3)
            writer.write(b"abc")
            with self.assertRaises(ValueError):
                writer.write(b"d")
            self.assertEqual(output.tell(), 3)
