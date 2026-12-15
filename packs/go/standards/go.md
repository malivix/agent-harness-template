# Go supplement

Status: **Proposed**
Owner: the owner
Date: 2026-12-15

Use the Go pack with the project standards.

## 1. Steps

| Step | Tool | Row | Stage |
| --- | --- | --- | --- |
| `go-format` | `gofmt -l` | QM-01 | gate |
| `go-vet` | `go vet` | QM-05 | gate |
| `go-test` | `gotestsum` with a JUnit report | QM-38 | gate |
| `go-lint` | `golangci-lint run` (v2 text output) | QM-05 | gate, full tier |
| `go-race` | `gotestsum` with `go test -race -count=1 ./...` | QM-38 | gate, full tier |
| `go-vuln` | `govulncheck` | QM-64 | report, CI only |
| `test-lists` | `go test -list . ./...` | QM-40 | report |

Each step runs in the module folder.
The full race check runs in each configured Go module.
Compare the `go.mod` paths with the `go-race` steps in `harness/gates.toml`.
The check needs a [supported platform and cgo](https://go.dev/doc/articles/race_detector#Requirements).
Install a C compiler on systems other than macOS.
The detector can only find races on paths that the tests run.

## 2. Rule mappings

- For CODE-02, set `funlen`, `gocyclo` and `nestif` in the project’s `.golangci.yml` to the QM-10 to QM-12 limits.
- CODE-05 (meaning in types): a named type per unit of meaning; no bare `string` for an ID that crosses a package.
- CODE-18, CODE-19: wrap an error once with `%w` and the operation that failed; handle it once.
- CODE-30 (deterministic tests): inject the clock; no `time.Sleep` in a test.
- SEC-05, SEC-06: `go.sum` is committed; a new version waits out the cooldown.

## 3. Tools

Use the Go toolchain from the module for `gofmt` and `go vet`.
Run `harness tools install` for `golangci-lint`, `gotestsum` and `govulncheck`.
Keep their versions in `harness/tools.toml`. Remove duplicate `go install` lines from CI setup.
