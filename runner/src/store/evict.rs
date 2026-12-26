//! Keeps the store small.

use super::{StoreFault, StoreFolder};

/// Drops what was not used for long, until at most `max_bytes` are left, and `.part` files that
/// are older than one hour.
pub(super) fn evict(_folder: &StoreFolder, _max_bytes: u64) -> Result<(), StoreFault> {
    Err(StoreFault::NotBuilt)
}
