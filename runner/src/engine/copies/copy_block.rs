//! The `CopyBlock` type.

use super::CopySpan;

/// Equal tokens at two places. The text was compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CopyBlock {
    /// The place in the file that was asked for.
    pub here: CopySpan,
    /// The other place. It can be in the same file.
    pub there: CopySpan,
    /// How many tokens are equal.
    pub tokens: u32,
}
