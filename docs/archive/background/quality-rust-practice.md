# Rust practice for async, API design, compatibility, observability and licensing

Background research from the nexo project, dated 2026-11-28; kept unchanged. Links to nexo files may not resolve.

Date: 2026-11-28
Recheck: 2027-05-28
Scope: primary-source facts behind five standards: [async.md](../../../template/docs/standards/async.md), [api-design.md](../../../template/docs/standards/api-design.md), [compatibility.md](../../../template/docs/standards/compatibility.md), [observability.md](../../../template/docs/standards/observability.md) and [licensing.md](../../../template/docs/standards/licensing.md).
Status: research notes, **Proposed**. No claim here was checked by a second checker yet ([RES-08](../../../template/docs/standards/research.md#res-08-a-second-checker-verifies-key-claims)).

1. Question: which primary-source facts on async cancellation, API shape, SemVer, serde evolution, platform tiers, OpenTelemetry naming and licence tooling can nexo's rules rest on?
2. Class: New layer. It feeds five standards files. This note lists 34 sources, above the 15 of that class. clig.dev is a community guide, and the rest are primary.
3. Criteria: a primary source (official docs, spec, reference or tool source); read this session; a fact that changes a rule or its check.
4. Decision: the rule text, the `Checked by` tokens and the QM rows QM-130 to QM-141 proposed with those files.
5. Out of scope: picking the project licence, the OTel crate versions, and tool versions for `harness/tools.toml`.

## How to read this

- **[V]** means read this session at the primary source named. **[U]** means not confirmed. Labels follow [README.md](../../../template/docs/standards/README.md#status-words-and-evidence-labels).
- Web pages were read through a fetch tool that summarizes. Short quotes in this note come from those summaries. A figure or name quoted from a summary is **[V]** only where the summary quoted the page.
- clippy facts come from the local clone of `rust-clippy` at commit `6a58c259` (2026-11-27), the same clone rust-quality.md (rust pack) used. Lint groups on master can differ from the pinned toolchain (SP-14).
- `cargo-semver-checks` facts marked "source" come from its local clone, read with grep only.

## Terms

| Term | Meaning |
| --- | --- |
| cancel safe | A future that loses no data when dropped before it completes. |
| nursery | The clippy group of lints still under development. |
| semantic conventions | The OpenTelemetry spec of standard span, attribute and metric names. |
| REUSE | The FSFE spec for per-file licence and copyright statements. |

## Answer first

1. Tokio documents which calls are cancel safe, that a dropped `JoinHandle` detaches, that a `JoinSet` aborts on drop, and that a `TaskTracker` does not. These facts carry ASYNC-01 to ASYNC-04.
2. The Cargo SemVer reference settles three questions. It treats 0.y as the major number, makes `#[non_exhaustive]` the way to add variants in a minor release, and calls a `rust-version` raise minor.
3. `#[non_exhaustive]` has no effect inside its own crate and forces a `_` arm elsewhere. This conflicts with CODE-07 across workspace crates.
4. The OpenTelemetry MCP conventions exist at Development stability. They carry trace context in `params._meta` and mark tool arguments and results as opt-in sensitive attributes.
5. REUSE 3.3 with `REUSE.toml` can state every file's licence without file headers. Cargo can inherit `license` from the workspace.

## Findings

### 1. Async

#### 1.1 Cancellation safety

- The `select!` docs list as cancel safe: `mpsc::Receiver::recv`, `UnboundedReceiver::recv`, `broadcast::Receiver::recv`, `watch::Receiver::changed`, `TcpListener::accept`, `UnixListener::accept`, `signal::unix::Signal::recv`, `AsyncReadExt::read` and `read_buf`, `AsyncWriteExt::write` and `write_buf`, and `StreamExt::next` [V: tokio 1.54.1 `select!` docs].
- The same page lists as not cancel safe, with data loss: `read_exact`, `read_to_end`, `read_to_string` and `write_all`. It lists as not cancel safe because they queue for fairness: `Mutex::lock`, `RwLock::read`, `RwLock::write`, `Semaphore::acquire` and `Notify::notified` [V: same page].

#### 1.2 Task ownership and Send

- "A `JoinHandle` _detaches_ the associated task when it is dropped", and its return value is lost [V: tokio `JoinHandle` docs].
- When a `JoinSet` is dropped, all its tasks are aborted at once. `join_next` returns `None` when the set is empty [V: tokio `JoinSet` docs].
- "Dropping a `TaskTracker` does not abort the tasks." It keeps no return values and needs no `&mut` to spawn. Its `wait` completes when it is closed and empty [V: tokio-util 0.7.20 `TaskTracker` docs].
- clippy `future_not_send` is in the nursery group. Its docs say a future that is not `Send` fails far from its cause on a multithreaded executor [V: clippy source, `future_not_send.rs`].
- clippy `large_futures` is pedantic with a `future-size-threshold` default of `16 * 1024` bytes. `unused_async` is pedantic. `let_underscore_future` is suspicious [V: clippy source, `conf.rs` and lint files].

#### 1.3 Shutdown

- The tokio guide splits graceful shutdown into three parts: find when to stop, tell every task, and wait for them. It names `signal::ctrl_c`, `CancellationToken` and `TaskTracker`. It gives no deadline advice [V: tokio.rs shutdown topic].
- A started `spawn_blocking` task cannot be aborted. Runtime shutdown "will wait indefinitely" for started blocking tasks, unless `shutdown_timeout` is used [V: tokio `spawn_blocking` docs].

#### 1.4 CLI signal behavior

- clig.dev: on Ctrl-C, exit as soon as possible; add a timeout to clean-up code; say what a second Ctrl-C does; expect a start after clean-up never ran [V: clig.dev].

#### 1.5 Channels and locks

- A bounded `mpsc` channel "provides backpressure". An unbounded one has infinite capacity [V: tokio `mpsc` module docs].
- Tokio's `Mutex` docs prefer the std blocking mutex where it works. They say holding a std guard across `.await` "virtually never leads to correct concurrent code" [V: tokio `Mutex` docs].
- clippy `await_holding_lock` covers guards of `std::sync` and `parking_lot` mutexes, not tokio guards. `await_holding_refcell_ref` and `await_holding_invalid_type` are suspicious, and the latter reads `await-holding-invalid-types` from `clippy.toml` [V: clippy source, `await_holding_invalid.rs`, `conf.rs`].

### 2. API design

- The API Guidelines checklist includes these IDs. C-CASE, C-CONV, C-GETTER, C-ITER, C-FEATURE, C-COMMON-TRAITS, C-CONV-TRAITS, C-SEND-SYNC, C-GOOD-ERR, C-FAILURE, C-NEWTYPE, C-CUSTOM-TYPE, C-BUILDER, C-DEREF, C-DEBUG, C-SEALED, C-STRUCT-PRIVATE, C-NEWTYPE-HIDE and C-PERMISSIVE [V: API Guidelines checklist].
- C-SEALED: a private supertrait stops outside implementations, so methods can be added in a minor release. C-STRUCT-PRIVATE: private fields by default, public fields for passive data [V: API Guidelines future proofing].
- `#[must_use]` on a type, function or trait makes the `unused_must_use` lint fire on a dropped value. It takes a reason string. On a trait impl method it has no effect [V: Rust reference, diagnostics attributes].
- "Within the defining crate, `non_exhaustive` has no effect." Outside it, a match needs a wildcard arm [V: Rust reference, type system attributes].
- clippy `wildcard_enum_match_arm` on a non-exhaustive or hidden-variant enum suggests every known variant plus `_` [V: clippy source, `matches/match_wild_enum.rs` lines 144 to 177].
- Lint groups on master: `exhaustive_enums`, `exhaustive_structs`, `error_impl_error` and `partial_pub_fields` are restriction. `must_use_candidate`, `return_self_not_must_use`, `missing_errors_doc`, `missing_panics_doc` and `iter_without_into_iter` are pedantic. `double_must_use`, `must_use_unit`, `wrong_self_convention`, `new_without_default`, `from_over_into`, `should_implement_trait` and `manual_non_exhaustive` are style. `infallible_try_from` is suspicious, and its example is a `TryFrom` impl whose error type is `Infallible`. `fallible_impl_from` is nursery [V: clippy source, lint declarations].
- clippy's `avoid-breaking-exported-api` defaults to `true` [V: clippy source, `conf.rs` line 432].
- `tracing`'s `#[instrument]` records every argument by default, using `Debug` for types without `Value`. It supports `skip_all`, `skip`, `fields`, `name`, `err` and `level` [V: tracing 0.1.44 docs].

### 3. SemVer, features and contracts

- Cargo: for 0.y.z, a change in y is major and a change in z is minor. 0.0.z changes are always major [V: Cargo SemVer reference]. This confirms the reading GIT-12 marks unverified.
- Major in that reference: adding a public field to a struct with no private field; a new variant on an enum without `non_exhaustive`; a new trait item with no default; removing a feature; adding `#[non_exhaustive]` to an existing item. A raised `rust-version` is "possibly-breaking" and advised as minor [V: same page].
- Features are meant to be "_additive_". Cargo builds a dependency with the union of features. Removing a feature or moving public code behind one does not belong in a minor release [V: Cargo features reference].
- cargo-semver-checks: baseline flags `--baseline-version`, `--baseline-rev`, `--baseline-root` and `--baseline-rustdoc`. Exit 0 pass, 100 violations, 101 could not run. It misses type changes in fields and parameters, generics and lifetimes, and breaks under a feature subset. It does not treat an MSRV bump as major [V: README]. A `--workspace` flag exists, and `release_type` appears in source [V: source, `main.rs` line 439, `check_release.rs`].
- cargo-hack documents `--each-feature`, `--feature-powerset`, `--depth`, `--rust-version`, `--version-range`, `--exclude-features`, `--group-features`, `--no-dev-deps` and `--optional-deps` [V: cargo-hack README].
- clig.dev: keep changes additive; warn before a breaking change; human output may change, scripts use `--json` or `--plain` [V: clig.dev].

### 4. Serde and formats

- `deny_unknown_fields` errors on unknown fields. By default, unknown fields are ignored for self-describing formats. It is not supported with `flatten`. Container `default` fills missing fields from `Default` [V: serde container attributes].

### 5. Toolchain

- `rust-version` makes Cargo report an error on an older toolchain, for all targets of the package. Changing it "is assumed to be a minor incompatibility". The simplest policy is "always use the latest Rust version". The page warns against letting it drift from a stated policy [V: Cargo `rust-version` reference].

### 6. Platform tiers

- rustc tier 1 with host tools is "guaranteed to work", with tests after each change. Tier 2 with host tools is "guaranteed to build", with tests not always run. Tier 3 has no guarantees [V: rustc platform support].
- Tier 1: `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `aarch64-apple-darwin`, `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc`. Tier 2 with host tools: `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`, `x86_64-apple-darwin` [V: same page].
- In Rust 1.90.0, `x86_64-apple-darwin` "will be demoted to Tier 2 with host tools". The reason: GitHub ended free macOS x86_64 runners for public repositories, and tier 1 needs CI tests [V: Rust blog 2025-08-19].

### 7. OpenTelemetry

- MCP conventions: span name `{mcp.method.name} {target}`, or the method alone with no low-cardinality target. Client spans are `CLIENT`, server spans `SERVER`. `mcp.method.name` is required. `error.type`, `gen_ai.tool.name` and `jsonrpc.request.id` are conditionally required. `gen_ai.tool.call.arguments` and `gen_ai.tool.call.result` are opt-in and sensitive [V: semantic-conventions-genai `docs/gen-ai/mcp.md`].
- Trace context goes into `params._meta` as `traceparent`, `tracestate` and `baggage`, and the receiver extracts it as the remote parent. Spans and most `mcp.*` attributes are at Development stability [V: same page].
- `mcp.client.operation.duration` and `mcp.server.operation.duration` are histograms in seconds. The page also lists session duration metrics, which were not read [V for the first two; **[U]** for the session metrics].
- The MCP page moved out of the main semantic conventions repository [V: opentelemetry.io notice].
- Naming: lowercase; dots between namespaces; snake_case inside a component; no `_total` on counters; `.duration` for duration histograms; a custom prefix for application names; `otel.*` reserved [V: OTel naming conventions].
- The metrics SDK default cardinality limit is 2000 per instrument. Overflow goes to one series with `otel.metric.overflow = true` [V: OTel metrics SDK spec].

### 8. Licensing

- crates.io reads `license` as an SPDX 2.3 expression. The `/` separator is deprecated. `license-file` is for a nonstandard licence. `publish = false` blocks publishing [V: Cargo manifest reference].
- `[workspace.package]` can hold `license` and `license-file`, and members inherit with `license.workspace = true` [V: Cargo workspaces reference]. Whether `cargo package` copies root licence files into each member is **[U]**.
- REUSE 3.3 (2024-11-14) states licence by file comment, a `.license` sidecar, or `REUSE.toml` annotations. `LICENSES/` holds each used licence by SPDX ID. Every covered file needs a copyright and a licence, with listed exemptions such as root `LICENSE` files [V: REUSE spec 3.3]. What `reuse lint` checks was not on that page **[U]**.
- cargo-deny `[licenses]` keys: `allow`, `confidence-threshold` (default 0.8), `exceptions`, `clarify`, `private.ignore`, `private.registries`, `unused-allowed-license`, `include-dev`, `include-build` [V: cargo-deny licenses config docs].
- cargo-about generates a licence listing for all dependencies, with `cargo about init` and `cargo about generate about.hbs` [V: cargo-about README]. Its latest version was not stated **[U]**.
- The MIT text requires that the copyright and permission notice "shall be included in all copies or substantial portions of the Software" [V: SPDX MIT page].
- Apache-2.0 section 3 grants a patent licence from each contributor. Section 4(a) requires giving recipients a copy of the licence, and 4(d) requires passing on a NOTICE file's attributions [V: apache.org licence text].
- DCO 1.1 is a certification the contributor makes on contribution [V: developercertificate.org]. The `Signed-off-by:` line format was not on that page **[U]**.

## Evidence grades

Grades follow [RES-05](../../../template/docs/standards/research.md#res-05-grade-evidence-for-a-decision), one per answer-first point.

| Point | Grade | Reasons for each step down |
| --- | --- | --- |
| 1. tokio cancel safety and task holders | Moderate | Not run: docs only, no test on nexo code. |
| 2. Cargo SemVer and `rust-version` | High | Official reference of the tool that applies the rule. |
| 3. `non_exhaustive` against CODE-07 | High | Rust reference plus clippy source agree. |
| 4. OTel MCP conventions | Low | Development stability, so names can change; session metrics not read. |
| 5. REUSE and Cargo licence inheritance | Moderate | Not run: `cargo package` behavior and `reuse lint` untested (SQ-34). |

## Inferences

- Inference: since no crate is published yet, keeping `#[non_exhaustive]` off workspace-only enums keeps CODE-07's compile error. Only published crates need the future-proofing rules.
- Inference: a tool name is upstream text with no bound, so it belongs on spans, not on OTel metric attributes, despite the MCP metric conventions.
- Inference: a project file that can enable an exporter is a data leak path, like `trust = true` in a project file.
- Inference: a drain deadline of 10 s is a guess. No source gives one.
- Inference: an error code registry with constants generated from one file stops a code built at run time from escaping the check.

## Open questions

| Question | Spike |
| --- | --- |
| Nursery lints by name on the pinned toolchain | SQ-30 |
| Stop events on Windows and the exit code after a signal | SQ-31 |
| MCP conventions at the pinned OTel crates; session metrics | SQ-32 |
| cargo-about version, filters and bundled C code | SQ-33 |
| Root licence files in `cargo package`; own `REUSE.toml` reader against `reuse lint` | SQ-34 |
| Reporting ignored config keys with `serde_ignored` | SQ-35 |

## Unverified

- The `Signed-off-by:` trailer format and `git commit -s`.
- What `reuse lint` checks, and its exit codes.
- cargo-about's current version and its target and feature filters.
- The MCP session duration metrics.
- Whether `future_not_send` and `fallible_impl_from` work by name on the pinned toolchain.
- Whether each `disallowed-methods` path in the standards resolves on the pinned crate versions.
- Whether `cargo package` includes inherited root licence files.
- The licences of the QuickJS-NG C sources inside `rquickjs`.
- How `tracing-opentelemetry` maps span kinds and exposes trace IDs to a JSON log layer.

## Sources

All read on 2026-11-28.

| Source | URL or path | Supports |
| --- | --- | --- |
| tokio `select!` docs, 1.54.1 | https://docs.rs/tokio/latest/tokio/macro.select.html | 1.1 |
| tokio `JoinHandle` docs | https://docs.rs/tokio/latest/tokio/task/struct.JoinHandle.html | 1.2 |
| tokio `JoinSet` docs | https://docs.rs/tokio/latest/tokio/task/struct.JoinSet.html | 1.2 |
| tokio-util `TaskTracker` docs, 0.7.20 | https://docs.rs/tokio-util/latest/tokio_util/task/task_tracker/struct.TaskTracker.html | 1.2 |
| tokio graceful shutdown guide | https://tokio.rs/tokio/topics/shutdown | 1.3 |
| tokio `spawn_blocking` docs | https://docs.rs/tokio/latest/tokio/task/fn.spawn_blocking.html | 1.3 |
| tokio `mpsc` docs | https://docs.rs/tokio/latest/tokio/sync/mpsc/index.html | 1.5 |
| tokio `Mutex` docs | https://docs.rs/tokio/latest/tokio/sync/struct.Mutex.html | 1.5 |
| clippy source, commit 6a58c259 | local clone `repos/rust-clippy` | 1.2, 1.5, 2 |
| clig.dev | https://clig.dev/ | 1.4, 3 |
| Rust API Guidelines checklist | https://rust-lang.github.io/api-guidelines/checklist.html | 2 |
| Rust API Guidelines, future proofing | https://rust-lang.github.io/api-guidelines/future-proofing.html | 2 |
| Rust reference, diagnostics attributes | https://doc.rust-lang.org/reference/attributes/diagnostics.html | 2 |
| Rust reference, type system attributes | https://doc.rust-lang.org/reference/attributes/type_system.html | 2 |
| tracing `#[instrument]` docs, 0.1.44 | https://docs.rs/tracing/latest/tracing/attr.instrument.html | 2, 7 |
| Cargo SemVer reference | https://doc.rust-lang.org/cargo/reference/semver.html | 3 |
| Cargo features reference | https://doc.rust-lang.org/cargo/reference/features.html | 3 |
| cargo-semver-checks README and source | https://github.com/obi1kenobi/cargo-semver-checks; local clone `repos/cargo-semver-checks` | 3 |
| cargo-hack README | https://github.com/taiki-e/cargo-hack | 3 |
| serde container attributes | https://serde.rs/container-attrs.html | 4 |
| Cargo `rust-version` reference | https://doc.rust-lang.org/cargo/reference/rust-version.html | 5 |
| rustc platform support | https://doc.rust-lang.org/rustc/platform-support.html | 6 |
| Rust blog on the x86 macOS tier change | https://blog.rust-lang.org/2025/08/19/demoting-x86-64-apple-darwin-to-tier-2-with-host-tools | 6 |
| Apache License 2.0 | https://www.apache.org/licenses/LICENSE-2.0 | 8 |
| SPDX MIT licence text | https://spdx.org/licenses/MIT.html | 8 |
| OTel MCP semantic conventions | https://github.com/open-telemetry/semantic-conventions-genai/blob/main/docs/gen-ai/mcp.md | 7 |
| OTel naming conventions | https://opentelemetry.io/docs/specs/semconv/general/naming/ | 7 |
| OTel metrics SDK spec | https://opentelemetry.io/docs/specs/otel/metrics/sdk/ | 7 |
| Cargo manifest reference | https://doc.rust-lang.org/cargo/reference/manifest.html | 8 |
| Cargo workspaces reference | https://doc.rust-lang.org/cargo/reference/workspaces.html | 8 |
| REUSE spec 3.3 | https://reuse.software/spec-3.3/ | 8 |
| cargo-deny licenses config | https://embarkstudios.github.io/cargo-deny/checks/licenses/cfg.html | 8 |
| cargo-about README | https://github.com/EmbarkStudios/cargo-about | 8 |
| Developer Certificate of Origin | https://developercertificate.org/ | 8 |

## Search log

2026-11-28. Most sources were opened by known URL. One web search: "x86_64-apple-darwin demoted to tier 2 Rust release", which returned the Rust blog, RFC 3841 and the 1.90.0 release post. The first OTel MCP URL on opentelemetry.io returned a moved notice, which led to the semantic-conventions-genai repository. Local greps ran over the `rust-clippy` and `cargo-semver-checks` clones.
