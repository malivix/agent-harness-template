//! A planted fault for `assertions_on_result_states`.

/// Asserts a weak state of a result.
///
/// # Panics
///
/// Panics when the parse fails.
pub fn weak_assert() {
    let parsed = "1".parse::<u8>();
    assert!(parsed.is_ok());
}
