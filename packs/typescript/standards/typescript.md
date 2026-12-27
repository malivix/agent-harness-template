# TypeScript supplement

Status: **Proposed**
Owner: the owner
Date: 2026-12-05

The typescript pack's tools, steps and rule mappings. It adds to the template's standards and reuses their rule IDs; it adds no rule of its own.

## 1. Steps

Each step runs what the project set up, and does not run in a project that does not use it (the `uses` key of the step).

| Step | Runs | When the project has | Row | Stage |
| --- | --- | --- | --- | --- |
| `ts-test` | `npm test` | a `test` script in `package.json` | QM-38 | gate |
| `ts-lint` | `npm run lint` | a `lint` script | QM-05 | gate |
| `ts-eslint` | `eslint --max-warnings 0` | an eslint config and no `lint` script | QM-05 | gate |
| `ts-types` | `tsc --noEmit` | `tsconfig.json` with no `references` | QM-05 (type part, **Proposed**) | gate |
| `ts-types-build` | `tsc --build`, which writes what the project builds | `tsconfig.json` with `references` | QM-05 (type part, **Proposed**) | gate |
| `ts-svelte` | `svelte-check` with the unit config | The unit lists `svelte-check` in dependencies or devDependencies. | QM-05 | gate |
| `ts-format` | `prettier --check` | a prettier config, or a script that calls prettier | QM-01 | gate |
| `ts-audit` | `npm audit` | `package-lock.json` | QM-64 | report, CI only |
| `ts-audit-pnpm` | `pnpm audit` | `pnpm-lock.yaml` | QM-64 | report, CI only |
| `test-lists` | `vitest list` | vitest | QM-40 | report |

The fast steps can use up to 180 seconds, or 205 seconds with a Svelte check. Keep the TypeScript compiler step: `ts-types` and `ts-svelte` each caught a fault that the other missed.
A `lint` script that calls prettier runs prettier twice. Keep both runs: `ts-format` checks only code files and reports each file.

Generate imported types before you run `ts-svelte`. Include components and code in `tsconfig.json`.
For a JavaScript unit, set the config path in the gate to its `jsconfig.json`.
Errors fail the check. Warnings stay in the log. A pass needs a final count of at least one file.

`ts-test` gives no result when `node --test`, vitest, jest or mocha says that no test ran. With another runner, the run prints a note that only the exit code was checked.

## 2. Rule mappings

- CODE-02 (size limits): eslint `max-lines-per-function`, `max-params`, `max-depth` and `complexity` with the QM-10 to QM-12 numbers.
- CODE-05 (meaning in types): `strict: true` in `tsconfig.json`; no `any` in a public signature; unions, not booleans, for modes.
- CODE-29 (fakes, not mocks): `vi.mock` only at an adapter boundary.
- CODE-30 (deterministic tests): fake timers, no real network.
- SEC-05, SEC-06: one lock file; a new version waits out the cooldown.

## 3. Tools

The tools are the unit's devDependencies, pinned by its lock file; the pack pins none. A step runs the copy in `<unit>/node_modules/.bin`, or in that folder of a parent up to the repository root. The generated CI workflow installs the dependencies first.
The pack does not set the Node version. A project that needs one sets it in its own `[ci] setup` line and package manager settings.
