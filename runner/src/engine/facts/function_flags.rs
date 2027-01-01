//! The `FunctionFlags` type.

/// What is known of a function apart from its counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FunctionFlags(pub u8);

impl FunctionFlags {
    /// Other files can use it, as far as its own file says.
    pub const PUBLIC: Self = Self(1);
    /// It can wait.
    pub const ASYNC: Self = Self(2);
    /// It is a test, or stands in a part that is built only for tests.
    pub const TEST: Self = Self(4);
    /// A form in it was not read, so its counts are lower bounds.
    pub const UNREAD_PART: Self = Self(8);
    /// It has no body, such as a method of an interface.
    pub const NO_BODY: Self = Self(16);

    /// It is a value that a variable, a property or a field names, as in `const f = () => 1`.
    pub const VALUE: Self = Self(32);

    /// A Python class member explicitly declared with @staticmethod.
    pub const STATIC_METHOD: Self = Self(64);

    /// Both together.
    #[must_use]
    pub fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// True when all of `other` are set.
    #[must_use]
    pub fn has(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
