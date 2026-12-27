//! The `ContractOperation` type.

use super::ContractField;

/// Something that can be called.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContractOperation {
    /// Its name: `GET /orders/{id}`, `shop.Orders.Get` or `Query.order`.
    pub name: String,
    /// What the caller gives.
    pub input: Vec<ContractField>,
    /// What comes back: the status or the name, and its type.
    pub outputs: Vec<(String, Option<String>)>,
    /// Its line.
    pub line: u32,
}
