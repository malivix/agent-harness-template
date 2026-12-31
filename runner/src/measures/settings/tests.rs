//! References left behind after a product stops emitting a name.
use crate::engine::answer::{Newness, Outcome, Reason};
use crate::measures::shape::tests::judged;

const ROW: &str = "broken-watch";
const ALERT: (&str, &str) = (
    "alerts/orders.yaml",
    "groups:\n  - name: orders\n    rules:\n      - alert: OrdersFailed\n        expr: orders_failed > 0\n",
);
const OLD: (&str, &str) = (
    "src/main.rs",
    "fn report(){ metrics::counter!(\"orders_failed\").increment(1); }",
);
const NEW: (&str, &str) = (
    "src/main.rs",
    "fn report(){ metrics::counter!(\"orders_rejected\").increment(1); }",
);
type Files<'a> = &'a [(&'a str, &'a str)];
fn run(old: Files<'_>, head: Files<'_>) -> Outcome {
    judged(ROW, head, Some(old)).outcome
}
fn found(out: Outcome, path: &str, line: u32, key: &str) {
    let Outcome::Found { rows, open, .. } = out else {
        panic!("{out:?}")
    };
    assert!(open.is_empty(), "{open:?}");
    let [(hit, Newness::New)] = rows.as_slice() else {
        panic!("{rows:?}")
    };
    assert_eq!(hit.place.path.as_deref(), Some(std::path::Path::new(path)));
    assert_eq!(hit.place.lines.unwrap().first, line);
    assert!(hit.text.contains(key), "{hit:?}");
}
fn quiet(out: &Outcome) {
    assert!(
        matches!(out, Outcome::Clear { .. } | Outcome::NotHere),
        "{out:?}"
    );
}
#[test]
fn an_unchanged_alert_loses_its_rust_counter() {
    found(
        run(&[OLD, ALERT], &[NEW, ALERT]),
        ALERT.0,
        5,
        "orders_failed",
    );
}
#[test]
fn the_producer_moved_to_another_file() {
    quiet(&run(&[OLD, ALERT], &[("src/other.rs", OLD.1), ALERT]));
}
#[test]
fn one_producer_remains() {
    let other = ("src/other.rs", OLD.1);
    quiet(&run(&[OLD, other, ALERT], &[NEW, other, ALERT]));
}
#[test]
fn an_external_name_has_no_lost_producer() {
    quiet(&run(&[ALERT], &[ALERT, NEW]));
}
#[test]
fn updating_the_alert_in_the_same_change_is_safe() {
    let updated = ALERT.1.replace("orders_failed", "orders_rejected");
    quiet(&run(&[OLD, ALERT], &[NEW, (ALERT.0, &updated)]));
}
#[test]
fn a_longer_identifier_is_not_a_reference() {
    let unrelated = ALERT.1.replace("orders_failed", "orders_failed_today");
    let other = (ALERT.0, unrelated.as_str());
    quiet(&run(&[OLD, other], &[NEW, other]));
}
#[test]
fn ordinary_text_is_not_telemetry() {
    let doc = ("README.md", "The old value is orders_failed.");
    quiet(&run(&[OLD, doc], &[NEW, doc]));
    let data = ("app.py", "label = 'orders_failed'");
    quiet(&run(&[data, ALERT], &[ALERT]));
}
#[test]
fn a_dashboard_refers_to_a_removed_python_gauge() {
    let source = (
        "app.py",
        "from prometheus_client import Gauge\njobs = Gauge('queue_size', 'pending jobs')",
    );
    let dashboard = (
        "dashboards/jobs.json",
        "{\n  \"panels\":[{\"targets\":[{\"expr\":\"max(queue_size)\"}]}]\n}",
    );
    found(
        run(&[source, dashboard], &[dashboard]),
        dashboard.0,
        2,
        "queue_size",
    );
}
#[test]
fn a_runbook_uses_a_removed_typescript_span() {
    let source = (
        "trace.ts",
        "export function begin(){return tracer.startSpan('cart.reserve');}",
    );
    let book = (
        "runbooks/orders.md",
        "# Checkout\n\nFind the span `cart.reserve` in the trace.",
    );
    found(run(&[source, book], &[book]), book.0, 3, "cart.reserve");
}
#[test]
fn a_runbook_names_a_removed_go_event() {
    let source = (
        "events.go",
        "package orders\nimport \"log/slog\"\nfunc Refund(){slog.Info(\"refund.sent\", \"attempt\",1)}",
    );
    let book = (
        "runbooks/refunds.md",
        "Look for the log event `refund.sent`.",
    );
    found(run(&[source, book], &[book]), book.0, 1, "refund.sent");
}
#[test]
fn a_test_only_producer_does_not_keep_an_alert_alive() {
    let test = ("tests/sample.rs", OLD.1);
    found(
        run(&[OLD, ALERT], &[test, ALERT]),
        ALERT.0,
        5,
        "orders_failed",
    );
}
#[test]
fn missing_history_is_not_clear() {
    let out = judged(ROW, &[ALERT], None).outcome;
    assert!(
        matches!(out,Outcome::Unknown{ref why,..} if why.contains(&Reason::NoMergeBase)),
        "{out:?}"
    );
}

#[test]
fn a_computed_name_can_be_the_missing_producer() {
    let other = (
        "src/main.rs",
        "fn report(s:&str){ metrics::counter!(s.to_owned()).increment(1); }",
    );
    let out = run(&[OLD, ALERT], &[other, ALERT]);
    assert!(
        matches!(out,Outcome::Unknown{ref why,..} if why.contains(&Reason::UnclearLink)),
        "{out:?}"
    );
}
#[test]
fn a_python_counter_produces_the_total_series() {
    let source = (
        "app.py",
        "from prometheus_client import Counter\nfailed=Counter('orders_failed','failed')",
    );
    let text = ALERT.1.replace("orders_failed", "orders_failed_total");
    let rule = (ALERT.0, text.as_str());
    found(
        run(&[source, rule], &[rule]),
        rule.0,
        5,
        "orders_failed_total",
    );
}
#[test]
fn raw_arguments_are_not_event_names() {
    let source = (
        "app.py",
        "import logging\nlogging.info('sending %s', 'orders_failed')",
    );
    quiet(&run(&[source, ALERT], &[ALERT]));
}
#[test]
fn an_unrelated_call_with_the_same_spelling_is_not_a_metric() {
    let source = (
        "app.py",
        "def counter(x): return len(x)\nnumber = counter('orders_failed')",
    );
    quiet(&run(&[source, ALERT], &[ALERT]));
}
#[test]
fn a_query_can_divide_two_metrics_without_spaces() {
    let text = ALERT
        .1
        .replace("orders_failed", "orders_failed/orders_total");
    let rule = (ALERT.0, text.as_str());
    found(run(&[OLD, rule], &[NEW, rule]), rule.0, 5, "orders_failed");
}
#[test]
fn a_dashboard_title_alone_does_not_read_a_metric() {
    let board = (
        "dashboards/dashboard.json",
        r#"{"title":"orders_failed","panels":[]}"#,
    );
    quiet(&run(&[OLD, board], &[NEW, board]));
}
#[test]
fn an_alert_comment_is_not_a_query() {
    let alert = ("alerts/jobs.yml", "expr: jobs_pending > 10 # orders_failed");
    quiet(&run(&[OLD, alert], &[NEW, alert]));
}
#[test]
fn generated_histogram_suffixes_belong_to_that_metric() {
    let board = (
        "dashboards/dashboard.json",
        r#"{"expr":"rate(wait_seconds_bucket[1m])"}"#,
    );
    let source = (
        "main.go",
        "package queue\nimport \"github.com/prometheus/client_golang/prometheus\"\nvar latency = prometheus.NewHistogram(prometheus.HistogramOpts{Name:\"wait_seconds\",Help:\"queue time\"})",
    );
    found(
        run(&[source, board], &[board]),
        board.0,
        1,
        "wait_seconds_bucket",
    );
}

#[test]
fn the_reference_in_a_yaml_block_gets_its_own_line() {
    let alert = (
        "alerts/jobs.yml",
        "expr: |\n  sum(\n    orders_failed\n  ) > 1\n",
    );
    found(
        run(&[OLD, alert], &[NEW, alert]),
        alert.0,
        3,
        "orders_failed",
    );
}
#[test]
fn the_reference_in_a_folded_query_gets_its_own_line() {
    let alert = ("alerts/jobs.yml", "expr: >-\n  total -\n  orders_failed\n");
    found(
        run(&[OLD, alert], &[NEW, alert]),
        alert.0,
        3,
        "orders_failed",
    );
}
#[test]
fn retiring_the_last_reference_is_clear() {
    let out = run(&[OLD, ALERT], &[("src/main.rs", "fn report(){}")]);
    assert!(matches!(out, Outcome::Clear { .. }), "{out:?}");
}
#[test]
fn the_go_tracer_can_be_built_at_the_call_site() {
    let source = (
        "main.go",
        "package reports\nimport \"context\"\nimport \"go.opentelemetry.io/otel\"\nfunc report(ctx context.Context){_,s:=otel.Tracer(\"worker\").Start(ctx, \"job.accepted\"); defer s.End()}",
    );
    let doc = ("runbooks/jobs.md", "Look for span `job.accepted`.");
    found(run(&[source, doc], &[doc]), doc.0, 1, "job.accepted");
}
#[test]
fn a_payload_in_a_different_start_call_is_not_a_span() {
    let source = (
        "main.go",
        "package reports\nfunc report(){newWorker().Start(1,\"orders_failed\")}",
    );
    quiet(&run(&[source, ALERT], &[ALERT]));
}
