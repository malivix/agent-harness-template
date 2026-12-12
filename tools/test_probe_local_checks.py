"""Keep example commands inside their disposable project."""

import json
import os
import subprocess
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory


class LocalChecksTest(unittest.TestCase):
    def test_inherited_settings_cannot_redirect_the_sync(self):
        with TemporaryDirectory() as test, TemporaryDirectory() as other:
            overrides = dict.fromkeys(
                (
                    "UV_PROJECT_ENVIRONMENT",
                    "UV_PROJECT",
                    "UV_DIRECTORY",
                    "VIRTUAL_ENV",
                    "UV_CONFIG_FILE",
                    "MAKEFLAGS",
                    "MAKEFILES",
                    "PYTHONPATH",
                ),
                other,
            )
            root = Path(test).resolve()
            driver = (
                "import sys; from pathlib import Path; from probe_local_checks import run; "
                "print(run(Path(sys.argv[1]), sys.executable, '-I', '-c', sys.argv[2]))"
            )
            report = "import json, os; print(json.dumps(dict(os.environ)))"
            result = subprocess.run(
                [sys.executable, "-B", "-c", driver, str(root), report],
                cwd=Path(__file__).resolve().parent,
                env={"PATH": os.environ["PATH"], **overrides},
                capture_output=True,
                text=True,
                timeout=10,
                check=True,
            )
            env = json.loads(result.stdout)
            self.assertEqual(env["UV_PROJECT_ENVIRONMENT"], str(root / ".venv"))
            self.assertFalse(
                set(overrides).intersection(env) - {"UV_PROJECT_ENVIRONMENT"}
            )
            self.assertEqual(env["UV_OFFLINE"], "1")
            self.assertEqual(env["UV_NO_CONFIG"], "1")
