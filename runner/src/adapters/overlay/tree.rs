//! The `Tree` type.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::suite::has_rust_tests;
use crate::engine::answer::Reason;
use crate::engine::facts::{ChangeStatus, PathClass, SourceLanguage, SourceSet};
use crate::git::{self, partial};

/// A side of the change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    Base,
    Head,
}

/// A file that differs between the sides.
#[derive(Clone, Debug)]
pub(super) struct Differing {
    pub(super) path: PathBuf,
    /// It belongs to the tests and not to the code.
    pub(super) is_test: bool,
    /// What it is. `None` for one that the engine does not know.
    pub(super) class: Option<PathClass>,
    /// The sides that have it.
    pub(super) at: Vec<Side>,
    /// The sides on which it has tests.
    pub(super) tests_at: Vec<Side>,
    /// The tests inside of a file with code, when they differ.
    pub(super) inside: Option<Inside>,
}

/// A file of Rust that ends with its tests, at the base and at the head.
#[derive(Clone, Debug)]
pub(super) struct Inside {
    code: [String; 2],
    tests: [String; 2],
}

/// Where the tests at the end of a file of Rust start. `None` when they are not all at the end.
fn tests_of(text: &str) -> Option<usize> {
    let start = text.find("\n#[cfg(test)]\nmod ")? + 1;
    let block = &text[start..];
    let (name, body) = block["#[cfg(test)]\n".len()..].split_once('\n')?;
    let end = body.find("\n}")? + "\n}".len();
    (name.ends_with('{') && body[end..].trim().is_empty()).then_some(start)
}

/// A copy of the project whose code and tests can come from different sides.
///
/// The files of the merge base come from Git through an index of our own. So Git registers no
/// checkout, and the project, its index and its Git folder stay as they are.
#[derive(Debug)]
pub(super) struct Tree {
    /// Where the copy stands.
    pub(super) folder: PathBuf,
    pub(super) files: Vec<Differing>,
    /// The change has tests that nobody can part from the code, or data for tests: nobody knows
    /// which tests read that.
    pub(super) is_mixed: bool,
    root: PathBuf,
    git: PathBuf,
    index: PathBuf,
    /// The tree without a file. It names no attributes.
    empty: &'static str,
    /// The sides of the code and of the tests. `None` after a switch that failed half way.
    now: Option<[Side; 2]>,
}

impl Tree {
    /// Puts the merge base of `set` into `room`.
    pub(super) fn new(set: &SourceSet, room: &Path) -> Result<Self, Reason> {
        let bases = set.change.bases.as_ref().map_err(|reason| *reason)?;
        let [base] = bases.as_slice() else {
            return Err(Reason::TooManyBases);
        };
        let folder = room.join("tree");
        std::fs::create_dir(&folder).map_err(|_error| Reason::ToolFailed)?;
        let git = git::own_dir(&set.root).map_err(|_error| Reason::Unreadable)?;
        let mut tree = Self {
            // Git answers with a path from the root.
            git: set.root.join(git),
            root: set.root.clone(),
            files: differing(set),
            index: room.join("index"),
            empty: git::empty_tree(&set.root).map_err(|_error| Reason::Unreadable)?,
            folder,
            is_mixed: false,
            now: Some([Side::Base; 2]),
        };
        // The root of the project can be a folder of the repository.
        let mut prefix = partial::offline(&set.root);
        let prefix = text_of(prefix.args(["rev-parse", "--show-prefix"]))?;
        let from = format!("{base}:{}", prefix.trim_end().trim_end_matches('/'));
        let missing = |reason| match partial::is_partial(&set.root) {
            Ok(true) => Reason::PartialClone,
            Ok(false) | Err(_) => reason,
        };
        text_of(tree.git().args(["read-tree", &from])).map_err(missing)?;
        let all = ["checkout-index", "--all", "--force", "--quiet"];
        text_of(tree.git().args(all)).map_err(missing)?;
        let is_data = |file: &Differing| file.is_test && SourceLanguage::of(&file.path).is_none();
        tree.is_mixed = tree.files.iter().any(is_data);
        for at in 0..tree.files.len() {
            tree.look_inside(at)?;
        }
        Ok(tree)
    }

    /// Finds out whether the change alters tests that stand in a file with code.
    fn look_inside(&mut self, at: usize) -> Result<(), Reason> {
        let Some(file) = self.files.get_mut(at) else {
            return Ok(());
        };
        let is_rust = file.path.extension().is_some_and(|ending| ending == "rs");
        if file.is_test || !is_rust {
            return Ok(());
        }
        let is_link = |place: PathBuf| place.is_symlink();
        if is_link(self.folder.join(&file.path)) || is_link(self.root.join(&file.path)) {
            self.is_mixed = true;
            return Ok(());
        }
        let read = |top: &Path, side: Side| {
            if !file.at.contains(&side) {
                return Ok(String::new());
            }
            std::fs::read_to_string(top.join(&file.path)).map_err(|_error| Reason::Unreadable)
        };
        let old = read(&self.folder, Side::Base)?;
        let new = read(&self.root, Side::Head)?;
        let parts = |text: &str| {
            let (code, tests) = text.split_at(tests_of(text).unwrap_or(text.len()));
            (code.to_owned(), tests.to_owned())
        };
        let ((old_code, old), (new_code, new)) = (parts(&old), parts(&new));
        self.is_mixed |= has_rust_tests(&old_code) || has_rust_tests(&new_code);
        if old != new && file.at.len() == 2 {
            file.tests_at = [(Side::Base, &old), (Side::Head, &new)]
                .into_iter()
                .filter(|(_, text)| !text.is_empty())
                .map(|(side, _)| side)
                .collect();
            file.inside = Some(Inside {
                code: [old_code, new_code],
                tests: [old, new],
            });
        }
        Ok(())
    }

    /// Git for this copy.
    fn git(&self) -> Command {
        let mut command = partial::offline(&self.root);
        command
            // A filter would start a program or fetch a file.
            .arg(format!("--attr-source={}", self.empty))
            .args(["-c", "core.autocrlf=false", "-c", "core.symlinks=true"])
            .current_dir(&self.folder)
            .env("GIT_DIR", &self.git)
            .env("GIT_WORK_TREE", &self.folder)
            .env("GIT_INDEX_FILE", &self.index);
        command
    }

    /// Takes the code and the tests from these sides.
    pub(super) fn switch(&mut self, code: Side, tests: Side) -> Result<(), Reason> {
        let Some([old_code, old_tests]) = self.now.take() else {
            return Err(Reason::ToolFailed);
        };
        let mut old = Vec::new();
        for file in &self.files {
            if let Some(inside) = &file.inside {
                let text = side(&inside.code, code).to_owned() + side(&inside.tests, tests);
                let place = self.place(&file.path)?;
                std::fs::write(place, text).map_err(|_error| Reason::ToolFailed)?;
                continue;
            }
            let (from, to) = if file.is_test {
                (old_tests, tests)
            } else {
                (old_code, code)
            };
            if from == to {
                continue;
            }
            let place = self.place(&file.path)?;
            match to {
                Side::Base if file.at.contains(&to) => old.push(&file.path),
                Side::Head if file.at.contains(&to) => copy(&self.root.join(&file.path), &place)?,
                Side::Base | Side::Head => remove(&place)?,
            }
        }
        self.restore(&old)?;
        self.now = Some([code, tests]);
        Ok(())
    }

    /// Where a file stands in the copy. One side can have a link where the other has a folder, and what
    /// is written behind a link lands outside of the copy.
    fn place(&self, path: &Path) -> Result<PathBuf, Reason> {
        let above = path.ancestors().skip(1);
        if above
            .into_iter()
            .any(|own| self.folder.join(own).is_symlink())
        {
            return Err(Reason::UnknownForm);
        }
        Ok(self.folder.join(path))
    }

    /// Writes files of the base again.
    fn restore(&self, paths: &[&PathBuf]) -> Result<(), Reason> {
        if paths.is_empty() {
            return Ok(());
        }
        let failed = |_error: std::io::Error| Reason::ToolFailed;
        // Git keeps the time of a file that it does not write, so the build tools would miss it.
        for path in paths {
            remove(&self.place(path)?)?;
        }
        let mut git = self.git();
        git.args(["checkout-index", "--force", "--quiet", "-z", "--stdin"]);
        let mut git = crate::launch::spawn(
            git.stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null()),
        )
        .map_err(failed)?;
        let mut names = Vec::new();
        for path in paths {
            names.extend_from_slice(path.as_os_str().as_encoded_bytes());
            names.push(0);
        }
        let sent = git.stdin.take().map(|mut input| input.write_all(&names));
        let is_done = git.wait().map_err(failed)?.success();
        match sent {
            Some(Ok(())) if is_done => Ok(()),
            _ => Err(Reason::ToolFailed),
        }
    }
}

fn side([base, head]: &[String; 2], side: Side) -> &str {
    match side {
        Side::Base => base,
        Side::Head => head,
    }
}

fn text_of(git: &mut Command) -> Result<String, Reason> {
    let output = crate::launch::output(git).map_err(|_error| Reason::ToolFailed)?;
    if !output.status.success() {
        return Err(Reason::ToolFailed);
    }
    String::from_utf8(output.stdout).map_err(|_error| Reason::NotText)
}

fn differing(set: &SourceSet) -> Vec<Differing> {
    let differing = |path: &Path, at: Vec<Side>| {
        let first = set.files.partition_point(|file| &*file.path < path);
        let own = set.files.get(first).filter(|file| &*file.path == path);
        let class = own.map(|file| file.class);
        let is_test = class == Some(PathClass::Test);
        Differing {
            path: path.to_path_buf(),
            is_test,
            tests_at: if is_test { Vec::clone(&at) } else { Vec::new() },
            class,
            at,
            inside: None,
        }
    };
    let mut files = Vec::new();
    for file in &set.change.files {
        let is_moved = file.old_path.is_some() && file.status != ChangeStatus::Copied;
        if let Some(old) = file.old_path.as_deref().filter(|_| is_moved) {
            files.push(differing(old, vec![Side::Base]));
        }
        let is_new = file.old_path.is_some() || file.status == ChangeStatus::Added;
        let mut at = Vec::new();
        at.extend((!is_new).then_some(Side::Base));
        at.extend((file.status != ChangeStatus::Deleted).then_some(Side::Head));
        files.push(differing(&file.path, at));
    }
    files
}

/// Copies a file as a new one, so that its time is that of now. A link stays a link.
fn copy(from: &Path, to: &Path) -> Result<(), Reason> {
    let failed = |_error: std::io::Error| Reason::Unreadable;
    remove(to)?;
    let above = to.parent().ok_or(Reason::ToolFailed)?;
    std::fs::create_dir_all(above).map_err(failed)?;
    let meta = from.symlink_metadata().map_err(failed)?;
    #[cfg(unix)]
    if meta.is_symlink() {
        let target = std::fs::read_link(from).map_err(failed)?;
        return std::os::unix::fs::symlink(target, to).map_err(failed);
    }
    if !meta.is_file() {
        return Err(Reason::Unreadable);
    }
    let text = std::fs::read(from).map_err(failed)?;
    std::fs::write(to, text).map_err(failed)?;
    std::fs::set_permissions(to, meta.permissions()).map_err(failed)
}

fn remove(path: &Path) -> Result<(), Reason> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(Reason::ToolFailed),
        Ok(()) | Err(_) => Ok(()),
    }
}
