//! The `IssueKind` type of the `tree` module, in its own file (CODE-13).

/// Why a part of the tree cannot be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IssueKind {
    /// A `#[path]` that leaves the crate folder.
    PathOutside,
    /// A `#[path]` that names a file that is not a `.rs` file.
    PathNotRust,
    /// An `include!` that pulls in code, or an `include_str!` of a `.rs` file.
    Include,
    /// A `mod name;` inside a macro call or definition.
    MacroMod,
    /// A module with a path attribute whose file was not found.
    Unresolved,
}

impl IssueKind {
    /// The fix line.
    #[must_use]
    pub fn fix(&self) -> &'static str {
        match self {
            Self::PathOutside => {
                "keep the module inside the crate folder; a #[path] may not leave it"
            }
            Self::PathNotRust => "point #[path] at a .rs file so the check can read it",
            Self::Include => "replace include! with a mod item so the check can read the code",
            Self::MacroMod => "declare the module outside the macro so the check can read it",
            Self::Unresolved => {
                "the module file could not be found; write a plain mod with a .rs file"
            }
        }
    }
}
