//! The `Selection` type of the `plan` module, in its own file (CODE-13).

use serde::{Deserialize, Serialize};

/// Which steps of the tier a run plans (R-336).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Selection {
    /// Every step of the tier.
    #[default]
    Tier,
    /// `--pre-commit`: the in-process checks but `commits`, and the program steps with
    /// `pre_commit = true` (R-345).
    PreCommit,
}
