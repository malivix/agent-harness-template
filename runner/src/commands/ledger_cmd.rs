//! Where `harness stats` finds the ledger ([`crate::ledger`]).

use std::path::PathBuf;

use crate::exit::HarnessError;

/// The ledger root of the current folder: the workspace root at a workspace, else the ledger
/// root of the checkout.
///
/// # Errors
///
/// Returns the error of [`crate::repo::toplevel`].
pub(super) fn here() -> Result<PathBuf, HarnessError> {
    if let Some(root) = std::env::current_dir()
        .ok()
        .and_then(|folder| crate::workspace::root_of(&folder))
    {
        crate::own_paths::check(&root)?;
        return Ok(root);
    }
    Ok(crate::ledger::root_for(&crate::repo::toplevel()?))
}
