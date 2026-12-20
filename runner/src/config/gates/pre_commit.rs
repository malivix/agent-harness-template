//! The `PreCommit` type of the `gates` module, in its own file (CODE-13).

/// Whether `verify --pre-commit`, the pre-commit hook, runs a program step (R-336).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PreCommit {
    /// Only a run of the whole tier runs the step: the default.
    #[default]
    Skip,
    /// `pre_commit = true`: the hook runs the step too.
    Run,
}
