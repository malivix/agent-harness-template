//! The `ReportRoot` type.

use std::cell::OnceCell;
use std::path::{Component, Path, PathBuf};

use crate::walk::path_text;

/// Turns the paths of a report into paths below the root of the project.
#[derive(Debug)]
pub(super) struct ReportRoot {
    /// The root, as the project and as the disk name it.
    roots: [PathBuf; 2],
    /// The folders from that of the report up to the root.
    folders: Vec<PathBuf>,
    /// The module of Go around the report: its name and its folder below the root.
    module: OnceCell<Option<(String, PathBuf)>>,
}

impl ReportRoot {
    pub(super) fn new(report: &Path, root: &Path) -> Self {
        let real = |path: &Path| {
            path.canonicalize()
                .unwrap_or_else(|_error| path.to_path_buf())
        };
        let own = real(root);
        let folder = real(
            report
                .parent()
                .filter(|above| *above != Path::new(""))
                .unwrap_or(root),
        );
        let mut folders: Vec<PathBuf> = folder
            .ancestors()
            .take_while(|parent| parent.starts_with(&own))
            .map(Path::to_path_buf)
            .collect();
        if folders.is_empty() {
            folders.push(own.clone());
        }
        Self {
            roots: [own, root.to_path_buf()],
            folders,
            module: OnceCell::new(),
        }
    }

    /// The path below the root, or `None` for a file of something else, such as a dependency.
    ///
    /// A relative path starts at the folder where the tool ran. The report does not name that one,
    /// so it is the folder above the report that has the file. When two have it nobody knows which one
    /// is meant.
    pub(super) fn path_of(&self, written: &str) -> Option<String> {
        let path = Path::new(written);
        if path.is_absolute() {
            let mut roots = self.roots.iter();
            return below(roots.find_map(|root| path.strip_prefix(root).ok())?);
        }
        let folders = self.folders.iter();
        let mut folders = folders.filter(|folder| folder.join(path).is_file());
        let folder = folders.next().filter(|_| folders.next().is_none())?;
        below(&folder.strip_prefix(&self.roots[0]).ok()?.join(path))
    }

    /// The path of a file that Go names by its package.
    pub(super) fn path_in_module(&self, written: &str) -> Option<String> {
        let (name, folder) = self.module.get_or_init(|| self.find_module()).as_ref()?;
        let rest = written.strip_prefix(name.as_str())?.strip_prefix('/')?;
        below(&folder.join(rest))
    }

    fn find_module(&self) -> Option<(String, PathBuf)> {
        self.folders.iter().find_map(|folder| {
            let text = std::fs::read_to_string(folder.join("go.mod")).ok()?;
            let line = text
                .lines()
                .find_map(|line| line.trim().strip_prefix("module "))?;
            let name = line.split("//").next()?.trim().trim_matches('"');
            let folder = folder.strip_prefix(&self.roots[0]).ok()?;
            Some((name.to_owned(), folder.to_path_buf()))
        })
    }
}

/// The path without `.` and `..`, or `None` when it leaves the root.
fn below(path: &Path) -> Option<String> {
    let mut clean = PathBuf::new();
    for part in path.components() {
        match part {
            Component::Normal(name) => clean.push(name),
            Component::CurDir => {}
            Component::ParentDir => {
                if !clean.pop() {
                    return None;
                }
            }
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(path_text(&clean))
}
