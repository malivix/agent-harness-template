//! The planted cases of all rows, built into the runner.
//!
//! A case names files that are written, and some of its files are run. So no case ever comes from
//! the project that is checked: everybody who can add a file to it could write anywhere.

/// The cases of a row, from the folder of its unit.
macro_rules! cases {
    ($unit:literal: $($row:literal),+ $(,)?) => {
        ($unit, &[$(($row, include_str!(concat!(
            "../../../fixtures/measures/", $unit, "/", $row, "/cases.toml"
        )))),+])
    };
}

/// The rows of a unit, each with its cases.
type Rows = &'static [(&'static str, &'static str)];

/// Each folder of `fixtures/measures/`. A test names the ones that are missing here.
const CASES: &[(&str, Rows)] = &[
    cases!("browser": "target-size", "new-accessibility-findings", "keyboard-tasks","flashing","visual-difference","keystroke-model","web-vitals","lighthouse-score"),
    cases!("builds": "shipped-size", "script-size", "builds-per-target", "reproducible-build", "undeclared-build-inputs", "setup-idempotence", "destroyed-stateful-parts", "infrastructure-drift"),
    cases!("calls": "error-collapse","banned-types-and-calls","card-glass","kind-of-coupling","connascence","henry-kafura","log-density","metric-label-series","pass-through-and-lone-interface","function-written-again","never-varying-parameter","swapped-arguments","used-share-of-options"),
    cases!("cases": "catch-all-over-closed-type", "new-variant-probe", "reach-of-new-value", "silent-paths","state-event-table"),
    cases!("contracts": "code-spec-drift","entries-with-signals","stale-fakes","message-schema-compatibility","breaking-contract","rest-design-rules","richardson-level"),
    cases!("copies":
        "copy-left-behind",
        "near-copies",
        "new-copies"),
    cases!("counted_copy": "path-coverage", "basis-path-coverage", "prime-path-coverage", "lcsaj-coverage","data-flow-coverage","loop-coverage","boundary-coverage","cell-table","branch-distance","input-partition-coverage","open-path-ledger","condition-coverage","mcdc-unique-cause","mcdc-masking","state-transition-coverage","fallback-looks-like-answer","property-test-growth"),
    cases!("coverage":
        "branch-coverage",
        "crap",
        "error-paths-tested",
        "function-coverage",
        "line-coverage"),
    cases!("data_flow": "dep-degree", "oviedo-data-flow", "live-variables-span", "chapin-q", "tramp-data", "slice-cohesion", "repeated-check-downward", "changeable-state"),
    cases!("declared_tables": "decision-table-complete", "iso-25010-cover", "option-pair-coverage", "privacy-loss", "queue-drain-time", "quorum-overlap", "t-way-coverage"),
    cases!("database_rig": "constraint-coverage", "queries-off-schema","old-release-new-schema","calls-per-item","query-config-mutants","planner-q-error","pages-per-row","query-time","business-rule-under-parallel","db-lock-order-cycles","isolation-anomalies","replication-lag","restore-drill"),
    cases!("service_rig": "latency-percentile", "throughput", "littles-law-check","broken-traces","fan-out-tail","undeclared-service-links","answers-off-contract","wrong-success-answers","operation-coverage","linearizability","cross-service-rule","dependency-fault-coverage","optional-became-critical","fault-visibility","goodput-under-overload","resource-saturation","erasure-completeness"),
    cases!("operations": "consumer-lag-slope", "apdex","error-budget-burn","availability-mttr","dead-letter-share","cache-hit-ratio","lead-time-frequency","change-fail-rate","failed-deploy-recovery","ci-wait-time","broken-main-time","alert-precision-recall","canary-evidence","bounded-staleness","laplace-trend","exponential-growth-models","log-power-growth-models","forecast-quality"),
    cases!("data_rows": "broken-data-rules", "iso-25012-data-quality", "functional-dependency-g3", "data-freshness", "training-serving-skew", "population-stability-index", "distribution-distance", "calibration-error", "k-anonymity", "worst-slice-gap", "test-data-leakage"),
    cases!("dependencies":
        "audited-dependencies",
        "dependency-graph-counts",
        "sbom-completeness",
        "invented-packages",
        "undeclared-dependencies",
        "unused-dependencies"),
    cases!("existing":
        "agent-instruction-length",
        "checks-really-ran",
        "commit-form",
        "generated-equal-source",
        "new-secrets",
        "protected-files-changed"),
    cases!("fixtures":
        "planted-fault-per-check"),
    cases!("graph":
        "architecture-smells",
        "centrality-k-core",
        "cheapest-cycle-cut",
        "decoupling-m-score",
        "fan-in-fan-out",
        "forbidden-link",
        "instability-distance",
        "largest-cyclic-group",
        "modularity-turbomq",
        "new-dependency-cycle",
        "potential-links",
        "reach-acd",
        "reach-of-change",
        "unstable-interface-crossing",
        "ways-to-do-one-job"),
    cases!("handlers":
        "lost-cause",
        "overbroad-handler",
        "swallowed-errors"),
    cases!("history":
        "author-experience",
        "change-size",
        "fix-without-test",
        "ownership-minor-authors",
        "truck-factor"),
    cases!("licences": "licence-conflicts"),
    cases!("marks":
        "atoms-of-confusion",
        "comment-noise",
        "commented-code-and-stubs",
        "literals-and-clumps",
        "suppressed-warnings",
        "type-escapes",
        "unsafe-code",
        "unsafe-package"),
    cases!("mutation":
        "commit-relevant-mutants",
        "compiler-equal-mutants",
        "emptied-functions",
        "live-mutants-changed-lines",
        "mutation-score",
        "pie-sensitivity",
        "self-witness-share",
        "subsuming-mutation-score"),
    cases!("named_tests": "full-small-domain","bounded-exhaustive","visible-hidden-gap","unreadable-old-data","contract-violations","leaks-at-test-end","every-failure-point","consumer-bad-delivery"),
    cases!("names":
        "breaking-interface-change",
        "claims-without-change",
        "dead-document-references",
        "definitions-to-open",
        "doors-opened-unused",
        "half-finished-move",
        "orphans-of-change",
        "repair-by-removal",
        "stale-names-in-documents",
        "unused-code",
        "visibility-wider-than-use"),
    cases!("outside_lists": "technical-lag","version-from-memory","look-alike-package","new-dependency-admission","ossf-criticality","scorecard","slsa-level","cvss","epss"),
    cases!("overlay":
        "fix-red-green",
        "old-tests-respected"),
    cases!("bench": "growth-exponent", "work-count-change", "allocations-per-operation", "peak-memory", "numeric-error", "paired-time-ratio", "speed-up-scaling"),
    cases!("runtime_checkers": "runtime-monitor", "event-loop-slow-steps", "schedules-explored", "sync-pair-coverage", "lock-contention", "lock-order-cycles", "data-races"),
    cases!("formal": "model-states-explored", "dead-model-actions", "solver-timeout-share", "proof-stability", "symbolic-paths-closed", "bounded-proof", "vacuous-passes", "contract-weakened", "spec-mutant-coverage"),
    cases!("proof_files": "honest-proof", "proof-code-ratio"),
    cases!("questions": "design-questions", "hidden-state", "unasked-surface", "unasked-decisions", "normal-form", "ml-test-score"),
    cases!("people_records": "missed-by-fast-check", "false-stops", "claims-with-proof", "cache-false-reuse", "owner-effort", "copied-oracle", "seen-red", "right-code-lost", "pass-at-k", "reviewer-calibration", "defect-removal-efficiency", "faults-left-estimate", "facts-at-hand", "actions-outside-task"),
    cases!("run_records":
        "build-time",
        "check-graph-span",
        "failure-free-bound",
        "false-done-rate",
        "independent-review",
        "local-wait",
        "unknown-share"),
    cases!("schema": "redundant-index", "sql-smells", "personal-columns-without-purpose", "coordination-need", "filter-without-index", "blocking-migration"),
    cases!("setup_files": "ci-smells","pinned-actions-images","contrast-ratio"),
    cases!("security": "split-effect", "test-data-leakage"),
    cases!("services": "service-coupling-indices","service-cycles-foreign-tables","time-budget-inversion","retry-amplification","availability-bound","single-points-of-failure","worst-case-bill"),
    cases!("settings": "stable-error-codes", "half-wired-names","environment-differences","stale-flags","undeclared-config-keys","config-checked-early","broken-watch"),
    cases!("paths": "ball-larus-paths", "knots", "essential-complexity", "module-design-complexity", "loop-termination"),
    cases!("shape":
        "abc-size",
        "cognitive-complexity",
        "cyclomatic-complexity",
        "cyclomatic-variants",
        "maintainability-index",
        "nesting-depth",
        "npath-acpath",
        "wmc-nom-fields"),
    cases!("size":
        "arguments-and-flags",
        "file-length",
        "function-length",
        "halstead",
        "lines-of-code",
        "written-type-complexity"),
    cases!("test_reports":
        "broken-properties",
        "examples-that-run",
        "generator-discard-share",
        "generator-label-coverage",
        "requirement-test-links",
        "test-pass-gate",
        "test-time",
        "threats-with-test"),
    cases!("tests":
        "assertions-per-changed-test",
        "code-knows-test",
        "tests-in-quarantine",
        "tests-without-check",
        "weakened-tests"),
    cases!("tool_reports":
        "lock-across-wait",
        "formatter-differences",
        "match-exhaustiveness",
        "type-and-lint-findings",
        "type-coverage",
        "useless-operations"),
    cases!("types": "cbo", "dit-noc", "forgotten-sibling-field", "god-class-feature-envy", "impossible-states", "lcom-henderson-sellers", "lcom1", "lcom4-parts", "mood-factors", "mpc-dac", "qmood", "refused-inheritance", "relational-cohesion", "rfc", "tcc-lcc"),
    cases!("words":
        "name-contradicts-code",
        "spelling",
        "stale-comment",
        "unit-missing-in-name"),
];

/// The text of the cases of `row`.
pub(crate) fn planted(unit: &str, row: &str) -> Option<&'static str> {
    let (_, rows) = CASES.iter().find(|(name, _)| *name == unit)?;
    let (_, text) = rows.iter().find(|(name, _)| *name == row)?;
    Some(text)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn the_runner_has_each_case_of_the_repository() {
        let cases = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures/measures");
        let names = |folder: &Path| -> Vec<String> {
            let entries = std::fs::read_dir(folder).unwrap().map(Result::unwrap);
            let folders = entries.filter(|entry| entry.path().is_dir());
            let names = folders.map(|entry| entry.file_name().into_string().unwrap());
            names.collect()
        };
        let mut count = 0;
        for unit in names(&cases) {
            for row in names(&cases.join(&unit)) {
                let path = cases.join(&unit).join(&row).join("cases.toml");
                let text = std::fs::read_to_string(&path).unwrap();
                assert_eq!(planted(&unit, &row), Some(&*text), "{unit}/{row}");
                count += 1;
            }
        }
        let built_in: usize = CASES.iter().map(|(_, rows)| rows.len()).sum();
        assert_eq!(count, built_in);
    }
}
