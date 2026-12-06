//! The `Scope` type of the `gates` module, in its own file (CODE-13).

use serde::Deserialize;

/// Which crates a step covers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Scope {
    /// The whole workspace.
    #[default]
    Workspace,
    /// Only the changed crates (or units). The step is skipped when none changed.
    /// `changed-units` is the language-neutral name.
    #[serde(alias = "changed-units")]
    ChangedCrates,
}
