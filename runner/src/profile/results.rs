//! The `Results` type.

use crate::engine::answer::Gap;
use crate::measures::{Catalog, Judged};

/// The judged rows of a run, and what limits all of them.
#[derive(Clone, Copy, Debug)]
pub struct Results<'a> {
    /// The rows, in the order of the catalog.
    pub judged: &'a [Judged],
    /// The catalog that they were judged with.
    pub catalog: &'a Catalog,
    /// The source files that no row could look into.
    pub unread: &'a [Gap],
    /// Why `harness/measures.toml` does not count.
    pub fault: Option<&'a str>,
}
