//! The `Manifest` type.

use std::path::Path;
use std::sync::Arc;

use super::super::manifest::{ManifestEntry, PathName, TargetKind};
use super::{Dependency, ManifestKind};

/// What a package says about itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    /// Its path below the root.
    pub path: Arc<Path>,
    /// Its form.
    pub kind: ManifestKind,
    /// The name of the package. `None` for a workspace without an own package.
    pub name: Option<String>,
    /// Its version.
    pub version: Option<String>,
    /// Its licence, as written.
    pub licence: Option<String>,
    /// What it needs, in the order of the file.
    pub dependencies: Vec<Dependency>,
    /// What only its dependencies need: `// indirect` in `go.mod`. A list that `pip-compile` or uv
    /// wrote stands here as a whole, because it does not tell the two apart.
    pub indirect: Vec<Dependency>,
    /// Names in imports that differ from the name of the package, by position in `dependencies`:
    /// `foo` for `foo = { package = "bar" }`. Sorted.
    pub renamed: Vec<(u32, String)>,
    /// The packages that the `[patch]` of a Cargo workspace takes from a folder for all its members.
    pub patched: Vec<String>,
    /// The files where it starts, as written: `[lib] path`, `main`, the `.` of `exports`.
    pub entries: Vec<ManifestEntry>,
    /// The kinds of targets that Cargo also looks for by their place. `autotests = false` turns
    /// one off.
    pub searched: Vec<TargetKind>,
    /// Paths with a name in `exports` (`./client`) and `imports` (`#client`) of `package.json`.
    pub path_names: Vec<PathName>,
    /// Function names exposed as Python commands and entry points.
    pub handlers: Vec<String>,
    /// Folders from which Python looks for modules, as written.
    pub source_folders: Vec<String>,
    /// What the members of a Cargo workspace take from it: `[workspace.package]` and
    /// `[workspace.dependencies]`.
    pub shared: Option<Box<Manifest>>,
}

impl Manifest {
    /// A manifest that says nothing yet.
    #[must_use]
    pub fn new(path: &Arc<Path>, kind: ManifestKind) -> Self {
        Self {
            path: Arc::clone(path),
            kind,
            name: None,
            version: None,
            licence: None,
            dependencies: Vec::new(),
            indirect: Vec::new(),
            renamed: Vec::new(),
            patched: Vec::new(),
            entries: Vec::new(),
            searched: Vec::new(),
            path_names: Vec::new(),
            handlers: Vec::new(),
            source_folders: Vec::new(),
            shared: None,
        }
    }

    /// The folder where it stands.
    #[must_use]
    pub fn folder(&self) -> &Path {
        self.path.parent().unwrap_or(Path::new(""))
    }

    /// The dependencies, each with its name in an import.
    pub fn imported(&self) -> impl Iterator<Item = (&str, &Dependency)> {
        let mut renamed = self.renamed.iter().peekable();
        (0_u32..).zip(&self.dependencies).map(move |(at, need)| {
            let other = renamed.next_if(|(position, _)| *position == at);
            (other.map_or(need.name.as_str(), |(_, name)| name), need)
        })
    }

    /// Adds a dependency that an import calls `name`.
    pub(in crate::formats) fn add(&mut self, name: &str, need: Dependency) {
        if name != need.name {
            let at = u32::try_from(self.dependencies.len()).unwrap_or(u32::MAX);
            self.renamed.push((at, name.to_owned()));
        }
        self.dependencies.push(need);
    }
}
