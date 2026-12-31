//! The files of a run: what Git lists, which class they have and what the change is.
//!
//! The way of a list: [`target`] finds the commits, [`lists`] asks Git for the files, [`disk`]
//! looks at each file once, Git gives the differences, and [`versions`] joins all of it. The
//! second look asks for the list again and compares the looks. The first look comes before the
//! differences: an edit between the two is then in the differences, and a later one changes the
//! look.
//!
//! Starts of Git with one merge base: objects, merge base, files, converted files, commits and
//! differences for the list, one for the old versions, and one or two for the second look. One
//! more in a shallow clone, and before each question for differences when a file is converted.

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
pub(crate) use class::of_path as class_of_path;
pub(crate) use event::{PULL_REQUEST_EVENTS, event_file};

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use self::bases::Bases;
use self::call::Call;
use self::class::Mark;
use self::event::Vars;
use self::lists::{Difference, FileList, Listed, Word};
use self::objects::Objects;
use self::target::{GitFolder, Goal};
use self::versions::{Head, Joined};
use super::answer::{Gap, Reason};
use super::facts::{
    ByteOrigin, Change, FileId, FileLook, ObjectId, SideSet, SourceFile, SourceLanguage, SourceSet,
};
use super::{Limits, Unread};
use crate::config::project::Project;
use crate::exit::HarnessError;
use crate::git::{self, Commit, partial};

/// Read one plain file under the same change and size checks as a source file.
pub(crate) fn read_plain(path: &Path) -> Result<Vec<u8>, Reason> {
    let mut bytes = Vec::new();
    let before = disk::look(path);
    if before == FileLook::Absent {
        return Err(Reason::Unreadable);
    }
    disk::read(&path.to_owned(), before, &mut bytes)?;
    Ok(bytes)
}

/// Lists all files at `root` and the old versions of the changed ones. `target` is the branch or
/// commit that the change goes to; without one it is found as `verify` finds it.
///
/// A repository without a base, with too many or with no Git is no error: `Change::bases` says so.
/// Another repository inside this one is a gap: its files are not listed. A submodule that the change
/// left alone stands in `SourceSet::modules`. A file of Git LFS that has the right size and is too
/// large to compare is a gap too.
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
        still,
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
        let looks = looks(root, &list, limits.threads);
        let heads = heads(root, list, &looks, limits.threads);
        Listing {
            joined: versions::only_heads(root, heads),
            modules: Vec::new(),
            still: Vec::new(),
            change,
        }
    };
    disk::settle(joined.files.iter().map(|file| file.look));
    let modules = modules.iter().map(|path| (path, Reason::PartUnread));
    let unsure = joined.unsure.iter().map(|path| (path, Reason::TooLarge));
    let gaps = modules
        .chain(unsure)
        .map(|(path, reason)| Gap::file(path, reason));
    Ok(SourceSet {
        root: root.to_path_buf(),
        files: joined.files,
        gaps: gaps.collect(),
        modules: still
            .iter()
            .map(|path| Gap::file(path, Reason::PartUnread))
            .collect(),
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
    let (list, others) = if has_git(root)? {
        let list = lists::files(&Call::start(root, lists::FILES)?.bytes()?)?;
        let others = others(root, &list);
        (list.files, others)
    } else {
        (walked(root)?, Vec::new())
    };
    let threads = Limits::gate().threads;
    let known: HashSet<&Path> = heads.iter().map(|(_, file)| &*file.path).collect();
    let is_new = |listed: &Listed| !known.contains(&*listed.path);
    let new: Vec<Listed> = list.into_iter().filter(is_new).collect();
    let new_looks = looks(root, &new, threads);
    // Git still lists a file that somebody deleted. It was not there before either.
    let new = new
        .iter()
        .zip(new_looks)
        .filter(|(_, look)| *look != FileLook::Absent);
    let new = new.map(|(listed, _)| &listed.path);
    let others_before = set.gaps.iter().chain(&set.modules);
    let is_known = |path: &&Arc<Path>| others_before.clone().any(|gap| gap.path == **path);
    let new = new.chain(others.iter().filter(|path| !is_known(path)));
    let gap = |path: &Arc<Path>| Gap::file(path, Reason::ChangedMeanwhile);

    let paths = heads.iter().map(|(_, file)| &*file.path);
    let linked = disk::linked_folders(root, paths, threads);
    let now = disk::each(&heads, threads, |(_, file)| {
        disk::look_below(root, &file.path, &linked)
    });
    let differs = heads.iter().zip(now);
    let differs = differs.filter(|((_, file), look)| file.look != *look);
    let differs: Vec<FileId> = differs.map(|((id, _), _)| *id).collect();
    let edited = without_equal(set, differs)?;
    let file = |id: FileId| set.file(id).map(|file| (id, gap(&file.path)));
    Ok(Unread {
        files: edited.into_iter().filter_map(file).collect(),
        list: new.map(gap).collect(),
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
    let filters = Filters::of(heads_of(set).map(|(_, file)| file.hidden));
    let words = difference_words("--no-renames", base);
    let call = differences_with(&set.root, &words, filters)?;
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
    let listed = paths.into_iter().map(|path| Listed::untracked(path.into()));
    Ok(listed.collect())
}

/// A look at each file.
fn looks(root: &Path, list: &[Listed], threads: usize) -> Vec<FileLook> {
    let paths = list.iter().map(|listed| &*listed.path);
    let linked = disk::linked_folders(root, paths, threads);
    disk::each(list, threads, |listed| {
        disk::look_below(root, &listed.path, &linked)
    })
}

/// The files with their first look and their marks. One that Git lists and that is gone is left
/// out, but for one that Git hides: there nobody knows whether it was deleted.
fn heads(root: &Path, list: Vec<Listed>, looks: &[FileLook], threads: usize) -> Vec<Head> {
    let both: Vec<(&Listed, &FileLook)> = list.iter().zip(looks).collect();
    let marks = disk::each(&both, threads, |(listed, look)| {
        let is_code = SourceLanguage::of(&listed.path).is_some();
        if is_code && matches!(look, FileLook::There(stamp) if stamp.is_regular) {
            class::mark_of(&disk::start(&root.join(&listed.path)))
        } else {
            Mark::None
        }
    });
    let heads = list.into_iter().zip(looks).zip(marks);
    let heads = heads.map(|((listed, &look), mark)| Head { listed, look, mark });
    heads
        .filter(|head| head.look != FileLook::Absent || head.listed.word == Word::Hidden)
        .collect()
}

/// All that a list needs from one place.
#[derive(Debug)]
struct Listing {
    joined: Joined,
    /// The other repositories inside this one that can hold something new.
    modules: Vec<Arc<Path>>,
    /// Those that are the same at each base.
    still: Vec<Arc<Path>>,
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
    let converted = Call::start(root, lists::CONVERTED)?;
    let commits = commits(root, &goal)?;
    let mut list = lists::files(&files.bytes()?)?;
    lists::mark_converted(&mut list.files, &converted.bytes()?)?;
    let modules = others(root, &list);
    let looks = looks(root, &list.files, limits.threads);
    #[cfg(test)]
    tests::between_look_and_differences();
    let words = list.files.iter().map(|file| file.word);
    let filters = Filters::of(words.map(|word| word == Word::Converted));
    let started = Differences::start(root, &goal, filters)?;
    let heads = heads(root, list.files, &looks, limits.threads);
    let mut still: HashSet<Arc<Path>> = list.modules.into_iter().collect();
    still.retain(|path| !list.hidden_modules.contains(path));
    let (bases, joined) = match started.finish(root, &mut still)? {
        Ok(differences) => {
            let joined = versions::join(root, heads, &differences, &mut objects)?;
            let bases = goal
                .bases
                .map(|bases| bases.iter().map(ObjectId::to_string).collect());
            (bases, joined)
        }
        Err(why) => {
            still.clear();
            (Err(why), versions::only_heads(root, heads))
        }
    };
    let (still, modules) = modules.into_iter().partition(|path| still.contains(path));
    let change = Change {
        head: goal.head.map(|head| head.to_string()),
        bases,
        files: Vec::new(),
        commits,
    };
    Ok(Listing {
        joined,
        modules,
        still,
        change,
    })
}

/// The other repositories inside this one. A worktree of this repository is none: its files are
/// those of another task.
fn others(root: &Path, list: &FileList) -> Vec<Arc<Path>> {
    let own = GitFolder::of(root);
    let is_other =
        |path: &&Arc<Path>| !own.is_same_repository(&GitFolder::of(&root.join(&***path)));
    let nested = list.nested.iter().filter(is_other);
    list.modules.iter().chain(nested).cloned().collect()
}

/// The commits of the branch, newest first.
fn commits(root: &Path, goal: &Goal) -> Result<Vec<Commit>, HarnessError> {
    let Some((from, to)) = goal.branch else {
        return Ok(Vec::new());
    };
    let mut commits = git::commits_to(root, &from.to_string(), &to.to_string())?;
    git::find_updates(root, &from.to_string(), &mut commits)?;
    commits.reverse();
    Ok(commits)
}

fn difference_words<'a>(renames: &'a str, base: &'a str) -> Vec<&'a str> {
    [lists::CHANGES, &[renames, base, "--"]].concat()
}

/// Whether a file of the list can have a filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Filters {
    Absent,
    Present,
}

impl Filters {
    fn of(mut converted: impl Iterator<Item = bool>) -> Self {
        if converted.any(|is_converted| is_converted) {
            Self::Present
        } else {
            Self::Absent
        }
    }
}

/// Asks for differences. Filters are turned off first, which costs one more start of Git.
fn differences_with(root: &Path, words: &[&str], filters: Filters) -> Result<Call, HarnessError> {
    let git = match filters {
        Filters::Absent => partial::offline(root),
        Filters::Present => partial::unfiltered(root)?,
    };
    Call::start_with(git, words)
}

/// The differences to each base, each from its own Git.
#[derive(Debug)]
struct Differences {
    filters: Filters,
    running: Result<Vec<(String, Call)>, Reason>,
}

impl Differences {
    fn start(root: &Path, goal: &Goal, filters: Filters) -> Result<Self, HarnessError> {
        let running = match &goal.bases {
            Err(why) => Err(*why),
            Ok(bases) => {
                let start = |base: &ObjectId| {
                    let base = base.to_string();
                    let words = difference_words("-M", &base);
                    let call = differences_with(root, &words, filters)?;
                    Ok((base, call))
                };
                Ok(bases
                    .iter()
                    .map(start)
                    .collect::<Result<_, HarnessError>>()?)
            }
        };
        Ok(Self { filters, running })
    }

    /// The answers. A partial clone can lack the old texts that show a rename with edits. There
    /// only a rename of equal text is found, and without the old folders there is no base. The
    /// submodules that differ from a base leave `still`.
    fn finish(
        self,
        root: &Path,
        still: &mut HashSet<Arc<Path>>,
    ) -> Result<Result<Vec<Vec<Difference>>, Reason>, HarnessError> {
        let running = match self.running {
            Ok(running) => running,
            Err(why) => return Ok(Err(why)),
        };
        let mut all = Vec::with_capacity(running.len());
        for (base, call) in running {
            let answer = match call.bytes() {
                Ok(answer) => answer,
                Err(error) if !partial::is_partial(root).unwrap_or(false) => return Err(error),
                Err(_) => {
                    let words = difference_words("-M100%", &base);
                    let again = differences_with(root, &words, self.filters)?.finish()?;
                    if !again.status.success() {
                        return Ok(Err(Reason::PartialClone));
                    }
                    again.stdout
                }
            };
            all.push(lists::changes(&answer)?);
            if !still.is_empty() {
                for module in lists::changed_modules(&answer)? {
                    still.remove(&module);
                }
            }
        }
        Ok(Ok(all))
    }
}

#[cfg(test)]
mod tests;
