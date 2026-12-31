//! A new worktree starts with the build output of the main checkout, where the file system shares
//! the blocks of a copy (clonefile, reflink). Cargo then compiles no dependency again. A real copy
//! would cost gigabytes and time, so elsewhere the worktree starts empty and nothing is said.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use cargo_metadata::MetadataCommand;

use crate::config::gates::GatesFile;
use crate::verify::build_folder::{Checkout, separate};
use crate::verify::plan::Place;
use crate::verify::run_step::{Env, resolve_program, step_env};

/// The names of Cargo's own locks. Each folder of a build profile has one of them.
const LOCKS: [&str; 3] = [".cargo-lock", ".cargo-build-lock", ".cargo-artifact-lock"];

/// A folder of Cargo with the folders of its profiles.
type Built = (PathBuf, Vec<PathBuf>);

/// The build output of a main checkout. While this lives, no build of Cargo changes it.
pub(super) struct BuildOutput {
    root: PathBuf,
    env: Env,
    /// The folder of a step, and its folders of Cargo with the profiles in each.
    found: Vec<(String, Vec<Built>)>,
    _locks: Vec<File>,
}

impl BuildOutput {
    /// Finds and locks what the steps of the main checkout at `root` built. Call it before the
    /// worktree is made: a crate that was built after its files were written there would count as
    /// built from them. `None` while a build runs, and on any fault.
    pub(super) fn lock(root: &Path) -> Option<Self> {
        let gates = GatesFile::load(root).ok()?;
        let root = root.canonicalize().ok()?;
        let parent: Vec<_> = std::env::vars_os().collect();
        let env = step_env(&parent, &root, Place::Local, &BTreeMap::new()).ok()?;
        let steps = [&gates.fast, &gates.full, &gates.scheduled];
        let dirs: BTreeSet<&str> = steps
            .into_iter()
            .flatten()
            .map(|step| step.dir.as_deref().unwrap_or(""))
            .chain([""])
            .collect();
        let mut found = Vec::new();
        let mut held = Vec::new();
        for dir in dirs {
            let folder = root.join(dir);
            // The new worktree has no such link, so Cargo builds in another place there.
            if !folder.join("Cargo.toml").is_file() || folder.join("target").is_symlink() {
                continue;
            }
            let mut used = Vec::new();
            for built in build_folders(&env, &folder, &root, dir)? {
                let profiles = profiles(&built);
                held.extend(locks(&profiles)?);
                used.push((built, profiles));
            }
            found.push((dir.to_owned(), used));
        }
        Some(Self {
            root,
            env,
            found,
            _locks: held,
        })
    }

    /// Clones the folders for the new worktree at `path`. True when it has at least one of them.
    /// A fault leaves a folder out: Cargo then builds all, as before.
    pub(super) fn give(self, path: &Path) -> bool {
        let Ok(path) = path.canonicalize() else {
            return false;
        };
        let mut given = false;
        for (dir, used) in &self.found {
            let trusted = self.root.join(dir);
            let new = build_folders(&self.env, &trusted, &path, dir).unwrap_or_default();
            for ((from, profiles), to) in used.iter().zip(new) {
                given |= take((&self.root, from, profiles), (&path, &to)).is_some();
            }
        }
        given
    }
}

/// The folders of Cargo for the final and the intermediate files of `dir` in `checkout`, as
/// `harness verify` has them there. Cargo runs in the folder `trusted` of the main checkout:
/// a branch can name programs in its own settings.
fn build_folders(env: &Env, trusted: &Path, checkout: &Path, dir: &str) -> Option<Vec<PathBuf>> {
    let at = Checkout {
        root: checkout,
        folder: trusted,
        scratch: &crate::config::project::scratch_of(checkout),
    };
    let env = separate(env.clone(), &[], at);
    let mut command = MetadataCommand::new()
        .cargo_path(resolve_program("cargo", &env))
        .manifest_path(checkout.join(dir).join("Cargo.toml"))
        .no_deps()
        .other_options(vec!["--offline".to_owned()])
        .cargo_command();
    command.current_dir(trusted).env_clear().envs(&env);
    let output = command.stdin(Stdio::null()).output().ok()?;
    let found = MetadataCommand::parse(String::from_utf8(output.stdout).ok()?).ok()?;
    let target = found.target_directory.into_std_path_buf();
    let build = found
        .build_directory
        .map(cargo_metadata::camino::Utf8PathBuf::into_std_path_buf);
    Some(vec![build.unwrap_or_else(|| target.clone()), target])
}

/// Clones the folder `from` with its `profiles` to `to`, for the worktree `path` of `root`.
fn take(
    (root, from, profiles): (&Path, &Path, &[PathBuf]),
    (path, to): (&Path, &Path),
) -> Option<()> {
    let is_folder = std::fs::symlink_metadata(from).is_ok_and(|found| found.is_dir());
    if from == to || !is_folder || std::fs::symlink_metadata(to).is_ok() || !can_clone(from) {
        return None;
    }
    if to.starts_with(path) {
        // A branch can hold a link in place of the folder, and the clone must stay in the
        // worktree. Without an ignore rule the output would be new files of the branch.
        let inside = to.parent()?.canonicalize().ok()?.starts_with(path);
        let name = to.strip_prefix(path).ok()?.display();
        let ignored = crate::git::ignore_rule(root, &format!("{name}/")).ok()?;
        ignored.filter(|_| inside)?;
    }
    if profiles.is_empty() {
        return None;
    }
    let done = clone_all(from, to, profiles);
    if done.is_none() {
        drop(std::fs::remove_dir_all(to));
    }
    done
}

pub(crate) fn entries(folder: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .collect()
}

/// The folders of build profiles: `target/debug`, or `target/<platform>/debug`.
pub(crate) fn profiles(target: &Path) -> Vec<PathBuf> {
    let is_profile = |folder: &PathBuf| {
        LOCKS.iter().any(|name| folder.join(name).is_file())
            && std::fs::symlink_metadata(folder).is_ok_and(|found| found.is_dir())
    };
    let first = entries(target);
    let below = first.iter().flat_map(|folder| entries(folder));
    first
        .iter()
        .cloned()
        .chain(below)
        .filter(is_profile)
        .collect()
}

/// Holds Cargo's own locks, or `None` while a build runs.
fn locks(profiles: &[PathBuf]) -> Option<Vec<File>> {
    let mut held = Vec::new();
    for profile in profiles {
        for name in LOCKS {
            let Ok(file) = File::open(profile.join(name)) else {
                continue;
            };
            match file.try_lock_shared() {
                Ok(()) => held.push(file),
                Err(TryLockError::WouldBlock | TryLockError::Error(_)) => return None,
            }
        }
    }
    Some(held)
}

fn clone_all(from: &Path, to: &Path, profiles: &[PathBuf]) -> Option<()> {
    let files = entries(from).into_iter().filter(|path| path.is_file());
    clone_into(to, files.collect())?;
    for profile in profiles {
        // Incremental output is of the crates in the checkout, which Cargo builds again here.
        let kept = entries(profile)
            .into_iter()
            .filter(|path| path.file_name() != Some(OsStr::new("incremental")));
        clone_into(&to.join(profile.strip_prefix(from).ok()?), kept.collect())?;
    }
    Some(())
}

/// Clones `paths` into the folder `to`, with their times: Cargo compares them.
pub(crate) fn clone_into(to: &Path, paths: Vec<PathBuf>) -> Option<()> {
    std::fs::create_dir_all(to).ok()?;
    if paths.is_empty() {
        return Some(());
    }
    let mut copy = Command::new("/bin/cp");
    if cfg!(target_os = "macos") {
        copy.args(["-c", "-R", "-p"]);
    } else {
        copy.args(["-a", "--reflink=always"]);
    }
    let status = copy
        .args(paths)
        .arg(to)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    status.is_ok_and(|status| status.success()).then_some(())
}

/// False where `cp` would make a real copy. GNU `cp` itself refuses that, and the one of macOS
/// does not, so there the file system must be APFS.
pub(crate) fn can_clone(folder: &Path) -> bool {
    if !cfg!(target_os = "macos") {
        return true;
    }
    let Ok(listed) = Command::new("/sbin/mount").stdin(Stdio::null()).output() else {
        return false;
    };
    is_apfs(&String::from_utf8_lossy(&listed.stdout), folder)
}

/// Reads lines such as `/dev/disk3s1 on /Volumes/A (apfs, local)`: the longest mount point above
/// `folder` counts.
fn is_apfs(mounts: &str, folder: &Path) -> bool {
    let above = mounts.lines().filter_map(|line| {
        let (_, rest) = line.split_once(" on ")?;
        let (point, kind) = rest.rsplit_once(" (")?;
        folder.starts_with(point).then_some((point.len(), kind))
    });
    above
        .max_by_key(|(length, _)| *length)
        .is_some_and(|(_, kind)| kind.starts_with("apfs"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_mount_point_decides() {
        let mounts = "/dev/disk3s1 on / (apfs, sealed, local)\n\
                      //host/share on /Volumes/Far (away) (smbfs, nodev)\n\
                      /dev/disk4s1 on /Volumes/Far (hfs, local)\n";
        assert!(is_apfs(mounts, Path::new("/Users/a/project")));
        assert!(is_apfs(mounts, Path::new("/Volumes/Farther/project")));
        assert!(!is_apfs(mounts, Path::new("/Volumes/Far/project")));
        assert!(!is_apfs(mounts, Path::new("/Volumes/Far (away)/project")));
        assert!(!is_apfs("", Path::new("/a")));
    }
}
