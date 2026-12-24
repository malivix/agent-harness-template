//! `harness/harness.lock` (design D-3): the template version, the packs, and the owner class
//! and digest of each installed file at install time. `harness upgrade` compares the local
//! file with the lock digest to tell an unedited file from an edited one.
//!
//! The digest of a file is the SHA-256 of its bytes; the digest of a link is the SHA-256 of
//! `link:` and its target.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::config;
use crate::exit::HarnessError;
use crate::pack::render::string;

/// The lock path, relative to the root.
pub const FILE: &str = "harness/harness.lock";

/// The owner class of an installed file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Class {
    /// Byte-identical in every project; upgrade replaces an unedited copy.
    Template,
    /// Installed by a language pack; upgrade treats it as a template file.
    Pack,
    /// Written by `harness sync`; upgrade leaves it to sync.
    Generated,
    /// Lines merged into the project's copy.
    Merged,
    /// Owned by the project after init.
    Local,
}

impl Class {
    /// The lock spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Template => "template",
            Self::Pack => "pack",
            Self::Generated => "generated",
            Self::Merged => "merged",
            Self::Local => "local",
        }
    }
}

/// One installed file.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    /// The path, relative to the root.
    pub path: String,
    /// The owner class.
    pub class: Class,
    /// The digest at install time.
    pub sha256: String,
    /// Where it came from: `template/<path>`, `packs/<pack>/<path>`, `sync` or `init`.
    pub source: String,
}

/// The parsed lock.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lock {
    /// The lock format version, 1.
    pub version: u32,
    /// The template version installed.
    pub template_version: String,
    /// The packs installed.
    #[serde(default)]
    pub packs: Vec<String>,
    /// Each installed file, sorted by path.
    #[serde(default, rename = "file")]
    pub files: Vec<Entry>,
}

impl Lock {
    /// Reads the lock under `root`; `None` when there is none.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Config`] for an invalid lock.
    pub fn load(root: &Path) -> Result<Option<Self>, HarnessError> {
        let path = root.join(FILE);
        if !path.is_file() {
            return Ok(None);
        }
        let lock: Self = crate::config::parse_toml(&crate::config::read(&path)?, &path)?;
        if lock.version != 1 {
            return Err(config(path, "`version` must be 1".to_owned()));
        }
        if let Some(bad) = lock.files.iter().find(|entry| !is_inside(&entry.path)) {
            return Err(config(path, outside_message(&bad.path)));
        }
        Ok(Some(lock))
    }

    /// The entry of `path`.
    #[must_use]
    pub fn entry(&self, path: &str) -> Option<&Entry> {
        self.files.iter().find(|entry| entry.path == path)
    }

    /// Sets the entry of its path, replacing an old one.
    pub fn set(&mut self, entry: Entry) {
        self.files.retain(|old| old.path != entry.path);
        self.files.push(entry);
    }

    /// The lock text, files sorted by path.
    #[must_use]
    pub fn render(&self) -> String {
        let mut files = self.files.clone();
        files.sort_by(|a, b| a.path.cmp(&b.path));
        let packs: Vec<String> = self.packs.iter().map(|pack| string(pack)).collect();
        let mut out = vec![
            "# Written by `harness init` and `harness upgrade`; do not edit (design D-3)."
                .to_owned(),
            String::new(),
            "version = 1".to_owned(),
            format!("template_version = {}", string(&self.template_version)),
            format!("packs = [{}]", packs.join(", ")),
        ];
        for entry in &files {
            out.push(String::new());
            out.push("[[file]]".to_owned());
            out.push(format!("path = {}", string(&entry.path)));
            out.push(format!("class = \"{}\"", entry.class.as_str()));
            out.push(format!("sha256 = \"{}\"", entry.sha256));
            out.push(format!("source = {}", string(&entry.source)));
        }
        out.push(String::new());
        out.join("\n")
    }

    /// Writes the lock under `root`.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Environment`] when the file cannot be written.
    pub fn write(&self, root: &Path) -> Result<(), HarnessError> {
        let text = self.render();
        if std::fs::read_to_string(root.join(FILE)).is_ok_and(|old| old == text) {
            return Ok(());
        }
        crate::sync::write_inside(root, FILE, &text)
    }
}

/// True when `path` names a file inside the project by its text alone: not empty, relative,
/// with `/` between plain parts, no `..`, `.`, drive or backslash, and no git folder.
#[must_use]
pub fn is_inside(path: &str) -> bool {
    !path.is_empty()
        && !path.contains('\\')
        && !path.contains(':')
        && !in_git_folder(Path::new(path))
        && Path::new(path)
            .components()
            .all(|part| matches!(part, std::path::Component::Normal(_)))
}

/// True when a part of `path` is `.git` to some file system: in any case, with the dots and
/// spaces that Windows drops, as its short name there, or with characters that macOS skips.
fn in_git_folder(path: &Path) -> bool {
    path.iter().any(|part| {
        let mut name = part.to_string_lossy().to_ascii_lowercase();
        name.retain(|letter| letter.is_ascii());
        matches!(name.trim_end_matches(['.', ' ']), ".git" | "git~1")
    })
}

/// The real folders that hold the git data of the checkout at `root`: the one `.git` is or
/// names, and in a linked worktree the common one.
fn git_folders(root: &Path) -> Vec<PathBuf> {
    let named = |file: PathBuf, start: &str, base: &Path| {
        let text = std::fs::read_to_string(file).ok()?;
        Some(base.join(text.strip_prefix(start)?.trim_end()))
    };
    let marker = root.join(".git");
    let folder = named(marker.clone(), "gitdir: ", root).unwrap_or(marker);
    let common = named(folder.join("commondir"), "", &folder);
    [Some(folder), common]
        .into_iter()
        .flatten()
        .map(|folder| crate::real_path::canonical(&folder))
        .collect()
}

/// True when `real`, a path with its links resolved, is in the project at `root` and outside its
/// git data.
pub(crate) fn is_real_inside(root: &Path, real: &Path) -> bool {
    let real_root = crate::real_path::canonical(root);
    let holds =
        |git: PathBuf| git != real_root && git.starts_with(&real_root) && real.starts_with(git);
    real.strip_prefix(&real_root)
        .is_ok_and(|inner| !in_git_folder(inner) && !git_folders(root).into_iter().any(holds))
}

fn outside_message(path: &str) -> String {
    format!(
        "`{path}` is no path inside the project: use a relative path with `/` between its \
         parts, no `..` and no `.git`"
    )
}

/// `root/path` when [`is_inside`] holds for `path` and the deepest part on the way that exists
/// is a real folder under `root`, outside the git data. Use it before a delete, rename or write
/// by a path of the project, the template, the lock or a migration file.
///
/// # Errors
///
/// Returns [`HarnessError::Config`] for a path outside the root or in a git folder.
pub fn checked_path(root: &Path, path: &str) -> Result<PathBuf, HarnessError> {
    let full = root.join(path);
    if !is_inside(path) {
        return Err(config(full, outside_message(path)));
    }
    let above = full.ancestors().skip(1).take_while(|dir| *dir != root);
    // `symlink_metadata` finds a broken link too, which no folder can be made below.
    let Some(dir) = above.into_iter().find(|dir| dir.symlink_metadata().is_ok()) else {
        return Ok(full);
    };
    let real = crate::real_path::canonical(dir);
    let why = if !dir.is_dir() {
        "is a file or a broken link. Replace it with a real folder"
    } else if !is_real_inside(root, &real) {
        "is or is below a link that leaves the project or enters a git folder. Replace the link \
         with a real folder"
    } else {
        return Ok(full);
    };
    let at = dir.display().to_string();
    Err(config(
        full,
        format!("`{path}` is no path inside the project: {at} {why}"),
    ))
}

/// [`checked_path`] for a file that is written in place, so a link at the path is refused too.
///
/// # Errors
///
/// Returns the error of [`checked_path`], and [`HarnessError::Environment`] for a link.
pub fn checked_file(root: &Path, path: &str) -> Result<PathBuf, HarnessError> {
    let full = checked_path(root, path)?;
    crate::sync::refuse_link(&full)?;
    Ok(full)
}

/// The digest of `bytes`.
#[must_use]
pub fn digest(bytes: &[u8]) -> String {
    crate::sha256::hex(bytes)
}

/// The digest of a link to `target`.
#[must_use]
pub fn link_digest(target: &str) -> String {
    crate::sha256::hex(format!("link:{target}").as_bytes())
}

/// The digest [`disk_digest`] gives a real folder. It matches no file and no link, so a plan
/// sees a folder where it wants a file or a link as a local edit, never as a missing file.
pub const FOLDER_DIGEST: &str = "folder";

/// The digest of the file, link or folder at `root/path`, `None` when there is none. A real
/// folder gives [`FOLDER_DIGEST`].
#[must_use]
pub fn disk_digest(root: &Path, path: &str) -> Option<String> {
    let full = root.join(path);
    let meta = std::fs::symlink_metadata(&full).ok()?;
    if meta.file_type().is_symlink() {
        let target = std::fs::read_link(&full).ok()?;
        return Some(link_digest(&target.to_string_lossy()));
    }
    if meta.is_dir() {
        return Some(FOLDER_DIGEST.to_owned());
    }
    std::fs::read(&full).ok().map(|bytes| digest(&bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    #[test]
    fn a_lock_round_trips() {
        let fixture = Fixture::new("scaffold_lock_round_trip");
        let mut lock = Lock {
            version: 1,
            template_version: "0.1.0".to_owned(),
            packs: vec!["core".to_owned()],
            files: Vec::new(),
        };
        lock.set(Entry {
            path: "b.md".to_owned(),
            class: Class::Template,
            sha256: digest(b"b"),
            source: "template/b.md".to_owned(),
        });
        lock.set(Entry {
            path: "a.md".to_owned(),
            class: Class::Local,
            sha256: digest(b"a"),
            source: "template/a.md".to_owned(),
        });
        lock.write(fixture.root()).unwrap();
        let back = Lock::load(fixture.root()).unwrap().unwrap();
        assert_eq!(
            back.files.first().map(|entry| entry.path.as_str()),
            Some("a.md")
        );
        assert_eq!(
            back.entry("b.md").map(|entry| entry.class),
            Some(Class::Template)
        );
        assert_eq!(back.packs, ["core"]);
    }

    /// A lock path names a file inside the project: an absolute path, a `..` part or a path
    /// through a folder link that leaves the root is refused, as `upgrade` deletes by it.
    #[test]
    fn a_lock_path_outside_the_root_is_refused() {
        let fixture = Fixture::new("scaffold_lock_bad_paths");
        for bad in [
            "/etc/passwd",
            "../outside.md",
            "docs/../../outside.md",
            "",
            "C:/x.md",
            "docs\\..\\x.md",
        ] {
            let lock = format!(
                "version = 1\ntemplate_version = \"0.1.0\"\n[[file]]\npath = {}\n\
                 class = \"template\"\nsha256 = \"x\"\nsource = \"template/x\"\n",
                toml::Value::String(bad.to_owned())
            );
            fixture.write(FILE, &lock);
            let error = Lock::load(fixture.root()).unwrap_err();
            assert!(
                error.to_string().contains("inside the project"),
                "{bad}: {error}"
            );
        }
        let outside = Fixture::new("scaffold_lock_bad_paths_outside");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(outside.root(), fixture.root().join("linked")).unwrap();
            checked_path(fixture.root(), "linked/x.md").unwrap_err();
            checked_path(fixture.root(), "docs/x.md").unwrap();
        }
    }

    /// Git runs programs that its config names, so no path may lead into a git folder: by its
    /// text, in each spelling some file system opens as `.git`, or through a link.
    #[test]
    fn a_path_into_a_git_folder_is_refused() {
        let fixture = Fixture::new("scaffold_lock_git_paths");
        fixture.git_init();
        let root = fixture.root();
        for bad in [
            ".git/config",
            ".git",
            ".GIT/config",
            "sub/.Git/hooks/x",
            ".git./config",
            ".git . /config",
            "GIT~1/config",
            ".g\u{200c}it/config",
        ] {
            assert!(!is_inside(bad), "{bad:?}");
            checked_path(root, bad).unwrap_err();
        }
        for good in [".github/x.yml", ".gitignore", "docs/git/x.md", "a.git/x.md"] {
            checked_path(root, good).unwrap();
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            symlink(".git", root.join("x")).unwrap();
            checked_path(root, "x/config").unwrap_err();
            fixture.write("sub/.git/config", "");
            symlink("sub/.git", root.join("y")).unwrap();
            checked_path(root, "y/config").unwrap_err();
            // A link that stays in the project and out of a git folder is the project's choice.
            fixture.write("handbook/a.md", "");
            symlink("handbook", root.join("docs")).unwrap();
            checked_path(root, "docs/a.md").unwrap();
        }
        // `.git` can be a file that names a folder of another name, also one in the project.
        std::fs::rename(root.join(".git"), root.join("data")).unwrap();
        checked_path(root, "data/config").unwrap();
        fixture.write(".git", "gitdir: data\n");
        checked_path(root, "data/config").unwrap_err();
        fixture.write("bare/worktrees/w/commondir", "../..\n");
        fixture.write(".git", "gitdir: bare/worktrees/w\n");
        checked_path(root, "bare/config").unwrap_err();
        // A checkout inside its own bare repository still takes its files.
        fixture.write("bare/main/.git", "gitdir: ../worktrees/w\n");
        fixture.write("bare/main/docs/a.md", "");
        checked_path(&root.join("bare/main"), "docs/x.md").unwrap();
    }

    /// A broken link or a file in place of a folder is found before the first write.
    #[test]
    fn a_path_below_no_folder_is_refused() {
        let fixture = Fixture::new("scaffold_lock_no_folder");
        fixture.write("file", "x");
        checked_path(fixture.root(), "file/x.md").unwrap_err();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("../nowhere", fixture.root().join("gone")).unwrap();
            checked_path(fixture.root(), "gone/x.md").unwrap_err();
        }
    }
}
