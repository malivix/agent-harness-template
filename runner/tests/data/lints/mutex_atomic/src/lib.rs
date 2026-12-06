//! A planted fault for `mutex_atomic`.

use std::sync::Mutex;

/// Tells whether a flag behind a mutex is poisoned.
#[must_use]
pub fn poisoned() -> bool {
    let flag = Mutex::new(true);
    flag.is_poisoned()
}
