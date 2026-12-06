//! A planted fault for `unreachable`.

/// Names a small number.
///
/// # Panics
///
/// Panics for a number above one.
#[must_use]
pub fn name(number: u8) -> &'static str {
    match number {
        0 => "zero",
        1 => "one",
        _ => unreachable!(),
    }
}
