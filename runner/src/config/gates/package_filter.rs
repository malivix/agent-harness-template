//! The `PackageFilter` type of the `gates` module, in its own file (CODE-13).

use serde::Deserialize;

/// Which of the step's crates `{packages}` names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PackageFilter {
    /// Every crate the scope selects.
    #[default]
    All,
    /// Only the crates with a library target. The step is skipped when none is left.
    Lib,
}
