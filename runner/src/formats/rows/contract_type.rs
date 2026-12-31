//! The `ContractType` type.

use super::ContractField;

/// A type of a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContractType {
    /// Its name.
    pub name: String,
    /// Its fields. For a choice, its values.
    pub fields: Vec<ContractField>,
    /// An explicit object type omitted from the fields, even with no properties.
    pub requires_object: bool,
    /// Its line.
    pub line: u32,
}
