//! A project may restrict a qualified name in one role while allowing it in another.
use serde::Deserialize;

/// What use of the name is forbidden.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Ord, PartialOrd, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BanKind {
    /// Calling a function.
    Call,
    /// Naming a type.
    Type,
}
impl BanKind {
    pub(crate) fn word(self) -> &'static str {
        match self {
            Self::Call => "call",
            Self::Type => "type",
        }
    }
}
/// A qualified name from a library or project module.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Ord, PartialOrd, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ban {
    /// Module and member, as in `std::env::current_dir`.
    pub path: String,
    /// Whether a call or type use counts.
    pub kind: BanKind,
}
impl Ban {
    pub(super) fn qualified(&self) -> bool {
        let text = self.path.as_str();
        if text.chars().any(|c| c.is_control() || c.is_whitespace()) {
            return false;
        }
        let separator = if text.contains("::") { "::" } else { "." };
        text.contains(separator) && text.split(separator).all(|s| !s.is_empty())
    }
}
