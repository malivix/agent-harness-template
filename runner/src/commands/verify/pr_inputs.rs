//! One checkout, comparison and target for all passes of a pull request.

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

use super::{Level, default_name, event, preview, runner_pin};
use crate::config::project;
use crate::exit::HarnessError;
use crate::git::{self, ObjectId};
use crate::verify::plan::Place;

/// A nested verifier compares its own inputs with this value. It never uses it to select a ref.
const EXPECTED: &str = "HARNESS_EXPECTED_PR_INPUTS";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PrInputs {
    pub(super) branch: String,
    pub(super) target: Option<ObjectId>,
    pub(super) base: Option<ObjectId>,
    pub(super) preview: Option<preview::Verified>,
    checkout: ObjectId,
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
                branch: preview.branch.clone(),
                target: Some(preview.target.clone()),
                base: Some(preview.base.clone()),
                checkout: preview.checkout.clone(),
                preview: Some(preview),
            }
        } else {
            let branch = default_name(root, "", Place::CiPullRequest, vars)?
                .name()
                .to_owned();
            let target = git::branch_tip(root, &branch)?;
            let checkout = git::head_id(root)?.ok_or_else(changed)?;
            let base = git::merge_base_between(root, &checkout, target.as_ref())?;
            Self {
                branch,
                target,
                base,
                checkout,
                preview: None,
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
            self.base.as_ref().map_or("", ObjectId::as_str),
            self.branch
        )
    }

    pub(super) fn bind(&self, command: &mut Command) {
        command.env(EXPECTED, self.identity());
    }

    pub(super) fn check_pin(&self, root: &Path) -> Result<(), HarnessError> {
        if let Some(preview) = &self.preview {
            return runner_pin::check_preview(root, preview.base.as_str());
        }
        let revision = self
            .base
            .as_ref()
            .or(self.target.as_ref())
            .map(ObjectId::as_str);
        runner_pin::check(
            &project::trusted::load_at(root, revision)?,
            runner_pin::RUNNING,
        )
    }

    pub(super) fn effective_base(&self) -> Option<String> {
        self.base
            .as_ref()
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
        self.check_head(git::commit_of(root, "HEAD")?.as_deref())?;
        if git::branch_tip(root, &self.branch)? != self.target {
            return Err(changed());
        }
        Ok(())
    }
}
