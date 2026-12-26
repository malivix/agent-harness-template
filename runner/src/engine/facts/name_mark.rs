//! The `NameMark` type.

/// A name that no other list of the tree tells about, and where it holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NameMark {
    /// The token that makes it.
    pub token: u32,
    /// How far it reaches.
    pub reach: NameReach,
}

/// How far a [`NameMark`] reaches. Inside, a use of the name can mean it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameReach {
    /// The function around it, as for its own type parameters.
    Function,
    /// Up to this token, as for the type parameters of a type.
    Until(u32),
    /// No name is made: the one here stands for a field too, as `x` in `Point { x }`.
    Field,
    /// Nowhere: it only explains, as `count` in the type `(count: number) => void`.
    Nowhere,
}
