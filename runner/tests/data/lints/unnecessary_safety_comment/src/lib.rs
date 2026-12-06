//! A planted fault for `unnecessary_safety_comment`.

/// Adds two numbers.
#[must_use]
pub fn add(left: u8, right: u8) -> u8 {
    // SAFETY: the sum of two small numbers does not matter here.
    left.wrapping_add(right)
}
