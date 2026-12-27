//! The `Load` type.

use super::NameId;

/// A call that loads a module while its own file is loaded: `importlib.import_module(a)` and
/// `__import__(a)` in Python, `require(a)` and `import(a)` in JavaScript. One in a function, also in
/// one without a name, is left out, and so is one that is an [`Import`](super::Import) already.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Load {
    /// The path without its quotes. `None` when only the program knows it.
    pub path: Option<NameId>,
    /// Its line.
    pub line: u32,
}
