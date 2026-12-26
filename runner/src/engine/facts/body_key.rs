//! The `BodyKey` type.

/// The hash of the tokens of a function body, without spaces, comments and the name of the
/// function. The seed is random for each process, so a key means nothing outside of one run. It
/// finds candidates: whoever says "equal" compares the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BodyKey(pub [u64; 2]);
