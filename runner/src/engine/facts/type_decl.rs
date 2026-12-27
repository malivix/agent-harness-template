//! The `TypeDecl` type.

use super::{Rows, TypeForm};

/// The inside of a type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TypeDecl {
    /// Its row in `FileRecord::items`.
    pub item: u32,
    /// The form.
    pub form: TypeForm,
    /// Its rows in `FileRecord::members`.
    pub members: Rows,
    /// The types that it extends or implements, as written, in `FileRecord::bases`.
    pub bases: Rows,
}
