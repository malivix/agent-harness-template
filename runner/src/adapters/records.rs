//! Shared reading of revision-bound reports. One inventory must be complete
//! on its own. Independent results can be supplied in separate files.
use super::tool_reports::REPORT;
use super::{Evidence, EvidenceFact, LeftOut, Request, project_root};
use crate::engine::answer::Reason;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Component, Path};

pub(super) const FIXTURE: &str = "0000000000000000000000000000000000000000";

/// Bound the input before decoding service or database observations.
pub(super) fn experiment_text(path: &Path) -> Result<String, Reason> {
    let text = super::tool_reports::text_of(path)?;
    if text.len() > 8 << 20 {
        return Err(Reason::TooLarge);
    }
    Ok(text)
}

/// One name identifies both a planted example and its report suffix.
pub(super) fn experiment(row: &str) -> Option<&'static str> {
    Some(match row {
        "target-size" => "run.targets.json",
        "web-vitals" => "run.vitals.json",
        "lighthouse-score" => "run.lighthouse.json",
        "flashing" => "run.flash.json",
        "visual-difference" => "run.pixels.json",
        "keystroke-model" => "run.actions.json",
        "new-accessibility-findings" => "run.accessibility.json",
        "keyboard-tasks" => "run.keys.json",
        "lead-time-frequency" | "change-fail-rate" | "failed-deploy-recovery" => {
            "run.releases.json"
        }
        "ci-wait-time" | "broken-main-time" => "run.checks.json",
        "alert-precision-recall" => "run.alerts.json",
        "canary-evidence" => "run.canary.json",
        "bounded-staleness" => "run.replicas-pbs.json",
        "laplace-trend"
        | "exponential-growth-models"
        | "log-power-growth-models"
        | "forecast-quality" => "run.failures.json",
        "consumer-lag-slope" => "run.lag.json",
        "dead-letter-share" => "run.letters.json",
        "cache-hit-ratio" => "run.cache.json",
        "apdex" => "run.responses.json",
        "error-budget-burn" => "run.burn.json",
        "availability-mttr" => "run.incidents.json",
        "data-freshness" => "run.freshness.json",
        "training-serving-skew" => "run.skew.json",
        "calibration-error" => "run.calibration.json",
        "k-anonymity" => "run.privacy.json",
        "worst-slice-gap" => "run.slices.json",
        "test-data-leakage" => "run.split.json",
        "distribution-distance" | "population-stability-index" => "run.samples.json",
        "broken-data-rules" | "functional-dependency-g3" | "iso-25012-data-quality" => {
            "run.data-rows.json"
        }
        "constraint-coverage" => "run.constraints.json",
        "queries-off-schema" => "run.prepared.json",
        "old-release-new-schema" => "run.compatibility.json",
        "calls-per-item" => "run.item-calls.json",
        "query-config-mutants" => "run.query-edits.json",
        "business-rule-under-parallel" => "run.parallel.json",
        "db-lock-order-cycles" => "run.lock-order.json",
        "isolation-anomalies" => "run.isolation.json",
        "replication-lag" => "run.replicas.json",
        "restore-drill" => "run.restore.json",
        "planner-q-error" | "pages-per-row" | "query-time" => "run.pg-plans.json",
        "latency-percentile" | "throughput" | "littles-law-check" => "run.load.json",
        "answers-off-contract" | "wrong-success-answers" | "operation-coverage" => {
            "run.replies.json"
        }
        "goodput-under-overload" | "resource-saturation" => "run.overload.json",
        "cross-service-rule" => "run.totals.json",
        "dependency-fault-coverage" | "optional-became-critical" | "fault-visibility" => {
            "run.dependencies.json"
        }
        "erasure-completeness" => "run.erasure.json",
        "linearizability" => "run.register.json",
        "broken-traces" | "fan-out-tail" | "undeclared-service-links" => "run.spans.json",
        _ => return None,
    })
}

pub(super) fn example(row: &str) -> &'static str {
    experiment(row).unwrap_or_default()
}

pub(super) fn validate(
    format: u32,
    producer: &str,
    version: &str,
    head: &str,
    tree: &str,
) -> Result<(), Reason> {
    if format != 1
        || !label(producer)
        || version.trim().is_empty()
        || version.len() > 128
        || version.chars().any(char::is_control)
    {
        return Err(Reason::UnknownForm);
    }
    if tree.is_empty() || head != tree {
        return Err(Reason::OtherTree);
    }
    Ok(())
}

pub(super) fn revision(request: &Request) -> &str {
    if project_root(request) == Path::new(&request.folder)
        && request.tree.is_empty()
        && request.bases == [FIXTURE]
    {
        FIXTURE
    } else {
        &request.tree
    }
}

#[derive(Clone, Copy)]
pub(super) enum Layout {
    Inventory,
    Separate,
}

/// A complete inventory has exactly one report per requested question.
#[derive(Debug)]
pub(super) struct InventoryReader {
    pub(super) name: &'static str,
    pub(super) read: Reader,
}
impl super::Adapter for InventoryReader {
    fn name(&self) -> &'static str {
        self.name
    }
    fn reads_reports(&self) -> bool {
        true
    }
    fn run(
        &self,
        request: &Request,
        _room: &super::Room,
    ) -> Result<Evidence, crate::exit::HarnessError> {
        Ok(collect(request, Layout::Inventory, self.read, example))
    }
}

type Reader = fn(&str, &Path, &str, &str, &[String]) -> Result<Vec<EvidenceFact>, Reason>;

pub(super) fn collect(
    request: &Request,
    layout: Layout,
    read: Reader,
    example: fn(&str) -> &'static str,
) -> Evidence {
    let mut answer = Evidence::begin(request, "reports", env!("CARGO_PKG_VERSION"));
    let tree = revision(request);
    for row in &request.rows {
        let items = request.items.get(row).map_or(&[][..], Vec::as_slice);
        let missing = match layout {
            Layout::Inventory if items.len() != 1 => Some(Reason::NotReported),
            Layout::Separate if items.is_empty() => Some(Reason::ToolAbsent),
            Layout::Inventory | Layout::Separate => None,
        };
        if let Some(reason) = missing {
            answer
                .left_out
                .push(LeftOut::new(row, LeftOut::WHOLE_ROW, reason));
            continue;
        }
        for item in items {
            let path = Path::new(item.strip_prefix(REPORT).unwrap_or(item));
            match read(row, path, item, tree, &request.bases) {
                Ok(facts) => {
                    answer
                        .done
                        .entry(row.clone())
                        .or_default()
                        .push(item.clone());
                    answer.facts.extend(facts);
                }
                Err(reason) => answer.left_out.push(LeftOut::new(row, item, reason)),
            }
        }
    }
    for probe in &request.probes {
        let path = Path::new(&request.folder)
            .join(&probe.folder)
            .join(example(&probe.row));
        if let Ok(facts) = read(&probe.row, &path, &probe.id, FIXTURE, &[FIXTURE.into()]) {
            answer.probe_facts.insert(probe.id.clone(), facts);
        }
    }
    answer
}

pub(super) fn label(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}
pub(super) fn valid_target(name: &str, path: &str) -> bool {
    label(name)
        && !path.is_empty()
        && !path.chars().any(char::is_control)
        && Path::new(path)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

pub(super) fn source(path: &str, name: &str, lang: &str) -> bool {
    let ext = Path::new(path).extension().and_then(|s| s.to_str());
    path.len() <= 4096
        && valid_target(name, path)
        && matches!(
            (lang, ext),
            ("go", Some("go"))
                | ("python", Some("py"))
                | ("rust", Some("rs"))
                | ("typescript", Some("ts" | "tsx"))
        )
}

pub(super) fn comparison<'a, T>(
    bases: &'a [String],
    runs: &'a [T],
) -> Result<(&'a str, &'a T), Reason> {
    match (bases, runs) {
        ([base], [run]) => Ok((base, run)),
        _ => Err(Reason::NoBaseReport),
    }
}

pub(super) fn check_bases(count: usize, bases: &[String]) -> Result<(), Reason> {
    if bases.is_empty() || bases.len() != count {
        return Err(Reason::NoBaseReport);
    }
    if bases.len() > 4 {
        return Err(Reason::TooManyBases);
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Report<T> {
    pub(super) format: u32,
    pub(super) producer: String,
    pub(super) version: String,
    pub(super) complete: bool,
    pub(super) head: T,
    pub(super) bases: Vec<T>,
}

/// Return a complete comparison in Git's order, independent of serialization order.
pub(super) fn snapshots<T: serde::de::DeserializeOwned>(
    text: &str,
    tree: &str,
    bases: &[String],
    revision: fn(&T) -> &str,
) -> Result<(T, Vec<T>), Reason> {
    let report: Report<T> = serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
    ordered(report, tree, bases, revision)
}

pub(super) fn ordered<T>(
    report: Report<T>,
    tree: &str,
    bases: &[String],
    revision: fn(&T) -> &str,
) -> Result<(T, Vec<T>), Reason> {
    if !report.complete {
        return Err(Reason::ReportCut);
    }
    validate(
        report.format,
        &report.producer,
        &report.version,
        revision(&report.head),
        tree,
    )?;
    check_bases(report.bases.len(), bases)?;
    let mut previous = BTreeMap::new();
    for snapshot in report.bases {
        let id = revision(&snapshot);
        if id.is_empty() || previous.insert(id.to_owned(), snapshot).is_some() {
            return Err(Reason::UnclearLink);
        }
    }
    let history = bases
        .iter()
        .map(|base| previous.remove(base).ok_or(Reason::OtherTree))
        .collect::<Result<Vec<_>, _>>()?;
    Ok((report.head, history))
}
