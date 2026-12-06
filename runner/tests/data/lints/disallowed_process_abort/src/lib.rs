//! A planted fault for the CODE-17 `std::process::abort` row.

/// Stops the process without unwinding.
pub fn stop() -> ! {
    std::process::abort()
}
