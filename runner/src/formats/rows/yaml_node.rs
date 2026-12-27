//! The `YamlNode` type.

use super::SettingText;

/// A node of a YAML file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct YamlNode {
    /// The node around it, in `YamlTree::nodes`.
    pub parent: Option<u32>,
    /// Its key. `None` for an item of a list and for a root.
    pub key: Option<String>,
    /// Its value. `None` for a map or a list.
    pub value: Option<SettingText>,
    /// Its tag, such as `!Ref`, when it gives the value another meaning than its text.
    pub tag: Option<Box<str>>,
    /// Its line.
    pub line: u32,
}
