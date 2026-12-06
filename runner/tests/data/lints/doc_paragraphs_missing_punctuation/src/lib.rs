//! A planted fault for `doc_paragraphs_missing_punctuation`.

/// Adds two numbers and gives no full stop
#[must_use]
pub fn add(left: u8, right: u8) -> u8 {
    left.wrapping_add(right)
}
