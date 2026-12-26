//! Generations: how a kind is emptied while others read it.

use super::{Kind, StoreFault, StoreFolder};

/// Starts the next generation of `kind` and then deletes the older ones.
pub(super) fn start_new(_folder: &StoreFolder, _kind: Kind) -> Result<(), StoreFault> {
    Err(StoreFault::NotBuilt)
}
