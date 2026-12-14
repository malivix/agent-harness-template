//! Keep the committed Cargo lock decision for one verification pass.

use crate::exit::HarnessError;
use crate::git;
use crate::verify::run_step::{Deadline, Listing, capture_output};
use std::collections::BTreeMap;
use std::path::Path;

/// Only the base is fixed. A previous command may have created a local lock.
pub(super) struct BaseLocks<'a> {
    root: &'a Path,
    base: Option<&'a str>,
    paths: BTreeMap<String, bool>,
}

impl<'a> BaseLocks<'a> {
    pub(super) fn new(root: &'a Path, base: Option<&'a str>) -> Self {
        Self {
            root,
            base,
            paths: BTreeMap::new(),
        }
    }

    /// Remove the configured option only if neither checkout has a lockfile.
    /// Return an error if the local path or base cannot be read within the deadline.
    pub(super) fn arguments(
        &mut self,
        dir: Option<&str>,
        program: &str,
        mut args: Vec<String>,
        deadline: Deadline,
    ) -> Result<Vec<String>, HarnessError> {
        if !program.starts_with("cargo")
            || !args
                .iter()
                .take_while(|arg| *arg != "--")
                .any(|arg| arg == "--locked")
        {
            return Ok(args);
        }
        let lock = match dir.map(|dir| dir.trim_matches('/')) {
            None | Some("" | ".") => "Cargo.lock".to_owned(),
            Some(dir) => format!("{dir}/Cargo.lock"),
        };
        match self.root.join(&lock).symlink_metadata() {
            Ok(_) => return Ok(args),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(HarnessError::Environment {
                    what: format!("cargo-lock: cannot check the local `Cargo.lock`: {error}"),
                    install: "check the step folder and its permissions".to_owned(),
                });
            }
        }
        if !self.committed(lock, deadline)? {
            let mut options = true;
            args.retain(|arg| {
                options &= arg != "--";
                !options || arg != "--locked"
            });
        }
        Ok(args)
    }

    fn committed(&mut self, lock: String, deadline: Deadline) -> Result<bool, HarnessError> {
        let Some(base) = self.base else {
            return Ok(false);
        };
        if let Some(found) = self.paths.get(&lock) {
            return Ok(*found);
        }
        let mut query = git::tree_path_command(self.root, base, &lock)?;
        let failed = |reason: String| HarnessError::Environment {
            what: format!("cargo-lock: cannot check `Cargo.lock` at the merge base: {reason}"),
            install: "check that the base tree is available and retry".to_owned(),
        };
        let found = match capture_output(&mut query, Some(deadline))
            .map_err(|error| failed(error.to_string()))?
        {
            Listing::StartError(error) => return Err(git::start_error(&error)),
            Listing::Output(output) if output.status == Some(0) => !output.stdout.is_empty(),
            Listing::Output(output) => {
                let reason = output.status.map_or_else(
                    || "`git ls-tree` stopped without an exit code".to_owned(),
                    |code| format!("`git ls-tree` exited with code `{code}`"),
                );
                return Err(failed(reason));
            }
        };
        self.paths.insert(lock, found);
        Ok(found)
    }
}
