//! The `TypeMark` type.

use super::{Rows, TypeForm};

/// The inside of a type, as the tree reader saw it. A block that adds methods to a type that is
/// declared elsewhere, such as `impl`, has a mark of its own with the form
/// [`TypeForm::Extension`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TypeMark {
    /// Its row in `Tree::items`.
    pub item: u32,
    /// The form.
    pub form: TypeForm,
    /// Its rows in `Tree::members`.
    pub members: Rows,
    /// The types that it extends or implements, in `Tree::bases`.
    pub bases: Rows,
}
