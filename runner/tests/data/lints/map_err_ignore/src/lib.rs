//! A planted fault for `map_err_ignore`.

/// Parses a number and drops the cause of a failure.
///
/// # Errors
///
/// Returns a fixed text when the parse fails.
pub fn parse(text: &str) -> Result<u8, &'static str> {
    text.parse::<u8>().map_err(|_| "not a number")
}
