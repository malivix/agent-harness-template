//! Planted faults for the DES-13 hasher constructor rows, one per path.

use std::collections::{HashMap, HashSet};
use std::hash::RandomState;

/// Builds a map with `with_hasher`.
#[must_use]
pub fn map_one() -> HashMap<u8, u8> {
    HashMap::with_hasher(RandomState::new())
}

/// Builds a map with `with_capacity_and_hasher`.
#[must_use]
pub fn map_two() -> HashMap<u8, u8> {
    HashMap::with_capacity_and_hasher(1, RandomState::new())
}

/// Builds a set with `with_hasher`.
#[must_use]
pub fn set_one() -> HashSet<u8> {
    HashSet::with_hasher(RandomState::new())
}

/// Builds a set with `with_capacity_and_hasher`.
#[must_use]
pub fn set_two() -> HashSet<u8> {
    HashSet::with_capacity_and_hasher(1, RandomState::new())
}
