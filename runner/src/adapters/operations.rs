//! Read recorded operational events. Never connect to a live system.
use super::{EvidenceFact, records};
use crate::engine::answer::Reason;
use serde::Deserialize;
use std::path::Path;
mod lag;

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
        "consumer-lag-slope" => lag::read(&text, item, tree, bases),
        _ => Err(Reason::NotBuilt),
    }
}
