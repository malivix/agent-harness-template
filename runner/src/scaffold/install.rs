//! The first install of the desired files (`harness init`). A missing file is written. A file
//! that is already there and equal is recorded. A different local-class file is kept as the
//! project's. A different template or pack file stays, and the template copy goes next to it
//! as `<path>.harness-new` (ruling R-10: not ignored, so it gets settled); the lock records the
//! template digest, so `harness upgrade` sees the local copy as edited. Merged files get the
//! missing lines or tables of each fragment.

use std::path::Path;

use super::files::{self, Body, Item};
use super::lock::{Class, Entry, Lock, digest, disk_digest};
use crate::exit::HarnessError;

/// The suffix of a template copy written next to a local edit.
pub const NEW_SUFFIX: &str = ".harness-new";

/// The lock entry of `item` with `sha256`.
#[must_use]
pub fn entry(item: &Item, sha256: String) -> Entry {
    Entry {
        path: item.path.clone(),
        class: item.class,
        sha256,
        source: item.source.clone(),
    }
}

/// Installs `items` under `root` and records each in `lock`; the lines name each file kept or
/// copied as `.harness-new`. `skip` paths are left alone (the caller wrote them).
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when a file cannot be written and
/// [`HarnessError::Config`] when a TOML merge fails.
pub fn install_all(
    root: &Path,
    items: &[Item],
    skip: &[&str],
    lock: &mut Lock,
) -> Result<Vec<String>, HarnessError> {
    let mut lines = Vec::new();
    for item in items {
        if item.class == Class::Merged {
            continue;
        }
        if skip.contains(&item.path.as_str()) {
            let found = disk_digest(root, &item.path).unwrap_or_else(|| item.digest());
            lock.set(entry(item, found));
            continue;
        }
        let wanted = item.digest();
        match disk_digest(root, &item.path) {
            None => files::install(root, &item.path, &item.body)?,
            Some(found) if found == wanted => {}
            Some(found) if item.class == Class::Local => {
                lines.push(format!("init: kept the project's {}", item.path));
                lock.set(entry(item, found));
                continue;
            }
            Some(_) if matches!(item.body, Body::Link(_)) => {
                if let Body::Link(target) = &item.body {
                    lines.push(files::kept_real_path_line(root, "init", &item.path, target));
                }
            }
            Some(_) => {
                let copy = format!("{}{NEW_SUFFIX}", item.path);
                if let Body::Bytes(_) = item.body {
                    files::install(root, &copy, &item.body)?;
                }
                lines.push(format!(
                    "init: kept the project's {}; the template copy is {copy}",
                    item.path
                ));
            }
        }
        lock.set(entry(item, wanted));
    }
    for path in files::merged_paths(items) {
        let parts: Vec<&Item> = items
            .iter()
            .filter(|item| item.class == Class::Merged && item.path == path)
            .collect();
        let sources: Vec<&str> = parts.iter().map(|item| item.source.as_str()).collect();
        // A file that is no readable text (not UTF-8, a link, unreadable) is the project's:
        // read as missing, it would be replaced by the fragments alone.
        let current = match files::read_merged(root, &path) {
            files::Current::Missing => None,
            files::Current::Text(text) => Some(text),
            files::Current::Unreadable => {
                let text = files::merged_text(&path, None, &parts)?;
                let copy = format!("{path}{NEW_SUFFIX}");
                files::install(root, &copy, &Body::Bytes(text.clone().into_bytes()))?;
                lines.push(format!(
                    "init: kept the project's {path}, which is no readable text file; the \
                     merged copy is {copy}"
                ));
                lock.set(Entry {
                    path: path.clone(),
                    class: Class::Merged,
                    sha256: digest(text.as_bytes()),
                    source: sources.join(" + "),
                });
                continue;
            }
        };
        let text = files::merged_text(&path, current.as_deref(), &parts)?;
        if current.as_deref() != Some(text.as_str()) {
            crate::sync::write_file(&root.join(&path), &text)?;
        }
        lock.set(Entry {
            path: path.clone(),
            class: Class::Merged,
            sha256: digest(text.as_bytes()),
            source: sources.join(" + "),
        });
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    /// A merged file `init` cannot read as text, such as one that is not UTF-8, is the
    /// project's edit: it stays byte for byte, and the merged text goes to `.harness-new`.
    #[test]
    fn an_unreadable_merged_file_is_kept() {
        let fixture = Fixture::new("install_unreadable_merged");
        let ours: &[u8] = b"/dist\n\xff\xfe not utf-8\n";
        std::fs::write(fixture.root().join(".gitignore"), ours).unwrap();
        let item = Item {
            path: ".gitignore".to_owned(),
            body: Body::Bytes(b"target/\n".to_vec()),
            class: Class::Merged,
            source: "template/.gitignore".to_owned(),
        };
        let mut lock = Lock {
            version: 1,
            template_version: "0.1.0".to_owned(),
            packs: Vec::new(),
            files: Vec::new(),
        };
        let lines = install_all(fixture.root(), &[item], &[], &mut lock).unwrap();
        assert_eq!(
            std::fs::read(fixture.root().join(".gitignore")).unwrap(),
            ours
        );
        let copy = std::fs::read_to_string(fixture.root().join(".gitignore.harness-new")).unwrap();
        assert_eq!(copy, "target/\n");
        assert!(
            lines
                .iter()
                .any(|line| line.contains(".gitignore.harness-new")),
            "{lines:?}"
        );
    }
}
