//! The `Link` type.

use super::{NameId, RowRef};

/// Where a name leads. The rows are rows of `FileRecord::items`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Link {
    /// One target, in the same file or through a resolved import, and no local name hides it:
    /// neither the function nor one around it has [`NameFlags::MADE_HERE`] for the name. A name
    /// that is both made here and used in another place of the function is doubtful.
    ///
    /// [`NameFlags::MADE_HERE`]: super::NameFlags::MADE_HERE
    Certain(RowRef),
    /// Several targets, a method on a receiver of unknown type, a name that was handed on, or a
    /// target with an unread part.
    Doubtful {
        /// The first target.
        first: RowRef,
        /// How many there are. It stops at `u16::MAX`.
        count: u16,
    },
    /// Nothing fits.
    Missing,
    /// A name that the function makes itself, such as a parameter or a variable. It is no item and
    /// counts as no link.
    Local,
    /// A package or a standard module, named by a manifest or by the language.
    Outside(NameId),
}
