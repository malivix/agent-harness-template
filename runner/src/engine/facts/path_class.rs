//! The `PathClass` type.

/// What a file is for. The rules at the merge base decide it, so a change cannot take its own
/// files out of view. It can only bring one into view, by writing it by hand from now on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PathClass {
    /// Code of the product.
    Product,
    /// Code of tests.
    Test,
    /// Written by a program.
    Generated,
    /// Copied from elsewhere, or made small.
    Vendored,
    /// For people to read.
    Document,
    /// Manifests, locks, and settings of tools.
    Setting,
}

impl PathClass {
    /// True when a row may report something in it. Generated and vendored files are only
    /// evidence: they can hold the one user of an item.
    #[must_use]
    pub fn may_get_finding(self) -> bool {
        match self {
            Self::Product | Self::Test | Self::Document | Self::Setting => true,
            Self::Generated | Self::Vendored => false,
        }
    }
}
