//! A planted fault for `unnecessary_safety_doc`.

/// Adds two numbers.
///
/// # Safety
///
/// The caller picks small numbers.
#[must_use]
pub fn add(left: u8, right: u8) -> u8 {
    left.wrapping_add(right)
}
