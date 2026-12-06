# Observability

Status: **Decided**
Owner: the owner
Date: 2026-12-05

Span and OTel metric names, trace context, and what never enters telemetry. Only the owner changes a rule. Log events: [CODE-44](code.md#code-44-log-events-use-a-literal-message-and-listed-fields). Signals: the observability section of [architecture.md](../architecture/architecture.md). `harness/telemetry.toml` is the registry of every span, attribute and OTel metric, with value sets. Until telemetry code exists, every rule is review.

## 1. Off by default and local

### OBS-01 Telemetry is off until the user turns it on

- Rule: With no OTel config, the project builds no exporter and opens no telemetry connection. Only `OTEL_EXPORTER_OTLP_ENDPOINT` or the user's own config layer turns export on; a project-level config file or any other shared config source that sets telemetry is ignored with a warning. The project never sends usage data or crash reports.
- Checked by: `review`.

## 2. Spans

### OBS-02 Span names come from a fixed list

- Rule: Every span name is a literal in `harness/telemetry.toml`, never holding an ID, URL, path, argument or server text. A span for a protocol method uses the method alone, with the target in an attribute. Own spans use `<project>.<area>.<operation>`. Instrumentation skips arguments by default and takes a literal name.
- Checked by: `review`.

The span table (name, kind, where) lives in `harness/telemetry.toml`, not here.

## 3. OTel metrics

### OBS-05 OTel metric names follow the conventions

- Rule: An OTel metric reuses a semantic-convention name where one exists; otherwise it is `<project>.<area>.<thing>`. A duration is a histogram in seconds. A counter has no `_total` suffix. Each OTel metric is listed in `harness/telemetry.toml` with its unit.
- Checked by: `review`.

### OBS-06 Attribute values on OTel metrics come from bounded sets

- Rule: Each OTel metric attribute has a bounded value set, such as the error kind or a configured target ID. Never use a caller, session, request or run ID, a URL, a path or free outside text on an OTel metric. The SDK view caps series per instrument at the limit that `harness/telemetry.toml` sets.
- Checked by: `review`.

## 4. What never enters telemetry

### OBS-07 No secret or payload enters telemetry

- Rule: No span, attribute, OTel metric or log field holds a secret, a token or a payload: call arguments or results, prompt variables, user answers, environment values, file contents, script source, a child process's stderr or error text, or a URL's query or user info. The only outside text allowed is a cleaned name (control characters stripped, length capped) that the span table marks as allowed.
- Checked by: `review`.

An audit log records argument key names and types, never values. A payload opt-in needs an ADR.

## 5. Failure and logs

### OBS-08 Telemetry never fails or slows a call

- Rule: An exporter error is logged once and the data is dropped. The export queue is bounded; a full queue drops and counts in a `<project>.telemetry.dropped` metric. Export runs off the call path with its own timeout. Shutdown flushes under the project's shutdown deadline.
- Checked by: `review`.

### OBS-09 Logs follow CODE-44 and join their trace

- Rule: Log events follow [CODE-44](code.md#code-44-log-events-use-a-literal-message-and-listed-fields). When export is on, an event inside a span carries that span's trace ID and span ID as fields; with export off, logs carry no trace fields.
- Checked by: `review`.

## Not in the template

Project rules of the source project, dropped because they name its own product (see `docs/provenance.toml` in the template repository).

| ID | Why |
| --- | --- |
| OBS-03 | Required span attributes of one product's protocol spans. |
| OBS-04 | Trace context edges between one product's processes. |
