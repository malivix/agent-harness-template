//! The examples of section C.5 of the design go in and come out unchanged.

use serde_json::Value;

use super::{Evidence, Request};

const REQUEST: &str = r#"{"format": 1, "request": "r-1", "adapter": "database", "tree": "t-1",
 "bases": ["b-1"], "changed": [{"path": "src/orders.sql", "lines": [[10, 14]]}],
 "rows": ["queries-off-schema"], "items": {"queries-off-schema": ["query:orders.by_user"]},
 "probes": [{"row": "queries-off-schema", "id": "p1", "folder": "probe/p1"}],
 "seed": 7, "deadline_s": 600, "folder": ".artifacts/adapters/1", "label": "harness-1"}"#;

const ANSWER: &str = r#"{"format": 1, "request": "r-1", "request_hash": "h-1",
 "adapter": "database", "tool": "postgres", "tool_version": "18.1", "tree": "t-1",
 "done": {"queries-off-schema": ["query:orders.by_user"], "old-release-new-schema": []},
 "more_items": {"queries-off-schema": ["query:y"]},
 "left_out": [{"row": "queries-off-schema", "item": "query:x", "why": "built at run time"}],
 "facts": [{"row": "queries-off-schema", "item": "query:orders.by_user",
   "path": "src/orders.sql", "line": 12, "value": 1.0, "base": 0.0, "unit": "count", "tries": 2,
   "text": "unknown column user_ref"}],
 "probe_facts": {"p1": [{"row": "queries-off-schema", "item": "query:p", "value": 1.0}], "p2": []},
 "complete": true}"#;

#[test]
fn a_request_keeps_its_form() {
    let request: Request = serde_json::from_str(REQUEST).unwrap();
    assert_eq!(request.changed[0].lines, [(10, 14)]);
    let before: Value = serde_json::from_str(REQUEST).unwrap();
    assert_eq!(serde_json::to_value(&request).unwrap(), before);
}

#[test]
fn an_answer_keeps_its_form() {
    let answer: Evidence = serde_json::from_str(ANSWER).unwrap();
    assert_eq!(answer.facts[0].line, Some(12));
    // What was done for one row says nothing about another one.
    assert_eq!(answer.done["queries-off-schema"], ["query:orders.by_user"]);
    assert_eq!(answer.done["old-release-new-schema"], Vec::<String>::new());
    let before: Value = serde_json::from_str(ANSWER).unwrap();
    assert_eq!(serde_json::to_value(&answer).unwrap(), before);
}

#[test]
fn an_answer_that_is_cut_or_leaves_something_out_is_no_answer() {
    let read = |text: &str| serde_json::from_str::<Evidence>(text).is_ok();
    assert!(!read(&ANSWER[..ANSWER.len() - 1]));
    assert!(!read(&ANSWER.replace(",\n \"complete\": true", "")));
    assert!(!read(&ANSWER.replace("\"request_hash\": \"h-1\",", "")));
}

#[test]
fn the_model_reader_proves_the_queue_and_the_action_checks() {
    let catalog = crate::measures::Catalog::load().unwrap();
    for name in ["model-states-explored", "dead-model-actions"] {
        assert!(catalog.find(name).unwrap().is_built(), "{name}");
        assert!(super::can_read(name, "build/run.model.json"));
        assert!(!super::can_read(name, "build/other.json"));
    }
}

#[test]
fn the_solver_share_and_proof_repeats_read_different_reports() {
    let catalog = crate::measures::Catalog::load().unwrap();
    for (name, suffix) in [
        ("solver-timeout-share", "queries"),
        ("proof-stability", "repeats"),
    ] {
        assert!(catalog.find(name).unwrap().is_built(), "{name}");
        assert!(super::can_read(name, &format!("run.{suffix}.json")));
        assert!(!super::can_read(name, "run.model.json"));
    }
}

#[test]
fn the_functional_reports_belong_to_their_own_question() {
    let catalog = crate::measures::Catalog::load().unwrap();
    for (name, suffix) in [
        ("symbolic-paths-closed", "symbolic"),
        ("bounded-proof", "bounds"),
        ("vacuous-passes", "premise"),
    ] {
        assert!(catalog.find(name).unwrap().is_built(), "{name}");
        assert!(super::can_read(name, &format!("run.{suffix}.json")));
        assert!(!super::can_read(name, "run.model.json"));
    }
}

#[test]
fn the_contract_reader_requires_its_own_report() {
    let catalog = crate::measures::Catalog::load().unwrap();
    let name = "contract-weakened";
    assert!(catalog.find(name).unwrap().is_built());
    assert!(super::can_read(name, "run.contract.json"));
    assert!(!super::can_read(name, "run.queries.json"));
}

#[test]
fn the_specification_check_uses_its_own_mutation_report() {
    let catalog = crate::measures::Catalog::load().unwrap();
    let name = "spec-mutant-coverage";
    assert!(catalog.find(name).unwrap().is_built());
    assert!(super::can_read(name, "run.spec.json"));
    assert!(!super::can_read(name, "run.symbolic.json"));
}

#[test]
fn an_empty_revision_is_reserved_for_examples_outside_the_run_folder() {
    let mut request: Request = serde_json::from_str(REQUEST).unwrap();
    request.tree.clear();
    let zero = "0".repeat(40);
    request.bases = vec![zero.clone()];
    assert_eq!(super::records::revision(&request), "");
    request.folder = "case".into();
    assert_eq!(super::records::revision(&request), zero);
    request.tree = "head".into();
    assert_eq!(super::records::revision(&request), "head");
    request.tree.clear();
    request.bases.push("prior".into());
    assert_eq!(super::records::revision(&request), "");
}

#[test]
fn runtime_events_are_optional_and_belong_to_their_own_question() {
    let catalog = crate::measures::Catalog::load().unwrap();
    let name = "runtime-monitor";
    let row = catalog.find(name).unwrap();
    assert!(row.is_built());
    assert!(super::can_read(name, "run.events.json"));
    assert!(!super::can_read(name, "run.contract.json"));
    assert!(!super::can_read("data-races", "run.events.json"));
}

#[test]
fn the_slow_step_count_uses_measured_durations() {
    let catalog = crate::measures::Catalog::load().unwrap();
    let name = "event-loop-slow-steps";
    assert!(catalog.find(name).unwrap().is_built());
    assert!(super::can_read(name, "run.steps.json"));
    assert!(!super::can_read(name, "run.events.json"));
}

#[test]
fn the_schedule_reader_is_separate_from_event_order() {
    let catalog = crate::measures::Catalog::load().unwrap();
    let name = "schedules-explored";
    assert!(catalog.find(name).unwrap().is_built());
    assert!(super::can_read(name, "run.orders.json"));
    assert!(!super::can_read(name, "run.events.json"));
}

#[test]
fn the_handoff_inventory_and_wait_share_have_different_reports() {
    let catalog = crate::measures::Catalog::load().unwrap();
    for (name, file) in [
        ("sync-pair-coverage", "run.handoffs.json"),
        ("lock-contention", "run.waits.json"),
    ] {
        assert!(catalog.find(name).unwrap().is_built(), "{name}");
        assert!(super::can_read(name, file));
        assert!(!super::can_read(name, "run.events.json"));
    }
}

#[test]
fn the_nested_order_reader_requires_its_own_stream() {
    let catalog = crate::measures::Catalog::load().unwrap();
    let row = "lock-order-cycles";
    assert!(catalog.find(row).unwrap().is_built());
    assert!(super::can_read(row, "run.nesting.json"));
    assert!(!super::can_read(row, "run.handoffs.json"));
}

#[test]
fn recorded_go_test_results_have_their_own_input() {
    let catalog = crate::measures::Catalog::load().unwrap();
    let row = "data-races";
    assert!(catalog.find(row).unwrap().is_built());
    assert!(super::can_read(row, "run.counters.json"));
    assert!(!super::can_read(row, "run.nesting.json"));
}

#[test]
fn plan_measurements_require_postgres_observations() {
    let catalog = crate::measures::Catalog::load().unwrap();
    for row in ["pages-per-row", "planner-q-error", "query-time"] {
        assert!(super::can_read(row, "run.pg-plans.json"), "{row}");
        assert!(catalog.find(row).unwrap().is_built());
        assert!(!super::can_read(row, "run.prepared.json"));
    }
}

#[test]
fn query_edits_need_a_test_observation() {
    let catalog = crate::measures::Catalog::load().unwrap();
    let row = "query-config-mutants";
    assert!(catalog.find(row).unwrap().is_built());
    assert!(super::can_read(row, "run.query-edits.json"));
    assert!(!super::can_read(row, "run.prepared.json"));
}

#[test]
fn per_item_calls_need_the_driver_counts() {
    let catalog = crate::measures::Catalog::load().unwrap();
    let row = "calls-per-item";
    assert!(catalog.find(row).unwrap().is_built());
    assert!(super::can_read(row, "run.item-calls.json"));
    assert!(!super::can_read(row, "run.prepared.json"));
}

#[test]
fn old_release_tests_need_a_populated_upgrade_report() {
    let catalog = crate::measures::Catalog::load().unwrap();
    let row = "old-release-new-schema";
    assert!(catalog.find(row).unwrap().is_built());
    assert!(super::can_read(row, "run.compatibility.json"));
    assert!(!super::can_read(row, "run.prepared.json"));
}

#[test]
fn prepared_queries_do_not_share_the_constraint_inventory() {
    let catalog = crate::measures::Catalog::load().unwrap();
    let row = "queries-off-schema";
    assert!(catalog.find(row).unwrap().is_built());
    assert!(super::can_read(row, "run.prepared.json"));
    assert!(!super::can_read(row, "run.queries.json"));
    assert!(!super::can_read(row, "run.constraints.json"));
}

#[test]
fn snapshots_report_rules_required_cells_and_consistency() {
    let catalog = crate::measures::Catalog::load().unwrap();
    for row in [
        "broken-data-rules",
        "iso-25012-data-quality",
        "functional-dependency-g3",
    ] {
        assert!(catalog.find(row).unwrap().is_built(), "{row}");
        assert!(super::can_read(row, "run.data-rows.json"));
        assert!(!super::can_read(row, "run.constraints.json"));
    }
}

#[test]
fn new_database_constraints_use_their_own_inventory() {
    let catalog = crate::measures::Catalog::load().unwrap();
    let row = "constraint-coverage";
    assert!(catalog.find(row).unwrap().is_built());
    assert!(super::can_read(row, "run.constraints.json"));
    assert!(!super::can_read(row, "run.queries.json"));
}

#[test]
fn work_counts_and_growth_use_distinct_inputs() {
    let catalog = crate::measures::Catalog::load().unwrap();
    assert!(!super::can_read("growth-exponent", "run.growth.json"));
    assert!(!super::can_read(
        "property-test-growth",
        "run.exponent.json"
    ));
    for (name, file) in [
        ("growth-exponent", "run.exponent.json"),
        ("work-count-change", "run.work.json"),
    ] {
        assert!(catalog.find(name).unwrap().is_built(), "{name}");
        assert!(super::can_read(name, file));
        assert!(!super::can_read(name, "run.waits.json"));
    }
}

#[test]
fn allocation_events_and_process_peaks_are_separate() {
    let catalog = crate::measures::Catalog::load().unwrap();
    for (name, file) in [
        ("allocations-per-operation", "run.allocations.json"),
        ("peak-memory", "run.peak.json"),
    ] {
        assert!(catalog.find(name).unwrap().is_built(), "{name}");
        assert!(super::can_read(name, file));
        assert!(!super::can_read(name, "run.work.json"));
    }
}

#[test]
fn the_numeric_error_reader_uses_rounded_references() {
    let catalog = crate::measures::Catalog::load().unwrap();
    let row = "numeric-error";
    assert!(catalog.find(row).unwrap().is_built());
    assert!(super::can_read(row, "run.numeric.json"));
    assert!(!super::can_read(row, "run.exponent.json"));
}

#[test]
fn paired_times_and_processor_counts_have_separate_records() {
    let catalog = crate::measures::Catalog::load().unwrap();
    for (name, file) in [
        ("paired-time-ratio", "run.paired.json"),
        ("speed-up-scaling", "run.scaling.json"),
    ] {
        assert!(catalog.find(name).unwrap().is_built(), "{name}");
        assert!(super::can_read(name, file));
        assert!(!super::can_read(name, "run.work.json"));
    }
}
