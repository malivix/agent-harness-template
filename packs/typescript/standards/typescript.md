# TypeScript supplement

Status: **Proposed**
Owner: the owner
Date: 2026-12-05

The typescript pack's tools, steps and rule mappings. It adds to the template's standards and reuses their rule IDs; it adds no rule of its own.

## 1. Steps

| Step | Tool | Row | Stage |
| --- | --- | --- | --- |
| `ts-format` | `prettier --check` | QM-01 | gate |
| `ts-lint` | `eslint --max-warnings 0` | QM-05 | gate |
| `ts-types` | `tsc --noEmit` | QM-05 (type part, **Proposed**) | gate |
| `ts-test` | `vitest run` with a JUnit report | QM-38 | gate |
| `ts-audit` | `npm audit` | QM-64 | report, CI only |
| `test-lists` | `vitest list` | QM-40 | report |

The fast-tier timeouts sum to 90 seconds, so the pack fits beside the rust pack in the 480-second fast tier.

## 2. Rule mappings

- CODE-02 (size limits): eslint `max-lines-per-function`, `max-params`, `max-depth` and `complexity` with the QM-10 to QM-12 numbers.
- CODE-05 (meaning in types): `strict: true` in `tsconfig.json`; no `any` in a public signature; unions, not booleans, for modes.
- CODE-29 (fakes, not mocks): `vi.mock` only at an adapter boundary.
- CODE-30 (deterministic tests): fake timers, no real network.
- SEC-05, SEC-06: one lock file; a new version waits out the cooldown.

## 3. Tools

The tools are the unit's devDependencies. A step finds them on `PATH`, so put `<unit>/node_modules/.bin` on `PATH`; the generated CI workflow does.
