//! A planted fault for `mutex_integer`.

use std::sync::Mutex;

/// Tells whether a counter behind a mutex is poisoned.
#[must_use]
pub fn poisoned() -> bool {
    let counter = Mutex::new(0_u32);
    counter.is_poisoned()
}
