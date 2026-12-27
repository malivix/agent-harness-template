//! The `Moment` type.

/// A place in the tokens, and how long the lists with nodes in them were there. A reader takes one
/// before each expression, so it holds no more than [`TreeReader::wrap`] needs.
///
/// [`TreeReader::wrap`]: super::TreeReader::wrap
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    pub(super) place: u32,
    pub(super) nodes: usize,
    pub(super) functions: usize,
    pub(super) calls: usize,
    pub(super) closures: usize,
}
