//! Packages that no manifest of the project named before.

use std::cell::LazyCell;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use super::escapes::REASON;
use super::{ASIDE, Changed, Found, TESTS, has_word};
use crate::checks::duplicates::read;
use crate::exit::HarnessError;
use crate::git::{self, Commit};
use crate::trailers;
use crate::walk::path_text;

/// The Git path patterns of the manifests.
#[rustfmt::skip]
pub(super) const PATTERNS: &[&str] =
    &["*Cargo.toml", "*package.json", "*pyproject.toml", "*go.mod", "*requirements*.txt"];

pub(super) fn is_manifest(path: &Path) -> bool {
    let name = path_text(path);
    let name = name.rsplit('/').next().unwrap_or_default();
    let is_known = matches!(
        name,
        "Cargo.toml" | "package.json" | "pyproject.toml" | "go.mod"
    );
    (is_known || is_requirements(name)) && !has_word(path, TESTS) && !has_word(path, ASIDE)
}

fn is_requirements(name: &str) -> bool {
    name.contains("requirements") && Path::new(name).extension() == Some("txt".as_ref())
}

/// The packages that are new in `files` and that no commit body gives a reason for.
pub(super) fn found(
    root: &Path,
    commits: &[Commit],
    files: &[Changed],
) -> Result<Vec<Found>, HarnessError> {
    let changed: Vec<&Changed> = files
        .iter()
        .filter(|file| is_manifest(&file.text.path))
        .collect();
    if changed.is_empty() {
        return Ok(Vec::new());
    }
    let mut known = explained(commits);
    for file in &changed {
        known.extend(names(&file.text.path, &file.text.old).0.iter().map(key));
        known.extend(names(&file.text.path, &file.text.new).1.iter().map(key));
    }
    for path in git::tracked_files(root)?
        .iter()
        .filter(|path| is_manifest(path))
    {
        let is_other = changed.iter().all(|file| file.text.path != *path);
        if let Some(text) = is_other.then(|| read(&root.join(path))).flatten() {
            let (wanted, own) = names(path, &String::from_utf8_lossy(&text));
            known.extend(wanted.iter().chain(&own).map(key));
        }
    }
    let mut found = Vec::new();
    for file in changed {
        let lines = LazyCell::new(|| {
            let mut lines: HashMap<String, usize> = HashMap::new();
            for (text, line) in file.text.new.lines().zip(1..) {
                // `[dependencies.serde]` and `serde.version = "1"`.
                let is_toml = file.text.path.extension() == Some("toml".as_ref());
                let parts = text.split('.').filter(|_| is_toml).flat_map(keys);
                for word in keys(text).chain(parts) {
                    lines.entry(word).or_insert(line);
                }
            }
            lines
        });
        for name in names(&file.text.path, &file.text.new).0 {
            if known.insert(key(&name)) {
                let line = lines.get(&key(&name)).unwrap_or(&1);
                found.push(Found::one(
                    "new dependency",
                    &format!("{}:{line} {name}", file.path),
                ));
            }
        }
    }
    Ok(found)
}

/// What the bodies of the commits to a manifest name in a paragraph with at least [`REASON`] more
/// words. A trailer names people and files.
fn explained(commits: &[Commit]) -> BTreeSet<String> {
    let is_read = |commit: &&Commit| commit.files.iter().any(|path| is_manifest(path));
    let parts = commits.iter().filter(is_read).flat_map(|commit| {
        let mut parts: Vec<&str> = commit.message.trim_end().split("\n\n").skip(1).collect();
        parts.pop_if(|last| trailers::parse_block(&last.lines().collect::<Vec<_>>()).is_some());
        parts
    });
    let reasons = parts.filter(|part| part.split_whitespace().count() > REASON);
    reasons.flat_map(keys).collect()
}

/// The words of `text` that can name a package.
fn keys(text: &str) -> impl Iterator<Item = String> {
    let words = text.split(|sign: char| !sign.is_alphanumeric() && !"-_./@".contains(sign));
    words.map(|word| key(word.trim_start_matches('/').trim_end_matches(['.', '/'])))
}

/// One text for the spellings of a name and for the major versions of a Go module, which are part
/// of its path: `a.b/c/v2`, `gopkg.in/a.v2`.
fn key(name: impl AsRef<str>) -> String {
    let name = name.as_ref().to_ascii_lowercase().replace('_', "-");
    let mark = if name.starts_with("gopkg.in/") {
        ".v"
    } else {
        "/v"
    };
    match name.rsplit_once(mark) {
        Some((start, major)) if start.contains('.') && major.parse::<u32>().is_ok() => {
            start.to_owned()
        }
        _ => name,
    }
}

/// The packages from outside that `text` names, and the name of its own package.
fn names(path: &Path, text: &str) -> (Vec<String>, Option<String>) {
    let mut found = Vec::new();
    let mut own = None;
    match path
        .file_name()
        .and_then(|file| file.to_str())
        .unwrap_or_default()
    {
        "Cargo.toml" | "pyproject.toml" => {
            let table: toml::Table = text.parse().unwrap_or_default();
            let mut tables = ["package", "project"]
                .iter()
                .filter_map(|key| table.get(*key));
            own = tables.find_map(|package| Some(package.get("name")?.as_str()?.to_owned()));
            toml_names(&table, &mut found);
        }
        "package.json" => {
            let json: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
            own = json["name"].as_str().map(str::to_owned);
            for key in [
                "dependencies",
                "devDependencies",
                "peerDependencies",
                "optionalDependencies",
            ] {
                let inside = ["workspace:", "file:", "link:"];
                for (name, version) in json[key].as_object().into_iter().flatten() {
                    let version = version.as_str().unwrap_or_default();
                    if !inside.iter().any(|start| version.starts_with(start)) {
                        found.push(name.clone());
                    }
                }
            }
        }
        "go.mod" => {
            let direct = text.lines().filter(|line| !line.contains("// indirect"));
            let names = direct
                .filter_map(|line| line.trim().trim_start_matches("require ").split_once(" v"));
            let names = names.filter(|(name, _)| name.contains('.') && !name.contains(' '));
            found.extend(names.map(|(name, _)| name.to_owned()));
        }
        _ => found.extend(text.lines().filter_map(requirement)),
    }
    (found, own)
}

/// The name in `requests[socks]>=2 ; python_version > "3"`.
fn requirement(line: &str) -> Option<String> {
    let line = line.trim();
    let is_name = |letter: char| letter.is_alphanumeric() || matches!(letter, '-' | '_' | '.');
    let name = line.split(|letter| !is_name(letter)).next()?;
    (!name.is_empty() && !line.starts_with('-') && !line.contains("://"))
        .then(|| name.to_ascii_lowercase().replace('_', "-"))
}

/// The names in each table or list of dependencies below `table`.
fn toml_names(table: &toml::Table, names: &mut Vec<String>) {
    let listed = |list: &[toml::Value]| -> Vec<String> {
        list.iter()
            .filter_map(|item| requirement(item.as_str()?))
            .collect()
    };
    for (key, value) in table {
        let is_list = key.ends_with("dependencies") || key == "dependency-groups";
        if let Some(list) = value.as_array() {
            if is_list || key == "requires" {
                names.extend(listed(list));
            }
        } else if let Some(inner) = value.as_table() {
            if !is_list {
                toml_names(inner, names);
                continue;
            }
            for (name, version) in inner {
                if let Some(list) = version.as_array() {
                    names.extend(listed(list));
                } else if version.get("path").is_none() && name != "python" {
                    names.push(name.clone());
                }
            }
        }
    }
}
