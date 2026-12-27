//! One start of Git that ends by itself.

use std::path::Path;
use std::process::{Child, Command, Output, Stdio};

use crate::exit::HarnessError;
use crate::git::{self, partial};

/// A running Git. Several can work at the same time, and each is read when its answer is needed.
#[derive(Debug)]
pub(super) struct Call {
    /// `None` after [`Call::finish`] took it.
    child: Option<Child>,
    name: String,
}

impl Call {
    /// Starts Git in `root`. The first word of `args` is the name in an error.
    pub(super) fn start(root: &Path, args: &[&str]) -> Result<Self, HarnessError> {
        Self::start_with(partial::offline(root), args)
    }

    /// As [`Call::start`], with a prepared command.
    pub(super) fn start_with(mut git: Command, args: &[&str]) -> Result<Self, HarnessError> {
        let child = git
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| git::start_error(&error))?;
        Ok(Self {
            child: Some(child),
            name: args.first().copied().unwrap_or_default().to_owned(),
        })
    }

    /// Waits for the end, whatever the exit code is.
    pub(super) fn finish(mut self) -> Result<Output, HarnessError> {
        let Some(child) = self.child.take() else {
            return Err(fault(&format!("git {} was read twice", self.name)));
        };
        child
            .wait_with_output()
            .map_err(|error| git::start_error(&error))
    }

    /// As [`Call::finish`], with a failure as an error.
    pub(super) fn bytes(self) -> Result<Vec<u8>, HarnessError> {
        let name = self.name.clone();
        let output = self.finish()?;
        if output.status.success() {
            return Ok(output.stdout);
        }
        let why = String::from_utf8_lossy(&output.stderr);
        Err(fault(&format!("git {name} failed: {}", why.trim())))
    }
}

impl Drop for Call {
    /// An error elsewhere leaves this one unread. It must not outlive the run.
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            stop(&mut child);
        }
    }
}

/// Ends a Git that only reads, and collects it.
pub(super) fn stop(child: &mut Child) {
    // It can have ended already, and then both calls have nothing to do.
    drop(child.kill());
    drop(child.wait());
}

/// Git gave no usable answer.
pub(super) fn fault(what: &str) -> HarnessError {
    HarnessError::Environment {
        what: what.to_owned(),
        install: "check the repository with `git status` and `git fsck`".to_owned(),
    }
}
