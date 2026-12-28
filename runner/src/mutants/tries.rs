//! The `Tries` type.

/// What a run of the check `mutants` tries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tries {
    /// The change, within the time that somebody waits.
    #[default]
    Change,
    /// All of the change: `--no-limit`.
    WholeChange,
    /// A sample of the whole project: the tier `scheduled`.
    Sample,
}
