//! A counterpart known to run outside the repository.
use serde::Deserialize;

/// One namespace. Names in different namespaces cannot satisfy one another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
#[repr(u16)]
pub enum PartnerKind {
    /// A setting name.
    Setting,
    /// A topic name.
    Topic,
    /// A column name.
    Column,
    /// A table name.
    Table,
    /// A flag name.
    Flag,
    /// A permission name.
    Permission,
    /// A route name.
    Route,
    /// An event name.
    Event,
    /// A translation name.
    Translation,
    /// A cache name.
    Cache,
}
impl PartnerKind {
    pub(crate) const ALL: [Self; 10] = [
        Self::Setting,
        Self::Topic,
        Self::Column,
        Self::Table,
        Self::Flag,
        Self::Permission,
        Self::Route,
        Self::Event,
        Self::Translation,
        Self::Cache,
    ];
    pub(crate) fn word(self) -> &'static str {
        match self {
            Self::Setting => "setting",
            Self::Topic => "topic",
            Self::Column => "column",
            Self::Table => "table",
            Self::Flag => "flag",
            Self::Permission => "permission",
            Self::Route => "route",
            Self::Event => "event",
            Self::Translation => "translation",
            Self::Cache => "cache",
        }
    }
}

/// What the outside party does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PartnerSide {
    /// Consumes the name.
    Read,
    /// Supplies the name.
    Write,
}

/// A named external reader or writer.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Partner {
    /// The kind of declaration.
    pub kind: PartnerKind,
    /// Exact identifier.
    pub name: String,
    /// The external role.
    pub side: PartnerSide,
}
