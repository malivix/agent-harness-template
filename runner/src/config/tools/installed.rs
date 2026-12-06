//! The `Installed` type of the `tools` module, in its own file (CODE-13).

/// What `--version` of the installed copy of a tool said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Installed {
    /// There is no program under `.harness/tools/bin` of the main checkout.
    Absent,
    /// The program printed this version.
    Version(String),
    /// The program exists but failed or printed no version.
    Unreadable,
}
