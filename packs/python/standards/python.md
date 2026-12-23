# Python supplement

Status: **Proposed**
Owner: the owner
Date: 2026-12-05

The python pack's tools, steps and rule mappings. It adds to the template's standards and reuses their rule IDs; it adds no rule of its own.

## 1. Steps

| Step | Tool | Row | Stage |
| --- | --- | --- | --- |
| `py-format` | `ruff format --check`; in code older than the harness, once `[tool.ruff.format]` is set | QM-01 | gate |
| `py-lint` | `ruff check`; in code older than the harness, once the project has ruff settings | QM-05 | gate |
| `py-lint-default` | `ruff check` for syntax errors, undefined names and comparisons that never hold, until then | QM-05 | gate |
| `py-security` | 14 security rules of Ruff, outside tests: `eval`, `exec`, `pickle`, `shell=True`, unsafe YAML, no certificate check, SQL from strings (**Proposed**). `# noqa: <rule>` accepts one line; with RUF100, set `external = ["S"]` under `[tool.ruff.lint]` | QM-05.security | report |
| `py-types` | `mypy`; in code older than the harness, once `[tool.mypy]` or `mypy.ini` is there | QM-05 (type part, **Proposed**) | gate |
| `py-test` | `pytest` with a JUnit report | QM-38 | gate |
| `py-audit` | `pip-audit` | QM-64 | report, CI only |
| `test-lists` | `pytest --collect-only -q` | QM-40 | report |

The catalogue has no type-check row. Type errors are build diagnostics, as they are inside the rust pack's lint row, so `py-types` reports under QM-05. A separate row waits for the owner.

## 2. Rule mappings

- CODE-02 (size limits): ruff rules `C901` (complexity), `PLR0913` (arguments) and `PLR0915` (statements) with the QM-10 to QM-12 numbers, set in `pyproject.toml` under `[tool.ruff.lint]`.
- CODE-05 (meaning in types): type hints on every public function; `mypy --strict` for new packages.
- CODE-29 (fakes, not mocks): `unittest.mock` only at an adapter boundary.
- CODE-30 (deterministic tests): no `time.sleep`, no real clock or network in a unit test.
- SEC-05, SEC-06: one lock file (`uv.lock` or pinned `requirements.txt`); a new version waits out the cooldown.

## 3. Tools

pytest and mypy import the project's packages, so they run from the project's own environment: `.venv` or `venv` in the unit's folder or a parent up to the repository root, else an active one on `PATH` when the pinned copy is absent. Make it with `uv sync`, or `python3 -m venv .venv` and `pip install`, with pytest (and mypy) in it. The generated CI workflow does the same. A project with no environment gets the pinned copies that `harness tools install` puts in `.harness/tools/bin`. They see the standard library and the project's own code only, and a failing row says so. ruff and pip-audit are always the pinned copies.
