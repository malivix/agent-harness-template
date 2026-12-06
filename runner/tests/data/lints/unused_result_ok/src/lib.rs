//! A planted fault for `unused_result_ok`.

/// Parses a number and drops the result.
pub fn parse_and_forget(text: &str) {
    text.parse::<u8>().ok();
}
