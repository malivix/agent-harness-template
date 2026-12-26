//! The commits that a change is compared with.
//!
//! Without a target the rules are those of `verify` (ruling R-16): the branch must not choose
//! what it is compared with. Where `verify` finds no merge base, neither does this module.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::call::{Call, fault};
use super::event::{Event, Preview, Vars};
use super::objects::{Objects, Tip};
use crate::config::gates::GatesFile;
use crate::config::project::Project;
use crate::engine::answer::Reason;
use crate::engine::facts::ObjectId;
use crate::exit::HarnessError;
use crate::git;

/// The commits of a run, fixed once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Goal {
    /// The commit that is checked out.
    pub(super) head: Option<ObjectId>,
    /// Every best merge base, sorted.
    pub(super) bases: Result<Vec<ObjectId>, Reason>,
    /// The commits of the branch: those of the second one that the first one does not hold.
    pub(super) branch: Option<(ObjectId, ObjectId)>,
}

/// Finds the commits. `most` is the number of merge bases that are compared.
pub(super) fn find(
    root: &Path,
    target: Option<&str>,
    most: usize,
    vars: Vars<'_>,
    objects: &mut Objects,
) -> Result<Goal, HarnessError> {
    let without = |head: Option<ObjectId>, why| Goal {
        head,
        bases: Err(why),
        branch: None,
    };
    if let Some(name) = target
        && (name.is_empty() || name.starts_with('-') || name.contains('\n'))
    {
        let what = format!("`{name}` is no branch and no commit");
        return Err(HarnessError::Usage(what));
    }
    let Some(head) = objects.commit("HEAD")? else {
        return Ok(without(None, Reason::NoMergeBase));
    };
    let clone = GitFolder::of(root);
    let found = match target {
        Some(name) => match branch(objects, name)? {
            Some(tip) => Some(tip.id),
            None => objects.commit(name)?.map(|tip| tip.id),
        },
        None => match Event::read(vars) {
            Event::Preview(preview) => {
                let bases = preview_base(root, &head, &preview, objects)?;
                return Ok(match bases {
                    Ok((base, tip)) => Goal {
                        head: Some(head.id),
                        bases: Ok(vec![base]),
                        branch: Some((base, tip)),
                    },
                    Err(why) => without(Some(head.id), why),
                });
            }
            event @ (Event::None | Event::Request(_) | Event::Other(_)) => {
                default_target(root, &head, event, &clone, objects)?
            }
        },
    };
    let Some(target_commit) = found else {
        return Ok(without(Some(head.id), Reason::NoMergeBase));
    };
    if target.is_none() && objects.commit("HEAD^1")?.is_none() {
        // As for `verify`, a first commit has no base. In a shallow clone nobody knows whether
        // it is the first one.
        if clone.is_shallow() {
            return Ok(without(Some(head.id), Reason::ShallowHistory));
        }
        if head.parents.is_empty() {
            return Ok(without(Some(head.id), Reason::NoMergeBase));
        }
    }
    let bases = merge_bases(root, head.id, target_commit)?;
    let bases = match bases.len() {
        0 if clone.is_shallow() => Err(Reason::ShallowHistory),
        0 => Err(Reason::NoMergeBase),
        count if count > most => Err(Reason::TooManyBases),
        _ if clone.hides_a_base(root, [head.id, target_commit], &bases)? => {
            Err(Reason::ShallowHistory)
        }
        _ => Ok(bases),
    };
    let branch = (bases.is_ok() && target_commit != head.id).then_some((target_commit, head.id));
    Ok(Goal {
        head: Some(head.id),
        bases,
        branch,
    })
}

/// The commit of a branch: the one of `origin` counts before the local one.
fn branch(objects: &mut Objects, name: &str) -> Result<Option<Tip>, HarnessError> {
    let of_origin = objects.commit(&format!("refs/remotes/origin/{name}"))?;
    match of_origin {
        Some(tip) => Ok(Some(tip)),
        None => objects.commit(&format!("refs/heads/{name}")),
    }
}

/// The commit of the branch that `verify` compares with, when nobody named one.
fn default_target(
    root: &Path,
    head: &Tip,
    event: Event,
    clone: &GitFolder,
    objects: &mut Objects,
) -> Result<Option<ObjectId>, HarnessError> {
    let id = |tip: Option<Tip>| tip.map(|tip| tip.id);
    if let Event::Request(name) = event {
        return match name {
            Some(name) => branch(objects, &name).map(id),
            None => Ok(None),
        };
    }
    if let Some(tip) = objects.commit("refs/remotes/origin/HEAD")? {
        return Ok(Some(tip.id));
    }
    // `origin/HEAD` can name a branch that is gone. Its name still counts, also for the local
    // branch. Asking for the name costs a start of Git, so it is asked only where a name is.
    if clone.names_default()
        && let Some(name) = git::origin_head(root)?
    {
        return branch(objects, &name).map(id);
    }
    if let Event::Other(name) = event {
        return match name {
            Some(name) => branch(objects, &name).map(id),
            None => Ok(None),
        };
    }
    // The name comes from files that the branch can edit. A branch that names itself, or the
    // commit that is checked out, gets no base.
    let name = configured(root)?;
    let found = branch(objects, &name)?;
    let is_own = found
        .as_ref()
        .is_some_and(|tip| tip.id == head.id || head.parents.get(1) == Some(&tip.id));
    if found.is_none() || is_own || clone.current_branch(root)?.as_deref() == Some(name.as_str()) {
        return Ok(None);
    }
    Ok(id(found))
}

/// The default branch by the files of the project.
fn configured(root: &Path) -> Result<String, HarnessError> {
    if let Some(name) = Project::load(root)?.workspace.default_branch {
        return Ok(name);
    }
    if root.join("harness").join("gates.toml").is_file() {
        return Ok(GatesFile::load(root)?.default_branch);
    }
    Ok("main".to_owned())
}

/// The base of the merge that GitHub made, and the tip of the pull request. The target can have
/// moved on and can even hold the pull request already, so its merge base would be the wrong one.
fn preview_base(
    root: &Path,
    head: &Tip,
    preview: &Preview,
    objects: &mut Objects,
) -> Result<Result<(ObjectId, ObjectId), Reason>, HarnessError> {
    let id = |text: &String| ObjectId::parse(text);
    let named = (id(&preview.merge), id(&preview.base), id(&preview.head));
    let (Some(merge), Some(base), Some(tip)) = named else {
        return Ok(Err(Reason::NoMergeBase));
    };
    if merge != head.id || head.parents != [base, tip] {
        return Ok(Err(Reason::NoMergeBase));
    }
    for parent in [base, tip] {
        if objects.commit(&parent.to_string())?.is_none() {
            return Ok(Err(Reason::ShallowHistory));
        }
    }
    let Some(target) = branch(objects, &preview.branch)? else {
        return Ok(Err(Reason::NoMergeBase));
    };
    let is_on_target = merge_bases(root, base, target.id)? == [base];
    Ok(if is_on_target {
        Ok((base, tip))
    } else {
        Err(Reason::NoMergeBase)
    })
}

/// Every best common commit, sorted. Empty when there is none.
fn merge_bases(root: &Path, one: ObjectId, other: ObjectId) -> Result<Vec<ObjectId>, HarnessError> {
    if one == other {
        return Ok(vec![one]);
    }
    let (one, other) = (one.to_string(), other.to_string());
    let output = Call::start(root, &["merge-base", "--all", &one, &other])?.finish()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let ids: Option<Vec<ObjectId>> = text.lines().map(ObjectId::parse).collect();
    match (output.status.code(), ids) {
        (Some(0), Some(mut ids)) => {
            ids.sort_unstable();
            ids.dedup();
            Ok(ids)
        }
        (Some(1), _) => Ok(Vec::new()),
        _ => {
            let why = String::from_utf8_lossy(&output.stderr);
            Err(fault(&format!("git merge-base failed: {}", why.trim())))
        }
    }
}

/// What the folder of Git tells, most often without a start of Git.
pub(super) struct GitFolder {
    /// The folder of this checkout, and the one that all checkouts share.
    folders: Option<(PathBuf, PathBuf)>,
}

impl GitFolder {
    pub(super) fn of(root: &Path) -> Self {
        Self {
            folders: git::folders(root),
        }
    }

    fn shares(&self, file: &str) -> bool {
        let folder = self.folders.as_ref();
        folder.is_some_and(|(_, shared)| shared.join(file).is_file())
    }

    fn is_shallow(&self) -> bool {
        self.shares("shallow")
    }

    /// Whether a newer common commit can stand behind the cut of a shallow clone: when the
    /// history is cut on the way from one of the two `tips` to `bases`.
    fn hides_a_base(
        &self,
        root: &Path,
        tips: [ObjectId; 2],
        bases: &[ObjectId],
    ) -> Result<bool, HarnessError> {
        let Some((_, shared)) = self.folders.as_ref().filter(|_| self.is_shallow()) else {
            return Ok(false);
        };
        let cuts = std::fs::read_to_string(shared.join("shallow"));
        let cuts = cuts.map_err(|error| fault(&format!("the file `shallow`: {error}")))?;
        let cuts: HashSet<&str> = cuts.lines().collect();
        let names = tips.iter().chain(bases).map(ObjectId::to_string);
        let names: Vec<String> = names.collect();
        let mut words = vec!["rev-list"];
        words.extend(names[..2].iter().map(String::as_str));
        words.push("--not");
        words.extend(names[2..].iter().map(String::as_str));
        let answer = Call::start(root, &words)?.bytes()?;
        let answer = String::from_utf8_lossy(&answer);
        Ok(answer.lines().any(|commit| cuts.contains(commit)))
    }

    /// Whether `other` is a checkout of the same repository, such as a worktree of `workon`.
    pub(super) fn is_same_repository(&self, other: &Self) -> bool {
        let shared = |folder: &Self| folder.folders.as_ref()?.1.canonicalize().ok();
        shared(self).is_some_and(|own| shared(other) == Some(own))
    }

    fn names_default(&self) -> bool {
        self.shares("refs/remotes/origin/HEAD")
    }

    /// As [`git::current_branch`], which is asked only where the file `HEAD` does not tell.
    fn current_branch(&self, root: &Path) -> Result<Option<String>, HarnessError> {
        let read = |(own, _): &(PathBuf, PathBuf)| std::fs::read_to_string(own.join("HEAD")).ok();
        let text = self.folders.as_ref().and_then(read).unwrap_or_default();
        let text = text.trim_end();
        // The table format of refs writes a name that cannot exist.
        let name = text
            .strip_prefix("ref: refs/heads/")
            .filter(|name| *name != ".invalid");
        if let Some(name) = name {
            return Ok(Some(name.to_owned()));
        }
        if ObjectId::parse(text).is_some() && !root.join(".jj").is_dir() {
            return Ok(None);
        }
        git::current_branch(root)
    }
}

#[cfg(test)]
mod tests;
