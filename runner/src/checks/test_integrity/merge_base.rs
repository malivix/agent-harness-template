//! The workspace members and their targets at the merge base, read through git.
//!
//! `cargo metadata` reads only the working tree, so this module reads the root manifest at
//! the merge base and follows cargo's own rules:
//!
//! - members are the `workspace.members` patterns, minus `workspace.exclude`, plus the root
//!   package. A pattern may hold `*` and `?` inside a path part;
//! - targets are the `[lib]`, `[[bin]]`, `[[test]]`, `[[bench]]` and `[[example]]` tables, the
//!   build script, and the files cargo finds on its own: `src/lib.rs`, `src/main.rs`,
//!   `src/bin/*.rs`, `src/bin/*/main.rs`, and `*.rs` or `*/main.rs` under `tests`, `benches`
//!   and `examples`, unless `autobins`, `autotests`, `autobenches` or `autoexamples` is false.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::checks::members::Member;
use crate::checks::tree::Source;
use crate::exit::HarnessError;
use crate::git;
use crate::git::blobs::ObjectId;
use crate::syntax::{self, Parsed};

/// The tree of one commit.
#[derive(Debug)]
pub struct Revision<'a> {
    blobs: git::blobs::Blobs,
    rev: &'a str,
    files: BTreeMap<PathBuf, ObjectId>,
}

impl<'a> Revision<'a> {
    /// Lists the files of `rev` in the repository at `root`.
    ///
    /// # Errors
    ///
    /// Returns the git error.
    pub fn new(root: &'a Path, rev: &'a str) -> Result<Self, HarnessError> {
        Ok(Self {
            rev,
            files: git::blobs::objects(root, rev)?,
            blobs: git::blobs::Blobs::open(root)?,
        })
    }

    /// Confirm the reader ended without extra data or a Git error.
    pub(super) fn finish(self) -> Result<(), HarnessError> {
        self.blobs.finish()
    }

    /// The text of `path` at the commit, or `None` when it has no such file.
    ///
    /// # Errors
    ///
    /// Returns the git error.
    pub fn text(&self, path: &Path) -> Result<Option<String>, HarnessError> {
        let Some(id) = self.files.get(path) else {
            return Ok(None);
        };
        self.blobs.text(id).map(Some)
    }
}

impl Source for Revision<'_> {
    fn parse(&self, path: &Path) -> Result<Parsed, HarnessError> {
        match self.text(path)? {
            Some(text) => Ok(syntax::parse_text(&text)),
            None => Err(HarnessError::Environment {
                what: format!("{} is not in commit {}", path.display(), self.rev),
                install: "run git ls-tree on the merge base to see its files".to_owned(),
            }),
        }
    }

    fn is_file(&self, path: &Path) -> bool {
        self.files.contains_key(path)
    }
}

/// The workspace members at the commit, sorted by folder. A root manifest that is missing or
/// does not parse gives none.
///
/// # Errors
///
/// Returns the git error.
pub fn members(revision: &Revision<'_>) -> Result<Vec<Member>, HarnessError> {
    let Some(root_table) = manifest(revision, Path::new(""))? else {
        return Ok(Vec::new());
    };
    let mut dirs = BTreeSet::new();
    if root_table.contains_key("package") {
        dirs.insert(PathBuf::new());
    }
    if let Some(workspace) = root_table.get("workspace").and_then(toml::Value::as_table) {
        let list = |key: &str| -> Vec<String> {
            workspace
                .get(key)
                .and_then(toml::Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(toml::Value::as_str)
                .map(|text| {
                    text.trim_start_matches("./")
                        .trim_end_matches('/')
                        .to_owned()
                })
                .collect()
        };
        let (patterns, excluded) = (list("members"), list("exclude"));
        for dir in folders(&revision.files) {
            let listed = patterns.iter().any(|pattern| path_matches(pattern, &dir));
            let skipped = excluded.iter().any(|pattern| path_matches(pattern, &dir));
            if listed && !skipped && revision.files.contains_key(&dir.join("Cargo.toml")) {
                dirs.insert(dir);
            }
        }
    }
    let mut found = Vec::new();
    for dir in dirs {
        let Some(table) = manifest(revision, &dir)? else {
            continue;
        };
        let Some(name) = table
            .get("package")
            .and_then(|package| package.get("name"))
            .and_then(toml::Value::as_str)
        else {
            continue;
        };
        found.push(Member {
            name: name.to_owned(),
            targets: targets(&revision.files, &dir, &table, name),
            manifest: dir.join("Cargo.toml"),
            dir,
        });
    }
    Ok(found)
}

fn manifest(revision: &Revision<'_>, dir: &Path) -> Result<Option<toml::Table>, HarnessError> {
    Ok(revision
        .text(&dir.join("Cargo.toml"))?
        .and_then(|text| text.parse::<toml::Table>().ok()))
}

/// Every folder that holds a file, the root left out.
fn folders(files: &BTreeMap<PathBuf, ObjectId>) -> BTreeSet<PathBuf> {
    files
        .keys()
        .flat_map(|file| file.ancestors().skip(1))
        .filter(|dir| !dir.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .collect()
}

/// True when `pattern`, a workspace member pattern, matches the folder `dir`.
fn path_matches(pattern: &str, dir: &Path) -> bool {
    let parts: Vec<&str> = pattern.split('/').filter(|part| !part.is_empty()).collect();
    let names: Vec<String> = dir
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    parts.len() == names.len()
        && parts
            .iter()
            .zip(&names)
            .all(|(part, name)| wildcard(part.as_bytes(), name.as_bytes()))
}

/// Matches `name` against `pattern`, where `*` stands for any run and `?` for one byte.
fn wildcard(pattern: &[u8], name: &[u8]) -> bool {
    match (pattern.split_first(), name.split_first()) {
        (None, None) => true,
        (Some((b'*', rest)), _) => {
            wildcard(rest, name)
                || name
                    .split_first()
                    .is_some_and(|(_, tail)| wildcard(pattern, tail))
        }
        (Some((want, rest)), Some((have, tail))) => {
            (*want == b'?' || want == have) && wildcard(rest, tail)
        }
        (Some(_), None) | (None, Some(_)) => false,
    }
}

/// The root files of every target of the package in `dir`.
fn targets(
    files: &BTreeMap<PathBuf, ObjectId>,
    dir: &Path,
    table: &toml::Table,
    name: &str,
) -> Vec<PathBuf> {
    let package = table.get("package").and_then(toml::Value::as_table);
    let auto = |key: &str| {
        package
            .and_then(|package| package.get(key))
            .and_then(toml::Value::as_bool)
            != Some(false)
    };
    let mut found = BTreeSet::new();
    let lib = table
        .get("lib")
        .and_then(|lib| lib.get("path"))
        .and_then(toml::Value::as_str)
        .unwrap_or("src/lib.rs");
    found.insert(dir.join(lib));
    if auto("autobins") {
        found.insert(dir.join("src/main.rs"));
    }
    for (key, folder, switch) in [
        ("bin", "src/bin", "autobins"),
        ("test", "tests", "autotests"),
        ("bench", "benches", "autobenches"),
        ("example", "examples", "autoexamples"),
    ] {
        found.extend(listed(table, key, &dir.join(folder), name));
        if auto(switch) {
            found.extend(discovered(files, &dir.join(folder)));
        }
    }
    match package.and_then(|package| package.get("build")) {
        Some(toml::Value::String(path)) => {
            found.insert(dir.join(path));
        }
        Some(_) => {}
        None => {
            found.insert(dir.join("build.rs"));
        }
    }
    found
        .into_iter()
        .filter(|path| files.contains_key(path))
        .collect()
}

/// The root files of the `[[key]]` tables: their `path`, or the default places by name.
fn listed(table: &toml::Table, key: &str, folder: &Path, package: &str) -> Vec<PathBuf> {
    let dir = folder
        .ancestors()
        .nth(if key == "bin" { 2 } else { 1 })
        .unwrap_or(Path::new(""));
    let mut found = Vec::new();
    for target in table
        .get(key)
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
    {
        if let Some(path) = target.get("path").and_then(toml::Value::as_str) {
            found.push(dir.join(path));
            continue;
        }
        let Some(name) = target.get("name").and_then(toml::Value::as_str) else {
            continue;
        };
        found.push(folder.join(format!("{name}.rs")));
        found.push(folder.join(name).join("main.rs"));
        if key == "bin" && name == package {
            found.push(dir.join("src/main.rs"));
        }
    }
    found
}

/// The files cargo finds on its own in `folder`: `*.rs` and `*/main.rs`.
fn discovered(files: &BTreeMap<PathBuf, ObjectId>, folder: &Path) -> Vec<PathBuf> {
    files
        .keys()
        .filter(|path| {
            let rust = path.extension().is_some_and(|extension| extension == "rs");
            let direct = path.parent() == Some(folder);
            let main = path.file_name().is_some_and(|file| file == "main.rs")
                && path.parent().and_then(Path::parent) == Some(folder);
            rust && (direct || main)
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_member_patterns() {
        assert!(path_matches("crates/*", Path::new("crates/a")));
        assert!(path_matches("xtask", Path::new("xtask")));
        assert!(path_matches("crates/a?", Path::new("crates/ab")));
        assert!(!path_matches("crates/*", Path::new("crates/a/b")));
        assert!(!path_matches("crates/*", Path::new("xtask")));
    }

    #[test]
    fn finds_targets_as_cargo_does() {
        let files: BTreeMap<PathBuf, ObjectId> = [
            "a/Cargo.toml",
            "a/src/lib.rs",
            "a/src/main.rs",
            "a/src/bin/tool.rs",
            "a/tests/it.rs",
            "a/tests/suite/main.rs",
            "a/tests/data/helper.rs",
            "a/build.rs",
            "a/extra/t.rs",
        ]
        .into_iter()
        .map(|path| {
            (
                PathBuf::from(path),
                ObjectId::parse(&"1".repeat(40)).unwrap(),
            )
        })
        .collect();
        let table: toml::Table =
            "[package]\nname = \"a\"\n[[test]]\nname = \"x\"\npath = \"extra/t.rs\"\n"
                .parse()
                .unwrap();
        let found = targets(&files, Path::new("a"), &table, "a");
        let names: Vec<&str> = found.iter().filter_map(|path| path.to_str()).collect();
        assert_eq!(
            names,
            [
                "a/build.rs",
                "a/extra/t.rs",
                "a/src/bin/tool.rs",
                "a/src/lib.rs",
                "a/src/main.rs",
                "a/tests/it.rs",
                "a/tests/suite/main.rs"
            ]
        );
        let off: toml::Table = "[package]\nname = \"a\"\nautotests = false\nautobins = false\n"
            .parse()
            .unwrap();
        let without = targets(&files, Path::new("a"), &off, "a");
        let off_names: Vec<&str> = without.iter().filter_map(|path| path.to_str()).collect();
        assert_eq!(off_names, ["a/build.rs", "a/src/lib.rs"]);
    }
}
