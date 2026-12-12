//! The `CrateScope` type of the `plan` module, in its own file (CODE-13).

/// Which crates count as changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrateScope {
    /// The crates that hold a changed path.
    Changed,
    /// Every crate, from `--all-crates`.
    All,
    /// All packages and unit programs, from `--all-units`.
    AllUnits,
}
