/// Adds two numbers.
#[must_use]
pub fn add(left: u8, right: u8) -> u8 {
    left.wrapping_add(right)
}
