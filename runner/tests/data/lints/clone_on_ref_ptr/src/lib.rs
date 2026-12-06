//! A planted fault for `clone_on_ref_ptr`.

use std::rc::Rc;

/// Clones a shared pointer with the method form.
#[must_use]
pub fn share(pointer: &Rc<u8>) -> Rc<u8> {
    pointer.clone()
}
