# Python supplement

Status: **Proposed**
Owner: the owner
Date: 2026-12-05

The python pack's tools, steps and rule mappings. It adds to the template's standards and reuses their rule IDs; it adds no rule of its own.

## 1. Steps

| Step | Tool | Row | Stage |
| --- | --- | --- | --- |
| `py-format` | `ruff format --check` | QM-01 | gate |
| `py-lint` | `ruff check` | QM-05 | gate |
| `py-types` | `mypy` | QM-05 (type part, **Proposed**) | gate |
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

The pack runs the tools found on `PATH`. The runner has no pinned install kind for Python tools yet, so `harness/tools.toml` lists none; pin them in the lock file.
