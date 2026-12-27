//! The `Places` type of the `evidence` module, in its own file (CODE-13).

use std::path::{Component, Path, PathBuf};

/// Finds the file in the repository that a runner means. A runner names files from its own folder,
/// and Go names no folder at all.
pub(super) struct Places<'a> {
    root: &'a Path,
    folder: &'a Path,
}

impl<'a> Places<'a> {
    pub(super) fn new(root: &'a Path, folder: &'a Path) -> Self {
        Self { root, folder }
    }

    /// `path` from the root of the repository. When no such file is in the folder of the step, it
    /// stays as the runner printed it.
    pub(super) fn find(&self, path: &str) -> PathBuf {
        let own = Path::new(path);
        if own.is_absolute() {
            let real = self.root.canonicalize();
            let inside = own.strip_prefix(self.root).ok();
            let inside = inside.or_else(|| own.strip_prefix(real.as_deref().ok()?).ok());
            return inside.unwrap_or(own).to_path_buf();
        }
        self.existing(own).unwrap_or_else(|| own.to_path_buf())
    }

    fn existing(&self, path: &Path) -> Option<PathBuf> {
        let mut full = self.folder.to_path_buf();
        for part in path.components() {
            // A runner in a folder of the project names the files beside it with `..`.
            if part == Component::ParentDir {
                full.pop();
            } else {
                full.push(part);
            }
        }
        let inside = full.strip_prefix(self.root).ok()?;
        full.is_file().then(|| inside.to_path_buf())
    }

    /// The file `name` of the Go package `package`, such as `example.com/demo/calc`.
    pub(super) fn in_package(&self, name: &str, package: &str) -> PathBuf {
        if name.contains('/') {
            return self.find(name);
        }
        let text = std::fs::read_to_string(self.folder.join("go.mod")).unwrap_or_default();
        let mut lines = text.lines();
        let module = lines.find_map(|line| line.trim().strip_prefix("module "));
        let own = module.and_then(|module| package.strip_prefix(module.trim()));
        let own = own.map(|rest| rest.trim_start_matches('/'));
        // In a workspace of modules only the end of the package can be a folder here.
        let ends = package.match_indices('/').map(|(at, _)| &package[at + 1..]);
        let mut folders = own.into_iter().chain([package]).chain(ends);
        folders
            .find_map(|folder| self.existing(&Path::new(folder).join(name)))
            .unwrap_or_else(|| self.find(name))
    }

    /// True for a file of the project that no tool has put there.
    pub(super) fn is_own(&self, path: &str) -> bool {
        let found = self.find(path);
        let is_installed = found.components().any(|part| {
            let part = part.as_os_str().to_string_lossy();
            matches!(&*part, "site-packages" | "node_modules" | ".venv" | "venv")
        });
        found.is_relative() && !found.starts_with("..") && !is_installed
    }
}
