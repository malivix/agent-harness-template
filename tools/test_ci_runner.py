"""Check the installed runner before any candidate can run."""

import gzip
import hashlib
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import tomllib

PROCESS_SECONDS = 5
SCRIPT = Path(__file__).with_name("ci_runner.py").resolve()
REV = "a" * 64
HOST = os.uname()
GOOD = (b"\x7fELF" if HOST.sysname == "Linux" else b"\xcf\xfa\xed\xfe") + bytes(64)


def digest(revision):
    label = f"harness-v1\n{revision}\n{HOST.sysname}\n{HOST.machine}\n"
    return hashlib.sha256(label.encode() + GOOD).hexdigest()


class ReleaseCase(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name).resolve()
        self.cache = self.root / "cache"
        self.cache.mkdir()
        self.data = gzip.compress(GOOD, mtime=0)
        self.sha = hashlib.sha256(self.data).hexdigest()
        self.payload = self.root / "payload"
        self.payload.write_bytes(self.data)
        self.requests = self.root / "requests"
        self.requests.touch()
        curl = self.root / "curl"
        curl.write_text(
            f"#!{sys.executable}\n"
            "from pathlib import Path\n"
            "import sys, time\n"
            "root = Path(__file__).parent\n"
            "with (root/'requests').open('ab') as out: out.write(b'1')\n"
            "time.sleep(0.08)\n"
            "sys.stdout.buffer.write((root/'payload').read_bytes())\n"
        )
        curl.chmod(0o755)

    def run_fetch(self, job, pin=None, **extra):
        return subprocess.run(
            [sys.executable, "-I", "-B", SCRIPT, REV, pin or digest(REV), job, "github:" + self.sha],
            env={
                "PATH": str(self.root),
                "HARNESS_RELEASE_CACHE": str(self.cache),
                **extra,
            },
            cwd=job,
            capture_output=True,
            check=False,
            timeout=PROCESS_SECONDS,
        )

    def fetch(self, name, pin=None, **extra):
        job = self.root / name
        job.mkdir()
        result = self.run_fetch(job, pin, **extra)
        self.said = result.stderr.decode()
        if result.returncode:
            self.assertFalse((job / "bin").exists())
            return False
        self.assertEqual((job / "bin/harness").read_bytes(), GOOD)
        return True


class RunnerCache(ReleaseCase):
    def test_one_download_for_parallel_jobs_and_offline_retry(self):
        from concurrent.futures import ThreadPoolExecutor

        with ThreadPoolExecutor(max_workers=4) as pool:
            self.assertEqual(list(pool.map(self.fetch, "abcd")), [True] * 4)
        self.assertEqual(self.requests.read_bytes(), b"1")
        self.payload.unlink()
        self.assertTrue(self.fetch("offline"))
        self.assertFalse(self.fetch("wrong-pin", "b" * 64))
        self.assertEqual(self.requests.read_bytes(), b"1")

    def test_corrupt_archive_never_installs_and_is_repaired(self):
        self.assertTrue(self.fetch("fill"))
        (entry,) = self.cache.iterdir()
        entry.write_bytes(b"partial")
        self.payload.write_bytes(b"partial")
        self.assertFalse(self.fetch("bad"))
        self.payload.write_bytes(self.data)
        self.assertTrue(self.fetch("repair"))
        self.assertEqual(entry.read_bytes(), self.data)
        self.assertEqual(self.requests.read_bytes(), b"111")

    def test_a_bad_fingerprint_cannot_seed_the_cache(self):
        self.assertFalse(self.fetch("bad", "b" * 64))
        self.assertEqual(list(self.cache.iterdir()), [])

    def test_no_cache_inside_project(self):
        self.assertTrue(self.fetch("nested", GITHUB_WORKSPACE=str(self.root)))
        self.assertEqual(list(self.cache.iterdir()), [])


class Download(ReleaseCase):
    """A failed download says why. Only a fault of the network is tried again."""

    def answer(self, *steps):
        """Each request takes the next step: a curl exit code with its message, or the file."""
        self.requests.write_bytes(b"")
        curl = self.root / "curl"
        curl.write_text(
            f"#!{sys.executable}\n"
            "from pathlib import Path\n"
            "import sys\n"
            "requests = Path(__file__).parent/'requests'\n"
            f"steps = {steps!r}\n"
            "step = steps[min(len(requests.read_bytes()), len(steps) - 1)]\n"
            "with requests.open('ab') as out: out.write(b'1')\n"
            "if step is None:\n"
            "    sys.stdout.buffer.write((requests.parent/'payload').read_bytes())\n"
            "    sys.exit(0)\n"
            "sys.stdout.buffer.write(b'part')\n"
            "sys.exit((print(step[1], file=sys.stderr), step[0])[1])\n"
        )
        curl.chmod(0o755)

    def test_a_network_fault_is_tried_again(self):
        busy = (22, "curl: (22) The requested URL returned error: 503")
        for cache in (str(self.cache), ""):
            self.answer((6, "private-worker"), busy, None)
            self.assertTrue(self.fetch(f"again{len(cache)}", HARNESS_RELEASE_CACHE=cache))
            self.assertEqual(self.requests.read_bytes(), b"111")

    def test_the_reason_is_named_after_a_fixed_number_of_tries(self):
        cases = [
            (6, "curl: (6) Could not resolve host: private-worker", 3, "the host name was not found"),
            (28, "curl: (28) private-worker", 3, "it took too long"),
            (22, "curl: (22) The requested URL returned error: 503", 3, "the server answered HTTP 503"),
            (22, "curl: (22) The requested URL returned error: 404 private-worker", 1, "the server answered HTTP 404"),
            (60, "curl: (60) private-worker", 1, "the certificate of the server is not trusted"),
            (3, "private-worker", 1, "curl ended with code 3"),
        ]
        for code, message, tries, reason in cases:
            with self.subTest(code=code, message=message):
                self.answer((code, message))
                self.assertFalse(self.fetch(f"{code}-{len(message)}"))
                self.assertEqual(len(self.requests.read_bytes()), tries)
                self.assertIn(f"(download): {reason}", self.said)
                self.assertNotIn("private-worker", self.said)
                self.assertNotIn(str(self.root), self.said)

    def test_a_wrong_file_is_never_tried_again(self):
        self.answer(None)
        self.payload.write_bytes(b"other")
        self.assertFalse(self.fetch("digest"))
        self.assertIn("(archive-digest)", self.said)
        self.payload.write_bytes(self.data)
        self.assertFalse(self.fetch("build", "b" * 64))
        self.assertIn("(fingerprint)", self.said)
        self.assertEqual(self.requests.read_bytes(), b"11")

    def test_a_worker_without_curl_says_so(self):
        (self.root / "curl").unlink()
        self.assertFalse(self.fetch("none"))
        self.assertIn("(download): curl did not start", self.said)

    def test_a_folder_that_cannot_be_used_says_so(self):
        (self.root / "full" / "bin").mkdir(parents=True)
        result = self.run_fetch(self.root / "full")
        self.assertIn("(restore): File exists", result.stderr.decode())
        self.assertNotIn(str(self.root), result.stderr.decode())


class Runner(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        self.image = self.root / "image"
        self.image.write_bytes(GOOD)
        self.pin = digest(REV)

    def call(self, revision=REV, pin=None, archive=None):
        args = [
            sys.executable,
            "-I",
            "-B",
            SCRIPT,
            revision,
            pin or self.pin,
            self.root,
        ]
        if archive is not None:
            args.append(archive)
        return subprocess.run(
            args,
            cwd=self.root,
            capture_output=True,
            timeout=PROCESS_SECONDS,
            check=False,
            env={
                "HARNESS_RUNNER_FILE": str(self.image),
                "PATH": str(self.root),
                "GH_TOKEN": "canary",
            },
        )

    def test_only_the_approved_copy_reaches_bin(self):
        result = self.call()
        self.assertEqual(result.returncode, 0, result.stderr)
        target = self.root / "bin/harness"
        self.image.write_bytes(b"changed")
        self.assertEqual(target.read_bytes(), GOOD)
        self.assertTrue(os.access(target, os.X_OK))
        self.assertFalse((self.root / "executed").exists())

    def miss(self, **args):
        self.assertNotEqual(self.call(**args).returncode, 0)
        self.assertFalse((self.root / "bin/harness").exists())
        self.assertFalse((self.root / "executed").exists())

    def test_a_miss_names_the_worker_repair_even_when_builds_are_disabled(self):
        self.image.unlink()
        result = self.call()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(b"runner-miss:", result.stderr)
        self.assertIn(b"help: stage the pinned runner", result.stderr)

    def test_same_version_different_commit(self):
        self.miss(revision="b" * 64)

    def test_only_one_complete_pinned_gzip_member_can_supply_the_runner(self):
        data = gzip.compress(GOOD, mtime=0)
        archive = "file:" + hashlib.sha256(data).hexdigest()
        self.image.write_bytes(data)
        self.miss(archive="file:" + "0" * 64)
        self.miss(archive=archive, revision="b" * 64)
        self.miss(archive=archive, pin="c" * 64)
        for invalid in (
            data[:-1],
            data + b"#",
            data + gzip.compress(b""),
            gzip.compress(GOOD + b"#"),
            GOOD,
        ):
            self.image.write_bytes(invalid)
            self.miss(archive="file:" + hashlib.sha256(invalid).hexdigest())
        self.image.write_bytes(data)
        result = self.call(archive=archive)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual((self.root / "bin/harness").read_bytes(), GOOD)
        self.assertEqual(self.image.read_bytes(), data)

    def test_versioned_release_uses_only_the_pinned_version_and_platform(self):
        data = gzip.compress(GOOD, mtime=0)
        digest = hashlib.sha256(data).hexdigest()
        version = (SCRIPT.parents[1] / "VERSION").read_text().strip()
        arch = "aarch64" if HOST.machine in {"aarch64", "arm64"} else "x86_64"
        system = "apple-darwin" if HOST.sysname == "Darwin" else "unknown-linux-musl"
        url = (
            "https://github.com/malivix/agent-harness-template/releases/download/"
            f"v{version}/harness-v{version}-{arch}-{system}.gz"
        )
        curl = self.root / "curl"
        curl.write_text(
            f"#!{sys.executable}\n"
            "import sys, pathlib\n"
            f"assert sys.argv[-1] == {url!r}\n"
            "sys.stdout.buffer.write(pathlib.Path('payload').read_bytes())\n"
        )
        curl.chmod(0o755)
        (self.root / "payload").write_bytes(data)
        self.miss(archive="release:" + "0" * 64)
        self.miss(archive="release:" + digest + "/other")
        result = self.call(archive="release:" + digest)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual((self.root / "bin/harness").read_bytes(), GOOD)

    def test_release_is_an_explicit_bounded_download_without_job_credentials(self):
        data = gzip.compress(GOOD, mtime=0)
        digest = hashlib.sha256(data).hexdigest()
        curl = self.root / "curl"
        curl.write_text(
            f"#!{sys.executable}\n"
            f"""import os,sys
from pathlib import Path
Path("requested").touch()
args = sys.argv[1:]
assert args[0] == "-q"
assert "GH_TOKEN" not in os.environ and "HARNESS_RUNNER_FILE" not in os.environ
assert args[args.index("--proto") + 1] == "=https"
assert args[args.index("--proto-redir") + 1] == "=https"
assert args[args.index("--max-time") + 1] == "15"
assert args[-1] == "https://github.com/malivix/agent-harness-template/releases/download/runner-cache/{digest}.gz"
sys.stdout.buffer.write(Path("payload").read_bytes())
if Path("timeout").exists():
    sys.exit(28)
"""
        )
        curl.chmod(0o755)
        pin = "github:" + digest
        self.miss(archive=pin + "/other")
        self.miss(archive="file:" + digest)
        self.assertFalse((self.root / "requested").exists())
        payload = self.root / "payload"
        payload.write_bytes(data + b"#")
        self.miss(archive=pin)
        self.assertTrue((self.root / "requested").exists())
        payload.write_bytes(data)
        marker = self.root / "timeout"
        marker.touch()
        self.miss(archive=pin)
        marker.unlink()
        result = self.call(archive=pin)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual((self.root / "bin/harness").read_bytes(), GOOD)

    def test_replaced_binary_and_matching_sidecar(self):
        self.image.write_bytes(GOOD + b"#")
        self.image.chmod(0o755)
        (self.root / "image.sha256").write_text(
            hashlib.sha256(self.image.read_bytes()).hexdigest()
        )
        self.miss()

    def test_missing_linked_and_special_files(self):
        self.image.unlink()
        self.miss()
        approved = self.root / "approved"
        approved.write_bytes(GOOD)
        self.image.symlink_to(approved)
        self.miss()
        self.image.unlink()
        os.mkfifo(self.image)
        self.miss()

    def test_build_digest_and_revision_length(self):
        for rev in (REV, REV[:40]):
            pin = subprocess.check_output(
                [sys.executable, "-I", "-B", SCRIPT, rev, "--fingerprint", self.image],
                cwd=self.root,
                timeout=PROCESS_SECONDS,
            )
            self.assertEqual(pin.strip().decode(), digest(rev))
        self.miss(revision="tag")
        self.miss(pin=hashlib.sha256(GOOD).hexdigest())

    def test_empty_and_script_cannot_supply_a_runner_pin(self):
        for data in (b"", b"#!/bin/sh\ntouch executed\n"):
            self.image.write_bytes(data)
            self.image.chmod(0o755)
            self.miss()
            result = subprocess.run(
                [sys.executable, "-I", "-B", SCRIPT, REV, "--fingerprint", self.image],
                cwd=self.root,
                timeout=PROCESS_SECONDS,
                capture_output=True,
                check=False,
            )
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(result.stdout, b"")
            self.assertFalse((self.root / "executed").exists())


class WorkerRollout(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.directory = Path(work.name)
        self.store = self.directory / "worker images"
        self.store.mkdir()
        self.legacy = self.directory / "old.gz"
        self.legacy.write_bytes(gzip.compress(GOOD, mtime=0))

    def restore(self, revision, pin, archive, expected):
        root = Path(tempfile.mkdtemp(dir=self.directory))
        args = [sys.executable, "-I", "-B", SCRIPT, revision, pin, root]
        if archive:
            args.append("file:" + archive)
        result = subprocess.run(
            args,
            cwd=self.directory,
            check=False,
            capture_output=True,
            timeout=PROCESS_SECONDS,
            env={
                "HARNESS_RUNNER_DIR": str(self.store),
                "HARNESS_RUNNER_FILE": str(self.legacy),
            },
        )
        target = root / "bin/harness"
        if expected is None:
            self.assertNotEqual(result.returncode, 0)
            self.assertFalse(target.exists())
        else:
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(target.read_bytes(), expected)

    def test_select_each_archive_during_upgrade_and_rollback(self):
        old = self.legacy.read_bytes()
        new = gzip.compress(GOOD + b"next", mtime=0)
        first = hashlib.sha256(old).hexdigest()
        second = hashlib.sha256(new).hexdigest()
        rev = "b" * 40
        label = f"harness-v1\n{rev}\n{HOST.sysname}\n{HOST.machine}\n"
        pin = hashlib.sha256(label.encode() + GOOD + b"next").hexdigest()
        (self.store / f"{first}.gz").write_bytes(old)
        (self.store / f"{second}.gz").write_bytes(new)
        self.restore(REV, digest(REV), first, GOOD)
        self.restore(rev, pin, second, GOOD + b"next")
        self.restore(REV, digest(REV), first, GOOD)
        (self.store / f"{first}.gz").unlink()
        self.restore(REV, digest(REV), first, None)
        self.restore(rev, pin, second, GOOD + b"next")

    def test_native_selection_refuses_mistakes_without_trying_a_neighbor(self):
        pin = digest(REV)
        native = self.store / pin
        native.write_bytes(GOOD)
        self.restore(REV, pin, None, GOOD)
        native.write_bytes(GOOD + b"changed")
        self.restore(REV, pin, None, None)
        native.unlink()
        self.legacy.write_bytes(GOOD)
        native.symlink_to(self.legacy)
        self.restore(REV, pin, None, None)
        native.unlink()
        self.restore(REV, pin, None, None)
        native.write_bytes(GOOD)
        self.store = Path(self.store.name)
        self.restore(REV, pin, None, None)

    def stage(self, source):
        return subprocess.run(
            [sys.executable, "-I", "-B", SCRIPT, REV, "--stage", source, self.store],
            cwd=self.directory,
            capture_output=True,
            timeout=PROCESS_SECONDS,
            check=False,
        )

    def test_stage_packs_repeated_sections_within_the_standard_gzip_size(self):
        image = self.directory / "trusted"
        data = GOOD + bytes(range(256)) * 1024
        image.write_bytes(data)
        result = self.stage(image)
        self.assertEqual(result.returncode, 0, result.stderr)
        (archive,) = self.store.glob("*.gz")
        packed = archive.read_bytes()
        self.assertLessEqual(len(packed), len(gzip.compress(data, 6, mtime=0)))
        self.assertEqual(gzip.decompress(packed), data)

    def test_stage_is_repeatable_and_never_replaces_an_existing_archive(self):
        image = self.directory / "trusted"
        image.write_bytes(GOOD)
        first = self.stage(image)
        self.assertEqual(first.returncode, 0, first.stderr)
        pins = tomllib.loads(first.stdout.decode())
        self.assertEqual(pins["runner_fingerprint"], digest(REV))
        archive = pins["runner_archive"].removeprefix("file:")
        target = self.store / f"{archive}.gz"
        self.assertEqual(hashlib.sha256(target.read_bytes()).hexdigest(), archive)
        self.assertEqual(gzip.decompress(target.read_bytes()), GOOD)
        original = target.stat().st_ino
        repeat = self.stage(image)
        self.assertEqual(repeat.returncode, 0, repeat.stderr)
        self.assertEqual(repeat.stdout, first.stdout)
        self.assertEqual(target.stat().st_ino, original)
        self.restore(REV, digest(REV), archive, GOOD)
        target.unlink()
        target.write_bytes(b"wrong")
        conflict = self.stage(image)
        self.assertNotEqual(conflict.returncode, 0)
        self.assertEqual(conflict.stdout, b"")
        self.assertEqual(target.read_bytes(), b"wrong")
        self.assertEqual(list(self.store.iterdir()), [target])

    def test_partial_or_invalid_input_never_leaves_a_pin(self):
        image = self.directory / "trusted"
        for data in (b"", b"not a runner"):
            image.write_bytes(data)
            result = self.stage(image)
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(result.stdout, b"")
            self.assertIn(b"runner-stage:", result.stderr)
            self.assertIn(b"\nhelp:", result.stderr)
        image.write_bytes(GOOD)
        with image.open("ab") as stream:
            stream.truncate(128 * 1024 * 1024 + 1)
        self.assertNotEqual(self.stage(image).returncode, 0)
        self.assertEqual(list(self.store.iterdir()), [])

class WorkerImage(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        self.store = self.root / "private-worker"
        self.store.mkdir()
        self.project = self.root / "project.toml"
        self.path_file = self.root / "job-path"
        self.write_pins()

    def write_pins(self, archive="", revision=REV):
        self.project.write_text(
            f'[harness]\nrunner_rev = "{revision}"\n[ci]\n'
            f'runner_fingerprint = "{digest(revision)}"\nrunner_archive = "{archive}"\n'
        )

    def run_helper(self, *arguments, **variables):
        result = subprocess.run(
            [sys.executable, "-I", "-B", SCRIPT, *arguments],
            cwd=self.root, capture_output=True, timeout=PROCESS_SECONDS, check=False,
            env={"PATH": str(self.root), "RUNNER_TEMP": str(self.root),
                 "GITHUB_PATH": str(self.path_file), **variables},
        )
        self.assertNotIn(b"private-worker", result.stderr + result.stdout)
        self.assertNotIn(b"Traceback", result.stderr)
        self.assertFalse(self.path_file.exists())
        return result

    def check_image(self, reason=None, **variables):
        original = set(self.root.iterdir())
        result = self.run_helper("--check-image", self.project, **variables)
        self.assertEqual(set(self.root.iterdir()), original)
        if reason is None:
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn(b"local copy matches the project pins", result.stdout)
            self.assertNotIn(b"restored", result.stdout)
        else:
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(reason, result.stderr)
            self.assertEqual(result.stdout, b"")

    def test_check_image_copies_but_never_executes_or_keeps_the_candidate(self):
        image = self.store / "native"
        image.write_bytes(GOOD)
        image.chmod(0o755)
        self.check_image(HARNESS_RUNNER_FILE=str(image))
        self.write_pins(revision=REV[:40])
        self.check_image(HARNESS_RUNNER_FILE=str(image))
        image.write_bytes(GOOD + b"changed")
        self.check_image(b"fingerprint", HARNESS_RUNNER_FILE=str(image))

    def test_check_image_uses_the_same_directory_and_archive_as_ci(self):
        data = gzip.compress(GOOD, mtime=0)
        expected = hashlib.sha256(data).hexdigest()
        self.write_pins(archive="file:" + expected)
        legacy = self.root / "legacy"
        legacy.write_bytes(data)
        variables = {"HARNESS_RUNNER_DIR": str(self.store), "HARNESS_RUNNER_FILE": str(legacy)}
        self.check_image(b"image-missing", **variables)
        target = self.store / (expected + ".gz")
        target.write_bytes(data)
        self.check_image(**variables)
        target.write_bytes(data + b"extra")
        self.check_image(b"archive-digest", **variables)
        self.assertEqual(target.read_bytes(), data + b"extra")

    def test_check_image_rejects_remote_sources_without_a_request(self):
        curl = self.root / "curl"
        curl.write_text("#!/bin/sh\n: > requested\n")
        curl.chmod(0o755)
        self.write_pins(archive="github:" + "a" * 64)
        self.check_image(b"local-only")
        self.assertFalse((self.root / "requested").exists())

    def test_check_image_rejects_malformed_and_oversized_project_files(self):
        for data in (b"", b"private-worker =", b"ci=42", b"\xff", b"x" * (1024 * 1024 + 1)):
            self.project.write_bytes(data)
            self.check_image(b"project-pins")

    def test_check_image_matches_the_generator_for_a_padded_revision(self):
        image = self.store / digest(REV)
        image.write_bytes(GOOD)
        self.project.write_text(self.project.read_text().replace(REV, f" {REV} "))
        self.check_image(HARNESS_RUNNER_DIR=str(self.store))

    def test_check_image_rejects_separators_that_rust_does_not_trim(self):
        image = self.store / digest(REV)
        image.write_bytes(GOOD)
        base = self.project.read_text()
        for separator in (r"\u001c", r"\u001d", r"\u001e", r"\u001f"):
            with self.subTest(separator=separator):
                text = base.replace(REV, separator + REV)
                self.assertEqual(tomllib.loads(text)["harness"]["runner_rev"].strip(), REV)
                self.project.write_text(text)
                self.check_image(b"project-pins", HARNESS_RUNNER_DIR=str(self.store))

    def test_check_image_reports_a_special_file_without_following_it(self):
        image = self.store / digest(REV)
        image.symlink_to(self.project)
        self.check_image(b"image-read", HARNESS_RUNNER_DIR=str(self.store))
        image.unlink()
        os.mkfifo(image)
        self.check_image(b"image-read", HARNESS_RUNNER_DIR=str(self.store))

    def test_check_image_refuses_invalid_file_and_revision_pins(self):
        for archive in ("file:bad", "url:private-worker", "0" * 64):
            self.write_pins(archive=archive)
            self.check_image(b"project-pins")
        self.write_pins(revision="private-worker")
        self.check_image(b"project-pins")

    def test_restore_diagnoses_misses_without_printing_worker_data(self):
        image = self.store / "input"
        image.write_bytes(GOOD)
        invalid = b"private-worker"
        bad_archive = "file:" + hashlib.sha256(invalid).hexdigest()
        cases = [
            ({}, [], b"image-unset"),
            ({"HARNESS_RUNNER_DIR": "private-worker"}, [], b"image-path"),
            ({"HARNESS_RUNNER_DIR": str(self.store)}, [], b"image-missing"),
            ({"HARNESS_RUNNER_FILE": str(image)}, ["file:" + "0" * 64], b"archive-digest"),
        ]
        for variables, trailing, expected in cases:
            result = self.run_helper(REV, digest(REV), self.root, *trailing, **variables)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(expected, result.stderr)
        image.write_bytes(invalid)
        result = self.run_helper(REV, digest(REV), self.root, bad_archive, HARNESS_RUNNER_FILE=str(image))
        self.assertIn(b"archive-format", result.stderr)
        self.assertFalse((self.root / "bin").exists())
