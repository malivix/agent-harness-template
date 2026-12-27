//! The `SourceLanguage` type.

use std::path::Path;

/// A language with a reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SourceLanguage {
    /// Rust.
    Rust,
    /// Python.
    Python,
    /// TypeScript without markup: `<T>x` is a cast there.
    TypeScript,
    /// TypeScript with markup: `<T>` opens a tag there.
    Script,
    /// JavaScript, which has markup too. `f(a < b, c > (d))` compares twice there, and is a call
    /// with types in TypeScript.
    JavaScript,
    /// Go.
    Go,
}

impl SourceLanguage {
    /// The language of a file, from its ending.
    #[must_use]
    pub fn of(path: &Path) -> Option<Self> {
        Some(match path.extension()?.to_str()? {
            "rs" => Self::Rust,
            "py" | "pyi" => Self::Python,
            "ts" | "mts" | "cts" => Self::TypeScript,
            "tsx" => Self::Script,
            "jsx" | "js" | "mjs" | "cjs" => Self::JavaScript,
            "go" => Self::Go,
            _ => return None,
        })
    }
}
