//! The bytes of a table: section B.3 of the design.

use super::{Context, Kind, StoreFault, StoreFolder, StoredRows};

/// Reads all tables of the newest generation. A damaged table is left out and named, and the rows
/// of the others count. No folder is no fault: then there are no rows, in the first generation.
pub(super) fn load(
    _folder: &StoreFolder,
    kind: Kind,
    context: &Context,
) -> (StoredRows, Vec<StoreFault>) {
    let rows = StoredRows::none(kind, *context);
    (rows, vec![StoreFault::NotBuilt])
}
