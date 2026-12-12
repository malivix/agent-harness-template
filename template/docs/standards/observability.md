# Observability

Status: **Decided**
Owner: the owner
Date: 2026-12-05

These rules cover span names, OpenTelemetry (OTel) metric names, trace context and exclusions from telemetry. Only the owner changes a rule. See [CODE-44](code.md#code-44-log-events-use-a-literal-message-and-listed-fields) for log events and the observability section of [architecture.md](../architecture/architecture.md) for signals. The registry in `harness/telemetry.toml` lists all spans, attributes, OTel metrics and value sets. Until the project has telemetry code, review covers every rule.

## 1. Off by default and local

### OBS-01 Telemetry is off until the user turns it on

- Rule: Without OTel settings, the project creates no exporter and opens no telemetry connection. Only `OTEL_EXPORTER_OTLP_ENDPOINT` or the user configuration layer can enable export. Never send usage data or crash reports.
- Checked by: `review`.

Ignore telemetry settings in project files and all other shared configuration sources. Issue a warning for such settings.

## 2. Spans

### OBS-02 Span names come from a fixed list

- Rule: Use only literal span names from `harness/telemetry.toml`. Never include an ID, URL, path, argument or server text in a name.
- Checked by: `review`.

For a protocol method, use only its name. Put the target in an attribute. Use `<project>.<area>.<operation>` for project spans. Instrumentation takes a literal name and skips arguments by default.

See `harness/telemetry.toml` for the name, kind and location of each span.

## 3. OTel metrics

### OBS-05 OTel metric names follow the conventions

- Rule: Use the semantic convention name for an OTel metric if one exists. Otherwise use `<project>.<area>.<thing>`.
- Checked by: `review`.

Record durations as histograms in seconds. Omit the `_total` suffix on counters. List each OTel metric and its unit in `harness/telemetry.toml`.

### OBS-06 Attribute values on OTel metrics come from bounded sets

- Rule: Limit each OTel metric attribute to a bounded set, such as error kinds or configured target IDs. Never use a caller, session, request or run ID, a URL, a path or free external text on an OTel metric. The SDK view limits series per instrument to the value in `harness/telemetry.toml`.
- Checked by: `review`.

## 4. What never enters telemetry

### OBS-07 No secret or payload enters telemetry

- Rule: Keep secrets, tokens and payloads out of spans, attributes, OTel metrics and log fields. Exclude call arguments and results, prompt variables, user answers, environment values, file contents and script source. Also exclude stderr or error text from child processes and the query or user information in URLs.
- Checked by: `review`.

The only permitted external text is a name that the span table explicitly allows. Remove control characters and limit the length of that name.

An audit log records argument key names and types. Never record the values. An opt-in for payloads requires an ADR.

## 5. Failure and logs

### OBS-08 Telemetry never fails or slows a call

- Rule: Log an exporter error once and discard the data. Limit the export queue. If the queue is full, discard the data and count the loss in `<project>.telemetry.dropped`.
- Checked by: `review`.

Run export outside the call path with a separate timeout. Flush the queue within the project shutdown deadline.

### OBS-09 Logs follow CODE-44 and join their trace

- Rule: Follow [CODE-44](code.md#code-44-log-events-use-a-literal-message-and-listed-fields) for log events. With export on, each event inside a span includes the trace ID and span ID of that span as fields. With export off, omit all trace fields from logs.
- Checked by: `review`.

## Not in the template

Project rules of the source project, dropped because they name its own product (see `docs/provenance.toml` in the template repository).

| ID | Why |
| --- | --- |
| OBS-03 | Required span attributes of one product's protocol spans. |
| OBS-04 | Trace context edges between one product's processes. |
