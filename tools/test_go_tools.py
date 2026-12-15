"""Exercise the Go worker image without installing Go or running cached programs."""

import hashlib
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).with_name("ci_tools.py").resolve()
KEYS = ("golangci-lint", "gotestsum", "govulncheck")


class GoRestore(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        self.image = self.root / "image"
        self.image.mkdir()
        self.target = self.root / ".harness/tools"
        self.pins = self.root / "harness/tools.toml"
        self.pins.parent.mkdir()
        self.pins.write_text(
            "".join(
                f'[tool.{key}]\nversion = "1.2.3"\nsource = "https://example.test/{key}"\n'
                f'install = "go"\npackage = "example.test/{key}"\n'
                for key in KEYS
            )
            + '[tool.lychee]\nversion = "0.24.2"\n'
        )
        for key in KEYS:
            (self.image / key).write_text("#!/bin/sh\ntouch executed\n")
            (self.image / key).chmod(0o755)
            (self.root / (key + ".json")).write_text(
                json.dumps(
                    {
                        "GoVersion": "go1.27.5",
                        "Path": "example.test/" + key,
                        "Main": {"Path": "example.test/" + key, "Version": "v1.2.3"},
                        "Settings": [
                            {"Key": "GOOS", "Value": "linux"},
                            {"Key": "GOARCH", "Value": "amd64"},
                        ],
                    }
                )
            )
        compiler = self.root / "go"
        compiler.write_text("""#!/bin/sh
set -eu
test "$GOPROXY" = off
test "$GOENV" = off
test "$GOTOOLCHAIN" = go1.27.5
test -z "${UNRELATED_MARKER:-}"
if test "$*" = version; then
    cat compiler
elif test "$1 $2 $3" = 'version -m -json'; then
    echo probe >> reads
    cat "${4##*/}.json"
else
    exit 1
fi
""")
        compiler.chmod(0o755)
        self.compiler = self.root / "compiler"
        self.compiler.write_text("go version go1.27.5 linux/amd64\n")

    def invoke(self, pin=None, status=0, *, option="--expect"):
        mode = ["--fingerprint"] if pin is None else [option, pin]
        result = subprocess.run(
            [sys.executable, "-I", "-B", SCRIPT, "--pack", "go", self.image, *mode],
            env={
                "PATH": str(self.root) + os.pathsep + os.environ["PATH"],
                "GOTOOLCHAIN": "go1.27.5",
                "UNRELATED_MARKER": "marker",
            },
            cwd=self.root,
            check=False,
            timeout=10,
            capture_output=True,
            text=True,
        )
        self.assertEqual(result.returncode, status, result.stderr)
        self.assertFalse((self.root / "executed").exists())
        if status == 1 and option == "--stage":
            self.assertEqual(result.stdout, "")
            self.assertIn("tool-stage:", result.stderr)
            self.assertNotIn(str(self.root), result.stderr)
        elif status == 1:
            self.assertEqual(result.stdout, "")
            self.assertRegex(
                result.stderr,
                r"^tool-fingerprint: cannot fingerprint the Go pack tools[^\n]*\nhelp: check the pins, compiler and files\n$",
            )
        if pin is None or "miss" in result.stdout:
            self.assertFalse(self.target.exists())
        return result.stdout.strip()

    def test_store_checks_go_build_metadata_before_staging(self):
        store = self.root / "store"
        store.mkdir()
        pin = self.invoke()
        self.compiler.write_text("go version go1.27.4 linux/amd64\n")
        self.invoke(store, 1, option="--stage")
        self.assertEqual(list(store.iterdir()), [])
        self.compiler.write_text("go version go1.27.5 linux/amd64\n")
        self.assertEqual(self.invoke(store, option="--stage"), pin)
        self.image = store / pin
        self.assertIn("restored three Go", self.invoke(pin, option="--require"))

    def test_required_restore_uses_the_same_go_image(self):
        pin = self.invoke()
        self.assertIn(
            "restored three Go pack tools", self.invoke(pin, option="--require")
        )
        for key in KEYS:
            self.assertEqual(
                (self.target / "bin" / key).read_bytes(),
                (self.image / key).read_bytes(),
            )

    def test_exact_tools_without_importing_image_records(self):
        pin = self.invoke()
        self.assertRegex(pin, "^[0-9a-f]{64}$")
        (self.image / "other").touch()
        records = self.image.parent / "sha256"
        records.mkdir()
        (records / KEYS[0]).write_text("0" * 64)
        self.assertIn("restored three Go", self.invoke(pin))
        self.assertEqual(
            sorted(p.name for p in (self.target / "bin").iterdir()), list(KEYS)
        )
        for key in KEYS:
            binary = self.target / "bin" / key
            self.assertEqual(binary.read_bytes(), (self.image / key).read_bytes())
            self.assertTrue(os.access(binary, os.X_OK))
            digest = hashlib.sha256(binary.read_bytes()).hexdigest()
            self.assertEqual((self.target / "sha256" / key).read_text().strip(), digest)

    def test_cache_miss_never_probes_an_image_or_installs_partial_tools(self):
        pin = self.invoke()
        file = self.image / KEYS[-1]
        file.write_text("different")
        self.assertIn("miss", self.invoke(pin))
        file.unlink()
        self.assertIn("miss", self.invoke(pin))
        self.assertEqual((self.root / "reads").read_text().splitlines(), ["probe"] * 3)

    def test_changed_compiler_or_pins_miss(self):
        pin = self.invoke()
        self.compiler.write_text("go version go1.27.6 linux/amd64\n")
        self.assertIn("miss", self.invoke(pin))
        self.compiler.write_text("go version go1.27.5 linux/amd64\n")
        self.pins.write_text(self.pins.read_text().replace("0.24.2", "0.24.3"))
        self.assertIn("miss", self.invoke(pin))

    def test_wrong_build_cannot_get_a_fingerprint(self):
        metadata = self.root / (KEYS[0] + ".json")
        original = metadata.read_text()
        for value in (
            "go1.27.5",
            "example.test/golangci-lint",
            "v1.2.3",
            "linux",
            "amd64",
        ):
            with self.subTest(value=value):
                metadata.write_text(original.replace(value, "other"))
                self.invoke(status=1)

    def test_incomplete_or_replaced_build_metadata_is_not_a_pin(self):
        metadata = self.root / (KEYS[0] + ".json")
        report = json.loads(metadata.read_text())
        for key in ("Path", "GoVersion", "Main", "Settings"):
            with self.subTest(key=key):
                metadata.write_text(
                    json.dumps({k: v for k, v in report.items() if k != key})
                )
                self.invoke(status=1)
        report["Main"]["Replace"] = {}
        metadata.write_text(json.dumps(report))
        self.invoke(status=1)
