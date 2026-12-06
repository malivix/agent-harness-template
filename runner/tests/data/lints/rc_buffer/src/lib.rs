//! A planted fault for `rc_buffer`.

use std::rc::Rc;

/// Holds a shared string.
#[derive(Clone, Debug)]
pub struct Name {
    /// The text.
    pub text: Rc<String>,
}
