//! The `Contract` type.

use std::path::Path;
use std::sync::Arc;

use super::{ContractKind, ContractOperation, ContractType};

/// What a service promises.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contract {
    /// Its path below the root.
    pub path: Arc<Path>,
    /// Its form.
    pub kind: ContractKind,
    /// What can be called.
    pub operations: Vec<ContractOperation>,
    /// The types of the messages.
    pub types: Vec<ContractType>,
}
