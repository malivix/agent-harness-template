//! The files of a run: what Git lists, which class they have and what the change is.
//!
//! The way of a list: [`target`] finds the commits, [`lists`] asks Git for the files and the
//! differences, [`disk`] looks at each file once, and [`versions`] joins all of it. The second
//! look asks for the list again and compares the looks.
//!
//! Starts of Git with one merge base: objects, merge base, files, differences and commits for the
//! list, one for the old versions, and one or two for the second look.

mod bases;
mod call;
mod checkout;
mod class;
mod disk;
mod event;
mod lines;
mod lists;
mod objects;
mod target;
mod versions;

pub use checkout::Checkout;

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use self::bases::Bases;
use self::call::Call;
use self::class::Mark;
use self::event::Vars;
use self::lists::{Difference, FileList, Listed};
use self::objects::Objects;
use self::target::Goal;
use self::versions::{Head, Joined};
use super::answer::{Gap, Reason};
use super::facts::{
    ByteOrigin, Change, FileId, FileLook, ObjectId, SideSet, SourceFile, SourceLanguage, SourceSet,
};
use super::{Limits, Unread};
use crate::config::project::Project;
use crate::exit::HarnessError;
use crate::git::{self, Commit, partial};

/// Lists all files at `root` and the old versions of the changed ones. `target` is the branch or
/// commit that the change goes to; without one it is found as `verify` finds it.
///
/// A repository without a base, with too many or with no Git is no error: `Change::bases` says so.
/// A repository that Git tracks inside this one is a gap: its files are not listed.
///
/// # Errors
///
/// When `root` cannot be read, or Git fails in a way that leaves no list.
pub fn sources(
    root: &Path,
    target: Option<&str>,
    limits: &Limits,
) -> Result<SourceSet, HarnessError> {
    sources_with(root, target, limits, &|name| std::env::var(name).ok())
}

/// [`sources`] with the variables of a CI run.
fn sources_with(
    root: &Path,
    target: Option<&str>,
    limits: &Limits,
    vars: Vars<'_>,
) -> Result<SourceSet, HarnessError> {
    let Listing {
        joined,
        modules,
        change,
    } = if has_git(root)? {
        from_git(root, target, limits, vars)?
    } else {
        let list = walked(root)?;
        let change = Change {
            head: None,
            bases: Err(Reason::NoMergeBase),
            files: Vec::new(),
            commits: Vec::new(),
        };
        let heads = first_look(root, list, limits.threads);
        Listing {
            joined: versions::only_heads(root, heads),
            modules: Vec::new(),
            change,
        }
    };
    disk::settle(joined.files.iter().map(|file| file.look));
    let gaps = modules
        .iter()
        .map(|path| Gap::file(path, Reason::PartUnread));
    Ok(SourceSet {
        root: root.to_path_buf(),
        files: joined.files,
        gaps: gaps.collect(),
        change: Change {
            files: joined.changed,
            ..change
        },
    })
}

/// The second look, after the last byte was read: what differs from `set` by now. A
/// file that is new stands in `Unread::list`.
///
/// # Errors
///
/// As [`sources`], and for a set that [`sources`] did not make: nobody knows how its files looked.
pub fn changed_since(set: &SourceSet) -> Result<Unread, HarnessError> {
    let root = &set.root;
    let heads: Vec<(FileId, &SourceFile)> = heads_of(set).collect();
    if heads.iter().any(|(_, file)| file.look == FileLook::Unknown) {
        return Err(call::fault(
            "the second look needs the list of the first one",
        ));
    }
    let list = if has_git(root)? {
        lists::files(&Call::start(root, lists::FILES)?.bytes()?)?.files
    } else {
        walked(root)?
    };
    let threads = Limits::gate().threads;
    let known: HashSet<&Path> = heads.iter().map(|(_, file)| &*file.path).collect();
    let is_new = |listed: &Listed| !known.contains(&*listed.path);
    let new: Vec<Listed> = list.into_iter().filter(is_new).collect();
    let new_looks = disk::each(&new, threads, |listed| disk::look(&root.join(&listed.path)));
    // Git still lists a file that somebody deleted. It was not there before either.
    let new = new
        .iter()
        .zip(new_looks)
        .filter(|(_, look)| *look != FileLook::Absent);
    let gap = |path: &Arc<Path>| Gap::file(path, Reason::ChangedMeanwhile);

    let now = disk::each(&heads, threads, |(_, file)| {
        disk::look(&root.join(&file.path))
    });
    let differs = heads.iter().zip(now);
    let differs = differs.filter(|((_, file), look)| file.look != *look);
    let differs: Vec<FileId> = differs.map(|((id, _), _)| *id).collect();
    let edited = without_equal(set, differs)?;
    let file = |id: FileId| set.file(id).map(|file| (id, gap(&file.path)));
    Ok(Unread {
        files: edited.into_iter().filter_map(file).collect(),
        list: new.map(|(listed, _)| gap(&listed.path)).collect(),
    })
}

fn heads_of(set: &SourceSet) -> impl Iterator<Item = (FileId, &SourceFile)> {
    set.numbered()
        .filter(|(_, file)| file.origin == ByteOrigin::Disk)
}

/// Takes out the files that somebody touched or wrote again with the same text. Git knows that
/// for a file that was equal to the first base; for every other one the doubt stays.
fn without_equal(set: &SourceSet, differs: Vec<FileId>) -> Result<Vec<FileId>, HarnessError> {
    let was_equal = |id: &FileId| {
        let file = set.file(*id);
        file.is_some_and(|file| !file.hidden && file.side.has(SideSet::base(0)))
    };
    let base = set
        .change
        .bases
        .as_ref()
        .ok()
        .and_then(|bases| bases.first());
    let Some(base) = base.filter(|_| differs.iter().any(was_equal)) else {
        return Ok(differs);
    };
    let call = Call::start(&set.root, &difference_words("--no-renames", base))?;
    let changed = lists::changes(&call.bytes()?)?;
    let changed: HashSet<&Path> = changed.iter().map(|one| &*one.path).collect();
    let is_edited = |id: &FileId| {
        !was_equal(id)
            || set
                .file(*id)
                .is_none_or(|file| changed.contains(&*file.path))
    };
    Ok(differs.into_iter().filter(is_edited).collect())
}

/// Whether Git keeps the files at `root`, as [`vcs::is_git`](crate::vcs::is_git) says.
fn has_git(root: &Path) -> Result<bool, HarnessError> {
    // Without reading the settings where `.git` stands: `verify` refuses any other answer there.
    Ok(root.join(".git").exists() || crate::vcs::is_git(root, &Project::load(root)?))
}

/// The files without Git, by the walker of the runner. It leaves out links.
fn walked(root: &Path) -> Result<Vec<Listed>, HarnessError> {
    let paths = crate::walk::files(root, &["**"])?;
    let listed = paths.into_iter().map(|path| Listed {
        path: Arc::from(path),
        id: None,
        hidden: false,
        link: false,
    });
    Ok(listed.collect())
}

/// The first look at each file. One that Git lists and that is gone is left out, but for one that
/// Git hides: there nobody knows whether it was deleted.
fn first_look(root: &Path, list: Vec<Listed>, threads: usize) -> Vec<Head> {
    let looks = disk::each(&list, threads, |listed| {
        let path = root.join(&listed.path);
        let look = disk::look(&path);
        let is_code = SourceLanguage::of(&listed.path).is_some();
        let is_read = is_code && matches!(look, FileLook::There(stamp) if stamp.is_regular);
        let mark = if is_read {
            class::mark_of(&disk::start(&path))
        } else {
            Mark::None
        };
        (look, mark)
    });
    let heads = list
        .into_iter()
        .zip(looks)
        .map(|(listed, (look, mark))| Head { listed, look, mark });
    heads
        .filter(|head| head.look != FileLook::Absent || head.listed.hidden)
        .collect()
}

/// All that a list needs from one place.
#[derive(Debug)]
struct Listing {
    joined: Joined,
    /// The repositories inside this one that Git tracks.
    modules: Vec<Arc<Path>>,
    /// Without the changed files: `joined` has them.
    change: Change,
}

/// The files and the change of a repository.
fn from_git(
    root: &Path,
    target: Option<&str>,
    limits: &Limits,
    vars: Vars<'_>,
) -> Result<Listing, HarnessError> {
    let mut objects = Objects::open(root)?;
    let most = limits.bases.min(4);
    let goal = target::find(root, target, most, vars, &mut objects)?;
    // They work side by side; each answer is taken when it is needed.
    let files = Call::start(root, lists::FILES)?;
    let started = Differences::start(root, &goal)?;
    let commits = commits(root, &goal)?;
    let FileList { files, modules } = lists::files(&files.bytes()?)?;
    let heads = first_look(root, files, limits.threads);
    let (bases, joined) = match started.finish(root)? {
        Ok(differences) => {
            let joined = versions::join(root, heads, &differences, &mut objects)?;
            let bases = goal
                .bases
                .map(|bases| bases.iter().map(ObjectId::to_string).collect());
            (bases, joined)
        }
        Err(why) => (Err(why), versions::only_heads(root, heads)),
    };
    let change = Change {
        head: goal.head.map(|head| head.to_string()),
        bases,
        files: Vec::new(),
        commits,
    };
    Ok(Listing {
        joined,
        modules,
        change,
    })
}

/// The commits of the branch, newest first.
fn commits(root: &Path, goal: &Goal) -> Result<Vec<Commit>, HarnessError> {
    let Some((from, to)) = goal.branch else {
        return Ok(Vec::new());
    };
    let mut commits = git::commits_to(root, &from.to_string(), &to.to_string())?;
    commits.reverse();
    Ok(commits)
}

fn difference_words<'a>(renames: &'a str, base: &'a str) -> Vec<&'a str> {
    [lists::CHANGES, &[renames, base, "--"]].concat()
}

/// The differences to each base, each from its own Git.
#[derive(Debug)]
struct Differences {
    running: Result<Vec<(String, Call)>, Reason>,
}

impl Differences {
    fn start(root: &Path, goal: &Goal) -> Result<Self, HarnessError> {
        let running = match &goal.bases {
            Err(why) => Err(*why),
            Ok(bases) => {
                let start = |base: &ObjectId| {
                    let base = base.to_string();
                    let call = Call::start(root, &difference_words("-M", &base))?;
                    Ok((base, call))
                };
                Ok(bases
                    .iter()
                    .map(start)
                    .collect::<Result<_, HarnessError>>()?)
            }
        };
        Ok(Self { running })
    }

    /// The answers. A partial clone can lack the old texts that show a rename with edits. There
    /// only a rename of equal text is found, and without the old folders there is no base.
    fn finish(self, root: &Path) -> Result<Result<Vec<Vec<Difference>>, Reason>, HarnessError> {
        let running = match self.running {
            Ok(running) => running,
            Err(why) => return Ok(Err(why)),
        };
        let mut all = Vec::with_capacity(running.len());
        for (base, call) in running {
            let answer = match call.bytes() {
                Ok(answer) => answer,
                Err(error) if !partial::is_partial(root)? => return Err(error),
                Err(_) => {
                    let words = difference_words("-M100%", &base);
                    let again = Call::start(root, &words)?.finish()?;
                    if !again.status.success() {
                        return Ok(Err(Reason::PartialClone));
                    }
                    again.stdout
                }
            };
            all.push(lists::changes(&answer)?);
        }
        Ok(Ok(all))
    }
}

#[cfg(test)]
mod tests;
