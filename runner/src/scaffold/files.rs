//! The files a template and its packs install, with the owner class of each.
//!
//! `template/AGENTS.md` installs as `harness/templates/AGENTS.md.in`, the text `harness sync`
//! fills ([`crate::sync::AGENTS_TEMPLATE`]); `template/CLAUDE.md` is left to sync. A link is
//! installed as a link. A pack installs its `[files]` (a file under `files/` has its
//! `{{key}}` placeholders filled from `harness/project.toml`), its standards under
//! `docs/standards/<pack>/` (ruling R-2), its rules under `.claude/rules/`, and its `[merge]`
//! fragments.

use std::collections::BTreeSet;
use std::path::Path;

use super::lock::{Class, digest, link_digest};
use super::manifest::Manifest;
use super::source::Source;
use super::{fragments, io_error, relative};
use crate::exit::HarnessError;
use crate::pack::{Pack, Target};

/// What an item installs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Body {
    /// File bytes.
    Bytes(Vec<u8>),
    /// A link to this target.
    Link(String),
}

/// One file to install.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// The install path, relative to the root.
    pub path: String,
    /// The bytes or link.
    pub body: Body,
    /// The owner class.
    pub class: Class,
    /// Where it comes from, as the lock records it.
    pub source: String,
}

impl Item {
    /// The digest of the body.
    #[must_use]
    pub fn digest(&self) -> String {
        match &self.body {
            Body::Bytes(bytes) => digest(bytes),
            Body::Link(target) => link_digest(target),
        }
    }
}

/// The desired files of `source` with the packs `names` for the project at `root`, whose
/// `harness/project.toml` must exist.
///
/// # Errors
///
/// Returns the errors of [`template_items`], [`pack_items`] and the project file.
pub fn desired(root: &Path, source: &Source, names: &[String]) -> Result<Vec<Item>, HarnessError> {
    let path = root.join("harness/project.toml");
    let text = crate::config::read(&path)?;
    desired_with_project(root, source, names, &text)
}

/// Use the projected settings for a read-only upgrade that will move keys.
pub(crate) fn desired_with_project(
    root: &Path,
    source: &Source,
    names: &[String],
    text: &str,
) -> Result<Vec<Item>, HarnessError> {
    let path = root.join(crate::config::project::FILE);
    let raw: toml::Table = crate::config::parse_toml(text, &path)?;
    let project = crate::config::project::Project::parse(text, &path)?;
    let manifest = Manifest::load(&source.dir)?;
    let packs: Vec<Pack> = names
        .iter()
        .map(|name| crate::pack::load(&source.packs(), name))
        .collect::<Result<_, _>>()?;
    let refs: Vec<&Pack> = packs.iter().collect();
    let mut items = template_items(source, &manifest)?;
    let lock = super::lock::Lock::load(root)?;
    for pack in refs {
        // A file the lock holds is this install's own: an upgrade keeps it.
        let held = |to: &str| lock.as_ref().is_some_and(|lock| lock.entry(to).is_some());
        let new = !super::detect::detected_under(pack, root);
        items.extend(
            pack_items(&[pack], root, &raw, &project.project.runner)?
                .into_iter()
                .filter(|item| new || held(&item.path) || !pack.meta.new_only.contains(&item.path))
                .map(|item| as_local(&manifest, item)),
        );
    }
    Ok(items)
}

/// A pack file at a path the manifest lists as local is the project's own, as it was when the
/// template installed it (ruling R-343): `init` keeps a copy the project has, and `upgrade`
/// never replaces it.
fn as_local(manifest: &Manifest, mut item: Item) -> Item {
    if item.class == Class::Pack && manifest.class_of(&item.path) == Class::Local {
        item.class = Class::Local;
    }
    item
}

/// Every file under `template/` of `source`, classed by `manifest`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when a file cannot be read.
pub fn template_items(source: &Source, manifest: &Manifest) -> Result<Vec<Item>, HarnessError> {
    let base = source.template();
    let mut out = Vec::new();
    for (rel, body) in walk(&base)? {
        let path = match rel.as_str() {
            "CLAUDE.md" => continue,
            "AGENTS.md" => crate::sync::AGENTS_TEMPLATE.to_owned(),
            _ => rel.clone(),
        };
        out.push(Item {
            class: manifest.class_of(&rel),
            path,
            body,
            source: format!("template/{rel}"),
        });
    }
    Ok(out)
}

/// Each file and link under `dir`, relative, sorted, links not followed.
fn walk(dir: &Path) -> Result<Vec<(String, Body)>, HarnessError> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(folder) = stack.pop() {
        let entries = std::fs::read_dir(&folder).map_err(|error| io_error(&folder, &error))?;
        for entry in entries {
            let entry = entry.map_err(|error| io_error(&folder, &error))?;
            let path = entry.path();
            let kind = entry.file_type().map_err(|error| io_error(&path, &error))?;
            if kind.is_symlink() {
                let target = std::fs::read_link(&path).map_err(|error| io_error(&path, &error))?;
                let target = target.to_string_lossy().into_owned();
                out.push((relative(dir, &path), Body::Link(target)));
            } else if kind.is_dir() {
                stack.push(path);
            } else {
                let bytes = std::fs::read(&path).map_err(|error| io_error(&path, &error))?;
                out.push((relative(dir, &path), Body::Bytes(bytes)));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

/// The files of `packs` for the project at `root`, whose parsed `project.toml` is `raw`.
/// `[merge]` fragments come back as `merged` items whose body is the fragment.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] for an unreadable pack file and
/// [`HarnessError::Config`] for a placeholder the project file lacks.
pub fn pack_items(
    packs: &[&Pack],
    root: &Path,
    raw: &toml::Table,
    runner: &str,
) -> Result<Vec<Item>, HarnessError> {
    let mut out = Vec::new();
    for pack in packs {
        let name = &pack.meta.name;
        for (from, target) in &pack.files {
            let to = match target {
                Target::Path(to) => to,
                Target::When { to, when_dir } if root.join(when_dir).is_dir() => to,
                Target::When { .. } => continue,
            };
            let mut bytes = read(&pack.dir.join(from))?;
            if from.starts_with("files/")
                && let Ok(text) = String::from_utf8(bytes.clone())
            {
                bytes = crate::sync::fill(&text, raw, runner)?.into_bytes();
            }
            out.push(item(to, bytes, Class::Pack, format!("packs/{name}/{from}")));
        }
        for (from, to) in &pack.merge {
            let bytes = read(&pack.dir.join(from))?;
            out.push(item(
                to,
                bytes,
                Class::Merged,
                format!("packs/{name}/{from}"),
            ));
        }
        for (dir, prefix) in [
            (pack.standards.as_ref(), format!("docs/standards/{name}/")),
            (pack.rules.as_ref(), ".claude/rules/".to_owned()),
        ] {
            let Some(dir) = dir else { continue };
            for (rel, body) in walk(&pack.dir.join(&dir.dir))? {
                out.push(Item {
                    path: format!("{prefix}{rel}"),
                    body,
                    class: Class::Pack,
                    source: format!("packs/{name}/{}/{rel}", dir.dir),
                });
            }
        }
    }
    Ok(out)
}

fn read(path: &Path) -> Result<Vec<u8>, HarnessError> {
    std::fs::read(path).map_err(|error| io_error(path, &error))
}

fn item(path: &str, bytes: Vec<u8>, class: Class, source: String) -> Item {
    Item {
        path: path.to_owned(),
        body: Body::Bytes(bytes),
        class,
        source,
    }
}

/// The text the merged items for `path` give when merged into `current` in order.
///
/// # Errors
///
/// Returns [`HarnessError::Config`] when a TOML merge fails.
pub fn merged_text(
    path: &str,
    current: Option<&str>,
    items: &[&Item],
) -> Result<String, HarnessError> {
    let parts: Vec<_> = items
        .iter()
        .filter_map(|item| match &item.body {
            Body::Bytes(bytes) => Some(String::from_utf8_lossy(bytes)),
            Body::Link(_) => None,
        })
        .collect();
    fragments::merge(path, current, &parts)
}

/// The current state of a merged file, as [`read_merged`] finds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Current {
    /// No file.
    Missing,
    /// A real UTF-8 file with this text.
    Text(String),
    /// A link, a folder, a file that is not UTF-8 or cannot be read: the project's own edit.
    /// `init` and `upgrade` leave it and write the merged text to `.harness-new`; read as
    /// missing, it would have been replaced by the fragments alone.
    Unreadable,
}

/// The current state of the merged file at `root/path`.
#[must_use]
pub fn read_merged(root: &Path, path: &str) -> Current {
    let full = root.join(path);
    match std::fs::symlink_metadata(&full) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Current::Missing,
        Ok(meta) if meta.is_file() => {}
        Err(_) | Ok(_) => return Current::Unreadable,
    }
    std::fs::read_to_string(&full).map_or(Current::Unreadable, Current::Text)
}

/// The paths of the merged items, once each, in order.
#[must_use]
pub fn merged_paths(items: &[Item]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    items
        .iter()
        .filter(|item| item.class == Class::Merged && seen.insert(item.path.clone()))
        .map(|item| item.path.clone())
        .collect()
}

/// Writes `body` at `root/path`, replacing a file or link there, folders made first. A real
/// folder at `path` is the project's own and is never replaced or removed.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when the file or link cannot be written, or when a
/// real folder stands at `path`, and [`HarnessError::Config`] for a path that leaves the root.
pub fn install(root: &Path, path: &str, body: &Body) -> Result<(), HarnessError> {
    let full = super::lock::checked_path(root, path)?;
    if let Some(parent) = full.parent() {
        std::fs::create_dir_all(parent).map_err(|error| io_error(parent, &error))?;
    }
    let meta = std::fs::symlink_metadata(&full).ok();
    if meta.as_ref().is_some_and(std::fs::Metadata::is_dir) {
        return Err(HarnessError::Environment {
            what: format!(
                "{} is a real folder, which harness never replaces",
                full.display()
            ),
            install: "move its files where the template wants them, then delete the folder"
                .to_owned(),
        });
    }
    if meta.is_some_and(|meta| meta.file_type().is_symlink()) {
        std::fs::remove_file(&full).map_err(|error| io_error(&full, &error))?;
    }
    match body {
        Body::Bytes(bytes) => crate::swap::replace_kept(&full, bytes),
        Body::Link(target) => link(target, &full),
    }
}

/// Makes the link `at` to `target`. A real file at `at` is the project's own: the link is
/// refused, and nothing is removed.
#[cfg(unix)]
fn link(target: &str, at: &Path) -> Result<(), HarnessError> {
    if std::fs::symlink_metadata(at).is_ok() {
        return Err(HarnessError::Environment {
            what: format!(
                "{} is a real file where the template wants a link to {target}",
                at.display()
            ),
            install: "move its content where the template wants it, then delete the file"
                .to_owned(),
        });
    }
    std::os::unix::fs::symlink(target, at).map_err(|error| io_error(at, &error))
}

/// The line that says a real file or folder stands where the template wants the link `item`,
/// and how to settle it. `who` is the command, such as `init` or `upgrade`.
#[must_use]
pub fn kept_real_path_line(root: &Path, who: &str, path: &str, target: &str) -> String {
    let kind = if root.join(path).is_dir() {
        "a real folder"
    } else {
        "a real file"
    };
    format!(
        "{who}: {path} is {kind}, not the link to {target}; it stays. Move its files to \
         {target} (relative to its folder), delete it, then run harness upgrade to make the link"
    )
}

#[cfg(not(unix))]
fn link(target: &str, at: &Path) -> Result<(), HarnessError> {
    Err(HarnessError::Environment {
        what: format!(
            "cannot make the link {} -> {target} on this system",
            at.display()
        ),
        install: "make the link by hand, or use a system with symlinks".to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A later rule of one part belongs below the earlier rules of the same part.
    #[test]
    fn the_lines_of_each_part_stay_above_the_projects_and_in_order() {
        let part = |text: &str| item(".gitignore", text.into(), Class::Merged, String::new());
        let (core, rust) = (part("# core\n.env.*\n"), part("# rust\ntarget/\n"));
        let first = merged_text(".gitignore", Some("!.env.mine\n"), &[&core, &rust]).unwrap();
        assert_eq!(first, "# core\n.env.*\n# rust\ntarget/\n!.env.mine\n");
        let newer = part("# core\n.env.*\n!.env.dist\n");
        let second = merged_text(".gitignore", Some(&first), &[&newer, &rust]).unwrap();
        assert_eq!(
            second,
            "# core\n.env.*\n# rust\ntarget/\n!.env.dist\n!.env.mine\n"
        );
    }

    #[test]
    fn the_template_installs_agents_md_as_the_sync_template_and_links_as_links() {
        let source = super::super::source::open(&super::super::source::built_in()).unwrap();
        let manifest = Manifest::load(&source.dir).unwrap();
        let items = template_items(&source, &manifest).unwrap();
        let find = |path: &str| items.iter().find(|item| item.path == path);
        assert!(find(crate::sync::AGENTS_TEMPLATE).is_some());
        assert!(find("AGENTS.md").is_none() && find("CLAUDE.md").is_none());
        assert_eq!(
            find(".claude/skills").map(|item| item.body.clone()),
            Some(Body::Link("../.agents/skills".to_owned()))
        );
        assert_eq!(find("README.md").map(|item| item.class), Some(Class::Local));
    }
}

#[cfg(all(test, unix))]
mod folder_tests {
    use super::*;
    use crate::fixture::Fixture;

    /// A link over a real folder is refused, and the folder stays with every file in it.
    #[test]
    fn a_link_never_replaces_a_real_folder() {
        let fixture = Fixture::new("scaffold_link_over_folder");
        fixture.write("skills/mine/SKILL.md", "x\n");
        let error = install(
            fixture.root(),
            "skills",
            &Body::Link("../elsewhere".to_owned()),
        )
        .unwrap_err();
        assert!(error.to_string().contains("real folder"), "{error}");
        assert!(fixture.root().join("skills/mine/SKILL.md").is_file());
        let bytes = install(fixture.root(), "skills", &Body::Bytes(b"x".to_vec()));
        assert!(bytes.is_err());
        assert!(fixture.root().join("skills/mine/SKILL.md").is_file());
    }

    /// A folder has a digest of its own, never `None`, so a plan never takes it for a
    /// missing file.
    #[test]
    fn a_folder_is_never_a_missing_file() {
        let fixture = Fixture::new("scaffold_folder_digest");
        fixture.write("skills/mine/SKILL.md", "x\n");
        let found = super::super::lock::disk_digest(fixture.root(), "skills");
        assert_eq!(found.as_deref(), Some(super::super::lock::FOLDER_DIGEST));
    }
}
