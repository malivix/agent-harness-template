//! The `NameFlags` type.

/// How a name is used in a function, for all of its places there together.
///
/// Only [`NameFlags::PLAIN`] alone says that the name can lead out of the function with certainty.
/// Together with [`NameFlags::MADE_HERE`] some places may mean the local name and others not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NameFlags(pub u8);

impl NameFlags {
    /// The function makes the name: a parameter, or a `Define` node. It hides an item of the same
    /// name, also from the functions inside. A name that a late import brings and a function or
    /// type inside the function are not marked: they have rows of their own. What the top of a file
    /// makes, such as the parameter of a closure there, hides nothing in the functions of the file.
    ///
    /// A type parameter of a type is made here for each of its methods that uses it.
    pub const MADE_HERE: Self = Self(1);
    /// It stands after a dot, or as a key such as `{total: 1}` or `f(total=1)`.
    pub const KEY: Self = Self(2);
    /// It stands alone, or at the start of a path.
    pub const PLAIN: Self = Self(4);

    /// Both together.
    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// True when all of `other` are set.
    #[must_use]
    pub const fn has(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
