//! Which packs apply where. A pack applies at the root when one of its `detect` files is
//! there. Else a pack with `per_unit = true` applies to each folder (one or two levels down)
//! that holds one, and that folder becomes a unit; a pack with `per_unit = false` applies at the
//! root when any such folder exists. A pack the user named and nothing detects applies at the
//! root. `core` is never detected; the caller adds it last.

use std::path::{Path, PathBuf};

use crate::pack::{self, Pack};

/// A unit folder and the packs on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnitChoice {
    /// The unit name: the folder name, made unique.
    pub name: String,
    /// The folder, relative to the root.
    pub path: String,
    /// The packs on it.
    pub packs: Vec<String>,
}

/// The packs at the root and the units.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    /// The packs applied once at the root, `core` excluded.
    pub root: Vec<String>,
    /// The units.
    pub units: Vec<UnitChoice>,
}

/// True when `pack` is detected at `root` or in a folder one or two levels down.
pub(crate) fn detected_under(pack: &Pack, root: &Path) -> bool {
    pack::detected(pack, root) || candidates(root).iter().any(|dir| pack::detected(pack, dir))
}

/// The folders one and two levels under `root`, sorted, hidden and build folders left out.
pub(crate) fn candidates(root: &Path) -> Vec<PathBuf> {
    let children = |dir: &Path| -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
            .map_or_else(
                |_| Vec::new(),
                |entries| entries.flatten().map(|entry| entry.path()).collect(),
            )
            .into_iter()
            .filter(|path| path.is_dir() && !skipped(path) && !copied(path))
            .collect();
        found.sort();
        found
    };
    let mut out = Vec::new();
    for child in children(root) {
        out.push(child.clone());
        out.extend(children(&child));
    }
    out
}

/// True for a folder of other people's code, which is no unit of the project.
fn copied(path: &Path) -> bool {
    path.file_name().is_some_and(copied_name)
}

/// True for the name of a folder of other people's code.
pub(crate) fn copied_name(name: &std::ffi::OsStr) -> bool {
    name == "vendor" || name == "third_party"
}

/// True for a hidden, build or vendored folder that detection never reads.
pub(crate) fn skipped(path: &Path) -> bool {
    let name = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    name.starts_with('.')
        || name == "target"
        || crate::walk::SKIPPED_NAMES.contains(&name.as_str())
        || crate::walk::SKIPPED.contains(&name.as_str())
}

/// How the packs given to [`choose`] were picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// The user named them: one that nothing detects still applies at the root.
    Named,
    /// Every pack, kept where detected.
    Detect,
}

/// The choice for `packs` in `root`.
#[must_use]
pub fn choose(root: &Path, packs: &[&Pack], asked: Asked) -> Choice {
    choose_with_units(root, packs, asked, &[])
}

/// Keep names of existing units when a new pack adds more folders.
pub(crate) fn choose_with_units(
    root: &Path,
    packs: &[&Pack],
    asked: Asked,
    existing: &[crate::config::project::Unit],
) -> Choice {
    let folders = candidates(root);
    let mut choice = Choice::default();
    for pack in packs {
        let name = pack.meta.name.clone();
        if name == "core" {
            continue;
        }
        let hits: Vec<&PathBuf> = folders
            .iter()
            .filter(|folder| pack::detected(pack, folder))
            .collect();
        if pack::detected(pack, root) {
            choice.root.push(name);
            continue;
        }
        if hits.is_empty() {
            if asked == Asked::Named {
                choice.root.push(name);
            }
            continue;
        }
        add_units(&mut choice, root, &hits, &name, existing);
    }
    choice
}

fn add_units(
    choice: &mut Choice,
    root: &Path,
    hits: &[&PathBuf],
    pack: &str,
    existing: &[crate::config::project::Unit],
) {
    let mut taken: Vec<String> = Vec::new();
    for folder in hits {
        let path = super::relative(root, folder);
        if taken
            .iter()
            .any(|outer| path.starts_with(&format!("{outer}/")))
        {
            continue;
        }
        taken.push(path.clone());
        if let Some(unit) = choice.units.iter_mut().find(|unit| unit.path == path) {
            unit.packs.push(pack.to_owned());
            continue;
        }
        let name = match existing.iter().find(|unit| unit.path == path) {
            Some(unit) => unit.name.clone(),
            None => unit_name(&path, |name| {
                existing.iter().any(|unit| unit.name == name)
                    || choice.units.iter().any(|unit| unit.name == name)
            }),
        };
        choice.units.push(UnitChoice {
            name,
            path,
            packs: vec![pack.to_owned()],
        });
    }
}

/// Prefer the leaf name. A path such as `jobs/api` can also collide with `jobs-api`.
fn unit_name(path: &str, taken: impl Fn(&str) -> bool) -> String {
    let leaf = path.rsplit('/').next().unwrap_or(path);
    if !taken(leaf) {
        return leaf.to_owned();
    }
    let base = path.replace('/', "-");
    let mut name = base.clone();
    let mut suffix = 2;
    while taken(&name) {
        name = format!("{base}-{suffix}");
        suffix += 1;
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    fn packs() -> Vec<Pack> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../packs");
        pack::names(&dir)
            .iter()
            .map(|name| pack::load(&dir, name).unwrap())
            .collect()
    }

    #[test]
    fn a_rust_root_and_a_web_unit_are_found() {
        let fixture = Fixture::new("scaffold_detect_monorepo");
        fixture.write("Cargo.toml", "[workspace]\n");
        fixture.write("crates/a/Cargo.toml", "[package]\n");
        fixture.write("apps/web/package.json", "{}\n");
        fixture.write("apps/web/node_modules/x/package.json", "{}\n");
        let all = packs();
        let refs: Vec<&Pack> = all.iter().collect();
        let choice = choose(fixture.root(), &refs, Asked::Detect);
        assert_eq!(choice.root, ["rust"]);
        assert_eq!(
            choice.units,
            [UnitChoice {
                name: "web".to_owned(),
                path: "apps/web".to_owned(),
                packs: vec!["typescript".to_owned()],
            }]
        );
    }

    #[test]
    fn a_python_folder_is_a_root_pack() {
        let fixture = Fixture::new("scaffold_detect_python");
        fixture.write("pyproject.toml", "[project]\nname = \"x\"\n");
        let all = packs();
        let refs: Vec<&Pack> = all.iter().collect();
        let choice = choose(fixture.root(), &refs, Asked::Detect);
        assert_eq!(
            (choice.root, choice.units),
            (vec!["python".to_owned()], Vec::new())
        );
    }

    /// A crate below the root keeps its folder: the rust pack runs there, once per workspace.
    #[test]
    fn a_crate_in_a_subfolder_is_a_unit() {
        let fixture = Fixture::new("scaffold_detect_sub_crate");
        fixture.write("backend/Cargo.toml", "[workspace]\n");
        fixture.write("backend/api/Cargo.toml", "[package]\n");
        fixture.write("frontend/package.json", "{}\n");
        fixture.write("vendor/dep/Cargo.toml", "[package]\n");
        let all = packs();
        let refs: Vec<&Pack> = all.iter().collect();
        let choice = choose(fixture.root(), &refs, Asked::Detect);
        assert_eq!(choice.root, Vec::<String>::new());
        let units: Vec<(&str, &[String])> = choice
            .units
            .iter()
            .map(|unit| (unit.path.as_str(), unit.packs.as_slice()))
            .collect();
        assert_eq!(
            units,
            [
                ("backend", &["rust".to_owned()][..]),
                ("frontend", &["typescript".to_owned()][..]),
            ]
        );
    }
}
