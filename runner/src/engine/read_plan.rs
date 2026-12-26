//! The `ReadPlan` type.

use super::ProjectSettings;
use super::facts::FactSet;
use crate::measures::Unit;

/// What [`read()`](super::read()) shall do with the files.
#[derive(Clone, Debug)]
pub struct ReadPlan<'a> {
    /// The units with a due row. Each may write notes.
    pub units: &'a [&'a dyn Unit],
    /// The facts of all due rows. Without `Base` the old versions are not read, and without
    /// `Flow` and `DefUse` no function is kept.
    pub needs: FactSet,
    /// What the manifests say: first for the head, then for each merge base in the order of
    /// `Change::bases`. A side without an entry gets the default, which knows nothing.
    pub settings: Vec<ProjectSettings>,
}
