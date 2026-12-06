//! The `FileContext` type of the `tree` module, in its own file (CODE-13).

use crate::checks::attrs;

/// What the module declarations that lead to a file say about it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FileContext {
    /// True when a module on the way has a gate, such as `#[cfg(any())]` ([`attrs::is_gate`]).
    pub gated: bool,
    /// True when a module on the way is `#[cfg(test)]`.
    pub test_only: bool,
}

impl FileContext {
    /// The context of a module with `attrs`, inside this one.
    #[must_use]
    pub fn enter(self, attrs: &[syn::Attribute]) -> Self {
        Self {
            gated: self.gated || attrs::is_gate(attrs),
            test_only: self.test_only || attrs::is_test_only(attrs),
        }
    }
}
