//! A planted fault for `shadow_unrelated`.

/// Shadows a name with an unrelated value.
#[must_use]
pub fn shadow() -> usize {
    let value = 1_u8;
    let first = usize::from(value);
    let value = "unrelated";
    first.saturating_add(value.len())
}
