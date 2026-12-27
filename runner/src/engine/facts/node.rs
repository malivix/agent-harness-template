//! The `Node` type.

use super::NodeKind;

/// One node of the tree, 12 bytes. The nodes of a file stand in reading order in one list, and
/// each knows how many are below it. So a walk is a loop from front to back, and to skip a node
/// is one addition.
///
/// A node has no end token: it reaches up to the next node that is not below it, or to the end of
/// the node around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Node {
    /// What it is.
    pub kind: NodeKind,
    /// The sum of the constants below.
    pub flags: u8,
    /// A number that depends on the kind. At `u16::MAX` it means "at least".
    pub count: u16,
    /// Its first token, or the token that [`NodeKind`] names.
    pub token: u32,
    /// How many nodes are below it, without itself.
    pub size: u32,
}

impl Node {
    /// The block of an `else`.
    pub const ELSE: u8 = 1;
    /// An `if` that continues an `if`.
    pub const CHAINED: u8 = 1;
    /// The loop tests after its block.
    pub const AFTER: u8 = 1;
    /// The loop has no test.
    pub const ENDLESS: u8 = 2;
    /// The statement that a loop runs after each round.
    pub const UPDATE: u8 = 1;
    /// The arm goes on into the next one.
    pub const FALLS_THROUGH: u8 = 1;
    /// The part of a ternary that is tested.
    pub const TESTED: u8 = 1;
    /// The first operator of a run of equal ones.
    pub const RUN_START: u8 = 1;
    /// The name is read before it is written.
    pub const READS: u8 = 1;
    /// A call of a macro.
    pub const MACRO: u8 = 1;
    /// A call with `new`: it makes a value of the class that it names.
    pub const NEW: u8 = 2;
    /// It leaves only on an error.
    pub const ON_ERROR: u8 = 1;
    /// It names its loop.
    pub const LABELED: u8 = 1;

    /// True when `flag` is set.
    #[must_use]
    pub fn has(self, flag: u8) -> bool {
        self.flags & flag != 0
    }
}
