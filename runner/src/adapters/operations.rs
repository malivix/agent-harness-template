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
        "apdex" => windows::read::<windows::Responses>(&text, item, tree, bases),
        "error-budget-burn" => windows::read::<windows::Burn>(&text, item, tree, bases),
        "availability-mttr" => windows::read::<windows::Availability>(&text, item, tree, bases),
        "consumer-lag-slope" => lag::read(&text, item, tree, bases),
        "dead-letter-share" => windows::letters(&text, item, tree, bases),
        "cache-hit-ratio" => windows::read::<windows::Cache>(&text, item, tree, bases),
        _ => Err(Reason::NotBuilt),
    }
}
