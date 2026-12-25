//! One checkout, comparison and target for all passes of a pull request.

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use super::{Level, default_name, event, preview, runner_pin};
use crate::config::project;
use crate::exit::HarnessError;
use crate::git::{self, ObjectId};
use crate::verify::plan::Place;

/// A nested verifier compares its own inputs with this value. It never uses it to select a ref.
const EXPECTED: &str = "HARNESS_EXPECTED_PR_INPUTS";

#[derive(Clone, PartialEq, Eq)]
pub(super) struct PrInputs {
    pub(super) branch: String,
    pub(super) target: Option<ObjectId>,
    checkout: ObjectId,
    comparison: Comparison,
}

#[derive(Clone, PartialEq, Eq)]
enum Comparison {
    Direct(Option<ObjectId>),
    Preview { base: ObjectId, event: Arc<str> },
}

// Keep the event payload out of diagnostics.
impl std::fmt::Debug for PrInputs {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PrInputs")
            .field("base", &self.base())
            .finish_non_exhaustive()
    }
}

fn changed() -> HarnessError {
    HarnessError::Environment {
        what: "pr-inputs: pull request inputs changed during verification\nhelp: check the checkout and target branch".to_owned(),
        install: "retry in a fresh checkout of the pull request".to_owned(),
    }
}

impl PrInputs {
    pub(super) fn read(
        root: &Path,
        vars: &[(OsString, OsString)],
        level: Level,
    ) -> Result<Self, HarnessError> {
        let inputs = if let Some(preview) = preview::resolve(root, vars)? {
            Self {
                branch: preview.branch,
                target: Some(preview.target),
                checkout: preview.checkout,
                comparison: Comparison::Preview {
                    base: preview.base,
                    event: preview.event,
                },
            }
        } else {
            let branch = default_name(root, "", Place::CiPullRequest, vars)?
                .name()
                .to_owned();
            let tips = git::Tips::read(root, &branch)?;
            let base = tips.merge_base(root)?;
            let checkout = tips.head.ok_or_else(changed)?;
            let target = tips.branch;
            Self {
                branch,
                target,
                checkout,
                comparison: Comparison::Direct(base),
            }
        };
        if level == Level::FromBase
            && let Some(expected) = event::var(vars, EXPECTED)
            && expected != inputs.identity()
        {
            return Err(changed());
        }
        Ok(inputs)
    }

    /// The IDs have fixed alphabets. Keep the variable-length branch name last.
    fn identity(&self) -> String {
        format!(
            "{}:{}:{}:{}",
            self.checkout.as_str(),
            self.target.as_ref().map_or("", ObjectId::as_str),
            self.base().map_or("", ObjectId::as_str),
            self.branch
        )
    }

    pub(super) fn base(&self) -> Option<&ObjectId> {
        match &self.comparison {
            Comparison::Direct(base) => base.as_ref(),
            Comparison::Preview { base, .. } => Some(base),
        }
    }

    pub(super) fn event(&self) -> Option<&str> {
        match &self.comparison {
            Comparison::Direct(_) => None,
            Comparison::Preview { event, .. } => Some(event),
        }
    }

    pub(super) fn bind(&self, root: &Path, command: &mut Command) -> Result<(), HarnessError> {
        self.check(root)?;
        command.env(EXPECTED, self.identity());
        Ok(())
    }

    pub(super) fn check_pin(&self, root: &Path) -> Result<(), HarnessError> {
        if let Comparison::Preview { base, .. } = &self.comparison {
            return runner_pin::check_preview(root, base.as_str());
        }
        let revision = self.base().or(self.target.as_ref());
        runner_pin::check(
            &project::trusted::load_at(root, revision)?,
            runner_pin::RUNNING,
        )
    }

    pub(super) fn effective_base(&self) -> Option<String> {
        self.base()
            .filter(|base| **base != self.checkout)
            .map(|base| base.as_str().to_owned())
    }

    pub(super) fn check_head(&self, head: Option<&str>) -> Result<(), HarnessError> {
        if head == Some(self.checkout.as_str()) {
            Ok(())
        } else {
            Err(changed())
        }
    }

    pub(super) fn check(&self, root: &Path) -> Result<(), HarnessError> {
        let tips = git::Tips::read(root, &self.branch)?;
        self.check_head(tips.head.as_ref().map(ObjectId::as_str))?;
        if tips.branch != self.target {
            return Err(changed());
        }
        Ok(())
    }
}
