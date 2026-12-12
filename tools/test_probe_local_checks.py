"""Keep example commands inside their disposable project."""

import json
import os
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

if __package__:
    from . import probe_local_checks
else:
    import probe_local_checks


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
            with patch.dict(os.environ, overrides):
                output = probe_local_checks.run(
                    root,
                    sys.executable,
                    "-I",
                    "-c",
                    "import json,os; print(json.dumps({k:v for k,v in os.environ.items() "
                    "if k.startswith(('UV_', 'MAKE','PYTHON','VIRTUAL_'))}))",
                )
            env = json.loads(output)
            self.assertEqual(env["UV_PROJECT_ENVIRONMENT"], str(root / ".venv"))
            self.assertFalse(
                set(overrides).intersection(env) - {"UV_PROJECT_ENVIRONMENT"}
            )
            self.assertEqual(env["UV_OFFLINE"], "1")
            self.assertEqual(env["UV_NO_CONFIG"], "1")
