//! The `CheckEntry` type of the `checks` module, in its own file (CODE-13).

use super::CheckFn;

/// One row of the registry.
#[derive(Clone, Copy, Debug)]
pub struct CheckEntry {
    /// The step ID, as `check = "<id>"` in `harness/gates.toml` names it.
    pub id: &'static str,
    /// The check.
    pub run: CheckFn,
    /// True when `check-harness` runs it.
    pub harness: bool,
    /// True when `verify` prints `SKIP` for it when there is no merge base.
    pub needs_merge_base: bool,
}
