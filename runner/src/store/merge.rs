//! Joins many small tables to few.

use super::{StoreFault, StoreFolder};

/// Joins the small tables of each context that has more than eight.
pub(super) fn merge(_folder: &StoreFolder) -> Result<(), StoreFault> {
    Err(StoreFault::NotBuilt)
}
