//! Read recorded operational events. Never connect to a live system.
use super::{EvidenceFact, records};
use crate::engine::answer::Reason;
use serde::Deserialize;
use std::path::Path;
mod lag;
mod windows;

pub(super) const ADAPTER: records::InventoryReader = records::InventoryReader {
    name: "operations",
    read,
};

fn read(
    row: &str,
    path: &Path,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let text = records::experiment_text(path)?;
    match row {
        "laplace-trend"
        | "forecast-quality"
        | "exponential-growth-models"
        | "log-power-growth-models" => {
            windows::read::<windows::Exposure>(row, &text, item, tree, bases)
        }
        "bounded-staleness" => windows::read::<windows::Quorum>(row, &text, item, tree, bases),
        "alert-precision-recall" => {
            windows::read::<windows::RuleReplay>(row, &text, item, tree, bases)
        }
        "canary-evidence" => windows::read::<windows::Canary>(row, &text, item, tree, bases),
        "apdex" => windows::read::<windows::Responses>(row, &text, item, tree, bases),
        "error-budget-burn" => windows::read::<windows::Burn>(row, &text, item, tree, bases),
        "availability-mttr" => {
            windows::read::<windows::Availability>(row, &text, item, tree, bases)
        }
        "consumer-lag-slope" => lag::read(&text, item, tree, bases),
        "dead-letter-share" => windows::letters(&text, item, tree, bases),
        "cache-hit-ratio" => windows::read::<windows::Cache>(row, &text, item, tree, bases),
        "lead-time-frequency" | "change-fail-rate" | "failed-deploy-recovery" => {
            windows::read::<windows::Deployments>(row, &text, item, tree, bases)
        }
        "ci-wait-time" | "broken-main-time" => {
            windows::read::<windows::Checks>(row, &text, item, tree, bases)
        }
        _ => Err(Reason::NotBuilt),
    }
}
