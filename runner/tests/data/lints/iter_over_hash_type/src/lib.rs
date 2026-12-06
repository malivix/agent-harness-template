//! A planted fault for `iter_over_hash_type`.

use std::collections::HashSet;

/// Sums the members of a set in hash order.
#[must_use]
pub fn sum() -> u8 {
    let members = HashSet::from([1_u8, 2, 3]);
    let mut total = 0_u8;
    for member in &members {
        total = total.saturating_add(*member);
    }
    total
}
