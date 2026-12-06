# Go supplement

Status: **Proposed**
Owner: the owner
Date: 2026-12-05

The go pack's tools, steps and rule mappings. It adds to the template's standards and reuses their rule IDs; it adds no rule of its own.

## 1. Steps

| Step | Tool | Row | Stage |
| --- | --- | --- | --- |
| `go-format` | `gofmt -l` | QM-01 | gate |
| `go-vet` | `go vet` | QM-05 | gate |
| `go-test` | `gotestsum` with a JUnit report | QM-38 | gate |
| `go-lint` | `golangci-lint run` (v2 text output) | QM-05 | gate, full tier |
| `go-vuln` | `govulncheck` | QM-64 | report, CI only |
| `test-lists` | `go test -list . ./...` | QM-40 | report |

Each step runs in the module folder.

## 2. Rule mappings

- CODE-02 (size limits): golangci-lint `funlen`, `gocyclo` and `nestif` with the QM-10 to QM-12 numbers, set in `.golangci.yml`.
- CODE-05 (meaning in types): a named type per unit of meaning; no bare `string` for an ID that crosses a package.
- CODE-18, CODE-19: wrap an error once with `%w` and the operation that failed; handle it once.
- CODE-30 (deterministic tests): inject the clock; no `time.Sleep` in a test.
- SEC-05, SEC-06: `go.sum` is committed; a new version waits out the cooldown.

## 3. Tools

`gotestsum` and `govulncheck` install with `go install` at a pinned version (the CI setup lines). The runner has no pinned install kind for Go tools yet, so `harness/tools.toml` lists none.
