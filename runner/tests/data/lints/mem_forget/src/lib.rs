//! A planted fault for `mem_forget`.

/// Leaks a vector on purpose.
pub fn leak(values: Vec<u8>) {
    std::mem::forget(values);
}
