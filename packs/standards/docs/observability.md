# Observability

Status: **Decided**
Owner: the owner
Date: 2026-12-05

These rules cover traces and OpenTelemetry (OTel) metrics. `harness/telemetry.toml` lists every span, attribute, metric and value set.

### OBS-01 Telemetry is off until the user turns it on

- Rule: Only `OTEL_EXPORTER_OTLP_ENDPOINT` or the user configuration layer enables export. Otherwise the project opens no telemetry connection. Ignore telemetry settings in project files and warn about them. Never send usage data or crash reports.

### OBS-02 Span names come from a fixed list

- Rule: Use only literal span names from `harness/telemetry.toml`, in the form `<project>.<area>.<operation>`. Never include an ID, URL, path, argument or server text. A protocol method uses its own name, with the target in an attribute.

### OBS-05 OTel metric names follow the conventions

- Rule: Use the semantic convention name if one exists, else `<project>.<area>.<thing>`. Record durations as histograms in seconds, and counters without the `_total` suffix.

### OBS-06 Attribute values on OTel metrics come from bounded sets

- Rule: Limit each metric attribute to a bounded set, such as error kinds. Never use a caller, session, request or run ID, a URL, a path or free external text.

### OBS-07 No secret or payload enters telemetry

- Rule: Keep these out of spans, attributes, metrics and log fields: secrets, tokens, call arguments and results, prompt variables, user answers, environment values, file contents, script source, child process error text, and the query or user part of a URL.

The only external text allowed is a name that the span table permits, cleaned and cut to a length limit. An audit log records argument key names and types. An opt-in for payloads needs an ADR.

### OBS-08 Telemetry never fails or slows a call

- Rule: Export outside the call path with its own timeout and a bounded queue. Log an exporter error once. Count a loss from a full queue in `<project>.telemetry.dropped`. Flush within the shutdown deadline.

### OBS-09 Logs follow CODE-44 and join their trace

- Rule: With export on, each log event inside a span has the trace ID and span ID as fields. With export off, logs have no trace fields.
