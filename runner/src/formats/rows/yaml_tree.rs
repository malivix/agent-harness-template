//! The `YamlTree` type.

use std::path::Path;
use std::sync::Arc;

use super::YamlNode;

/// A YAML file. Each document in it has a root node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct YamlTree {
    /// Its path below the root.
    pub path: Arc<Path>,
    /// Its nodes, in the order of the file.
    pub nodes: Vec<YamlNode>,
}
