//! The `Context` type.

use super::super::Kind;

/// The hash of everything besides the key on which a value depends. Rows of another context are
/// not seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Context(pub [u8; 32]);

impl Context {
    /// The context of `kind` with these parts, such as the version of Git and its options. The
    /// length stands before each part, so two lists never give the same bytes.
    #[must_use]
    pub fn new(kind: Kind, parts: &[&[u8]]) -> Self {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&kind.number().to_le_bytes());
        bytes.extend_from_slice(&kind.version().to_le_bytes());
        for part in parts {
            bytes.extend_from_slice(&(part.len() as u64).to_le_bytes());
            bytes.extend_from_slice(part);
        }
        Self(crate::sha256::digest(&bytes))
    }
}
