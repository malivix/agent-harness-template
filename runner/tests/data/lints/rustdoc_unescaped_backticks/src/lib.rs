//! A planted fault for `rustdoc::unescaped_backticks`.

/// Adds two numbers with an unbalanced `backtick.
#[must_use]
pub fn add(left: u8, right: u8) -> u8 {
    left.wrapping_add(right)
}
