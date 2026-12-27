//! The default branch of a `verify` run: its name, its `harness/gates.toml` and the merge
//! base the run trusts, in its own file (CODE-13).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::config::gates::GatesFile;
use crate::config::quality::QualityFile;
use crate::exit::HarnessError;
use crate::git;
use crate::verify::plan::{Baseline, Place};

use super::event;

/// The reason on the `GATE-DIFF` row of a step the branch removed or changed.
const CHANGED_REASON: &str =
    "the branch removed or changed this step; a changed step ran in its branch version";

/// The reason on the `GATE-DIFF` row of each step when the default branch has no gates file.
pub(super) const SCAFFOLD_REASON: &str =
    "the default branch has no harness/gates.toml; the branch copy ran";

/// The reason on the `GATE-DIFF` row of each step of a local run with no default-branch ref.
const NO_REF_REASON: &str = "no default-branch ref was found; the branch copy ran";

/// The default branch's `harness/gates.toml`, as the run found it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DefaultCopy {
    /// The copy, whose `default_branch` matches the name in use.
    Found(GatesFile),
    /// The copy names another `default_branch`.
    Mismatch(GatesFile),
    /// The default branch has no `harness/gates.toml`: the first scaffold.
    Scaffold,
    /// No default-branch ref exists.
    NoRef,
}

impl DefaultCopy {
    /// The planner's view of the copy.
    #[must_use]
    pub fn baseline(&self) -> Baseline<'_> {
        match self {
            Self::Found(file) => Baseline::Default(file),
            Self::Mismatch(file) => Baseline::Mismatch(file),
            Self::Scaffold => Baseline::Scaffold,
            Self::NoRef => Baseline::NoRef,
        }
    }

    /// The reason each `GATE-DIFF` row prints, when the default branch is named `name`.
    #[must_use]
    pub fn reason(&self, name: &str) -> String {
        match self {
            Self::Found(_) => CHANGED_REASON.to_owned(),
            Self::Mismatch(file) => format!(
                "the {name} copy of harness/gates.toml names default_branch {}, not {name}; \
                 every step is marked",
                file.default_branch
            ),
            Self::Scaffold => SCAFFOLD_REASON.to_owned(),
            Self::NoRef => NO_REF_REASON.to_owned(),
        }
    }
}

pub(super) fn config(message: String) -> HarnessError {
    HarnessError::Config {
        path: Path::new("harness").join("gates.toml"),
        line: None,
        message,
    }
}

/// A branch named only by the checkout must pass the local first-run check.
#[derive(Debug)]
pub(super) enum TargetBranch {
    Trusted(String),
    Configured(String),
}

impl TargetBranch {
    pub(super) fn name(&self) -> &str {
        match self {
            Self::Trusted(name) | Self::Configured(name) => name,
        }
    }
}

/// The default branch name. The branch never picks it on CI.
///
/// - On a CI pull request it is the base branch, from `GITHUB_BASE_REF` or, on a review
///   event, the event file's `pull_request.base.ref`. It is required.
/// - On another CI run it is the branch `origin/HEAD` points at. Without that ref, it is the
///   name GitHub gives the run (see [`event::default_branch`]). One of them is required.
/// - On a local run it is the `origin/HEAD` branch, else `from_file`: the branch's own
///   `[workspace] default_branch` of `harness/project.toml`, else `[repo] default_branch` of
///   `harness/gates.toml` (ruling R-16).
///
/// A name from the file is checked by [`first_run_reason`]: when the branch itself could be
/// that default, the local run is a first run against an empty base. A run on the
/// `origin/HEAD` branch is fine: its default copy is the branch copy, so no step differs.
pub(super) fn default_name(
    root: &Path,
    from_file: &str,
    place: Place,
    vars: &[(OsString, OsString)],
) -> Result<TargetBranch, HarnessError> {
    let name = match place {
        Place::CiPullRequest => event::base_ref(vars).ok_or_else(|| {
            config(
                "this CI pull request run has no GITHUB_BASE_REF; fix: run verify --ci from \
                 the pull_request event, which sets it"
                    .to_owned(),
            )
        }),
        Place::Ci | Place::CiDefaultTip => match git::origin_head(root)? {
            Some(name) => Ok(name),
            None => event::default_branch(vars).ok_or_else(|| {
                config(
                    "this CI run has no default branch: no refs/remotes/origin/HEAD, no \
                     schedule GITHUB_REF and no repository.default_branch in the event file; \
                     fix: run verify --ci from a push or schedule event, or set origin/HEAD"
                        .to_owned(),
                )
            }),
        },
        Place::Local => match git::origin_head(root)? {
            Some(name) => Ok(name),
            None => return Ok(TargetBranch::Configured(from_file.to_owned())),
        },
    }?;
    Ok(TargetBranch::Trusted(name))
}

/// Why a local run with the default name `name` from the branch's own files is a first run
/// (ruling R-16), or `None` when the name is trusted: `origin/HEAD` names the default branch,
/// or the named branch is neither the current branch nor a commit equal to `HEAD` or to
/// `HEAD`'s second parent.
///
/// A branch that names itself the default could otherwise judge itself by its own copy. A
/// first run therefore trusts no default copy and compares with an empty base: every file
/// counts as changed, every step runs, and each step that needs a merge base reports `SKIP`
/// with its reason, never `PASS`. A new project reaches rows this way with no git setup.
///
/// # Errors
///
/// Returns the error of git.
pub(super) fn first_run_reason(
    root: &Path,
    target: &TargetBranch,
    commit: Option<&git::ObjectId>,
) -> Result<Option<String>, HarnessError> {
    let TargetBranch::Configured(name) = target else {
        return Ok(None);
    };
    if git::current_branch(root)?.as_deref() == Some(name.as_str()) {
        return Ok(Some(format!(
            "you are on `{name}`, and origin/HEAD is not set"
        )));
    }
    let Some(commit) = commit else {
        return Ok(None);
    };
    let [head, second] = git::resolve_all(root, ["HEAD", "HEAD^2"])?;
    for (found, what) in [
        (head, "the commit that you are on"),
        (second, "merged into the commit that you are on"),
    ] {
        if found.as_deref() == Some(commit.as_str()) {
            return Ok(Some(format!(
                "`{name}` is {what}, and origin/HEAD is not set"
            )));
        }
    }
    Ok(None)
}

/// The merge base the run uses. A merge base equal to `HEAD` means the run is on the default
/// branch itself, so there is no change set to trust; it counts as none and the run fails
/// closed.
pub(super) fn effective_merge_base(
    root: &Path,
    merge_base: Option<String>,
    pr: Option<&super::PrInputs>,
) -> Result<Option<String>, HarnessError> {
    if let Some(inputs) = pr {
        return Ok(inputs.effective_base());
    }
    if merge_base.is_none() {
        return Ok(None);
    }
    let head = git::commit_of(root, "HEAD")?;
    Ok(merge_base.filter(|base| head.as_deref() != Some(base.as_str())))
}

/// One verification pass reads both policy files from the same commit.
pub(super) struct DefaultPolicy {
    pub(super) name: String,
    pub(super) copy: DefaultCopy,
    pub(super) commit: Option<git::ObjectId>,
}

impl DefaultPolicy {
    pub(super) fn no_ref(name: String) -> Self {
        Self {
            name,
            copy: DefaultCopy::NoRef,
            commit: None,
        }
    }

    pub(super) fn load(
        root: &Path,
        name: String,
        commit: Option<git::ObjectId>,
    ) -> Result<Self, HarnessError> {
        let Some(commit) = commit else {
            return Ok(Self::no_ref(name));
        };
        let copy = gates_at(root, &name, &commit)?;
        Ok(Self {
            name,
            copy,
            commit: Some(commit),
        })
    }

    /// Keep the stricter stage for each row. A scaffold has no default policy.
    pub(super) fn effective_quality(
        &self,
        root: &Path,
        branch: QualityFile,
    ) -> Result<QualityFile, HarnessError> {
        let Some(commit) = &self.commit else {
            return Ok(branch);
        };
        if matches!(self.copy, DefaultCopy::Scaffold) {
            return Ok(branch);
        }
        let Some(text) = git::show(root, commit.as_str(), "harness/quality.toml")? else {
            return Ok(branch);
        };
        let path = PathBuf::from(format!("{}:harness/quality.toml", self.name));
        let default = QualityFile::from_toml_at(&text, &path)?;
        Ok(QualityFile::stricter(&default, &branch))
    }

    /// Check the target again after reading policy and comparing history.
    pub(super) fn matching_tip(&self, root: &Path) -> Result<Option<String>, HarnessError> {
        let tips = git::Tips::read(root, &self.name)?;
        if tips.branch != self.commit {
            return Err(HarnessError::Environment {
                what: format!(
                    "the target branch {} changed during verification",
                    self.name
                ),
                install: "run verification again with the updated target".to_owned(),
            });
        }
        let at_tip = tips.head.filter(|head| self.commit.as_ref() == Some(head));
        Ok(at_tip.map(|head| head.as_str().to_owned()))
    }
}

/// A default gate may name a check this build does not have.
fn gates_at(root: &Path, name: &str, commit: &git::ObjectId) -> Result<DefaultCopy, HarnessError> {
    let Some(text) = git::show(root, commit.as_str(), "harness/gates.toml")? else {
        return Ok(DefaultCopy::Scaffold);
    };
    // Any check name is taken: a branch that deletes a check and its step still plans, and
    // the step shows as removed (harness.md, option B).
    let file = GatesFile::from_toml_any_check(&text).map_err(|error| match error {
        HarnessError::Config { line, message, .. } => HarnessError::Config {
            path: PathBuf::from(format!("{name}:harness/gates.toml")),
            line,
            message,
        },
        other @ (HarnessError::Usage(_)
        | HarnessError::PendingCopy(_)
        | HarnessError::Unmet(_)
        | HarnessError::Environment { .. }) => other,
    })?;
    if file.default_branch == name {
        Ok(DefaultCopy::Found(file))
    } else {
        Ok(DefaultCopy::Mismatch(file))
    }
}
