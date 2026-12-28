//! The upgrade plan (design D-3): each desired file of the new template and each file of the
//! lock gets one action. Files `harness sync` writes are left to sync; the seed files
//! (`gates.toml`, `quality.toml`, `tools.toml`, `project.toml`) are local.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::files::{self, Body, Item};
use super::install::{NEW_SUFFIX, entry};
use super::io_error;
use super::lock::{Class, Entry, Lock, digest, disk_digest};
use crate::exit::HarnessError;

mod retained;

/// What the upgrade does with one file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Action {
    /// New in the template, or missing locally.
    Add,
    /// The local file still matches its lock digest; it takes the new text.
    Update,
    /// No change.
    Keep,
    /// The local file was edited; a `.harness-new` copy goes next to it.
    SkipEdited,
    /// The file is owner class local.
    SkipLocal,
    /// Dropped from the template and unedited locally; deleted.
    Remove,
    /// Dropped from the template but edited locally; it stays.
    LeaveEdited,
    /// A retained document links to this dropped Markdown file, or a retained skill holds it. The
    /// project keeps it.
    LeaveLinked,
}

impl Action {
    /// The plan spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Update => "update",
            Self::Keep => "keep",
            Self::SkipEdited => "skip-edited",
            Self::SkipLocal => "skip-local",
            Self::Remove => "remove",
            Self::LeaveEdited => "leave-edited",
            Self::LeaveLinked => "leave-linked",
        }
    }

    /// True when the action changes the project or transfers a file out of the lock.
    #[must_use]
    pub const fn is_drift(self) -> bool {
        matches!(
            self,
            Self::Add
                | Self::Update
                | Self::SkipEdited
                | Self::Remove
                | Self::LeaveEdited
                | Self::LeaveLinked
        )
    }
}

/// One planned file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Planned {
    /// The path.
    pub path: String,
    /// The action.
    pub action: Action,
    /// The desired file; `None` for a file the template dropped.
    pub item: Option<Item>,
}

/// What the plan needs beside the files on disk.
#[derive(Clone, Debug, Default)]
pub struct Coming {
    /// The agent map as the upgrade leaves it. Its links keep a dropped file, not those of the old
    /// generated block on disk.
    pub map: Option<(PathBuf, String)>,
    /// The lines of [`SHIPPED_LOCAL`].
    pub shipped: BTreeSet<String>,
}

/// The texts that the template shipped for files of class local and no longer ships, one
/// `<first 16 characters of the digest> <path>` on a line. The lock cannot tell whether such a file
/// is unedited: it holds the digest of the project's own text.
pub const SHIPPED_LOCAL: &str = "migrations/local-files.txt";

/// The files of `lock` that no item gives any more. One of class local is dropped only while it
/// holds a text that the template shipped.
fn dropped(
    root: &Path,
    items: &[Item],
    lock: &Lock,
    coming: &Coming,
) -> Result<Vec<Planned>, HarnessError> {
    let mut out = Vec::new();
    for old in &lock.files {
        let local = old.class == Class::Local;
        let may_drop = local || matches!(old.class, Class::Template | Class::Pack);
        if !may_drop || items.iter().any(|item| item.path == old.path) {
            continue;
        }
        let Some(now) = disk_digest(root, &old.path) else {
            continue;
        };
        let row = format!("{} {}", now.get(..16).unwrap_or_default(), old.path);
        let shipped = coming.shipped.contains(&row);
        if local && !shipped {
            continue;
        }
        retained::checked_path(root, &old.path)?;
        out.push(Planned {
            path: old.path.clone(),
            action: if shipped || now == old.sha256 {
                Action::Remove
            } else {
                Action::LeaveEdited
            },
            item: None,
        });
    }
    Ok(out)
}

/// The plan for the project at `root` with `lock`, against the desired `items`.
///
/// # Errors
///
/// Returns [`HarnessError::Config`] when a TOML merge fails or a path leaves the root.
/// Returns [`HarnessError::Environment`] when the runner cannot read the project documents.
pub fn plan(
    root: &Path,
    items: &[Item],
    lock: &Lock,
    coming: &Coming,
) -> Result<Vec<Planned>, HarnessError> {
    let mut out = Vec::new();
    for item in items.iter().filter(|item| item.class != Class::Merged) {
        let found = disk_digest(root, &item.path);
        let locked = lock.entry(&item.path).map(|entry| entry.sha256.as_str());
        // The digest of a local or merged file covers the project's own text.
        let own = lock
            .entry(&item.path)
            .is_some_and(|entry| matches!(entry.class, Class::Local | Class::Merged));
        // A real file or folder where the template wants a link is the project's own: it
        // is never replaced, and it stays a local edit to settle until the link is there.
        let real_at_link = matches!(item.body, Body::Link(_))
            && std::fs::symlink_metadata(root.join(&item.path))
                .is_ok_and(|meta| !meta.file_type().is_symlink());
        let action = match (item.class, found.as_deref()) {
            (_, None) => Action::Add,
            (Class::Local, Some(_)) => Action::SkipLocal,
            (_, Some(_)) if real_at_link => Action::SkipEdited,
            (_, Some(now)) if now == item.digest() => Action::Keep,
            (_, Some(now)) if Some(now) == locked && !own => Action::Update,
            // Edited locally, and the template is what the lock recorded: nothing to settle.
            (_, Some(_)) if locked == Some(item.digest().as_str()) => Action::Keep,
            (_, Some(_)) => Action::SkipEdited,
        };
        out.push(Planned {
            path: item.path.clone(),
            action,
            item: Some(item.clone()),
        });
    }
    for path in files::merged_paths(items) {
        let parts: Vec<&Item> = items
            .iter()
            .filter(|item| item.class == Class::Merged && item.path == path)
            .collect();
        // A file that is no readable text (not UTF-8, a link, unreadable) is an edit to
        // settle: read as missing, it would be replaced by the fragments alone.
        let (current, readable) = match files::read_merged(root, &path) {
            files::Current::Missing => (None, true),
            files::Current::Text(text) => (Some(text), true),
            files::Current::Unreadable => (None, false),
        };
        let text = files::merged_text(&path, current.as_deref(), &parts)?;
        let action = if !readable {
            Action::SkipEdited
        } else if current.as_deref() == Some(text.as_str()) {
            Action::Keep
        } else {
            Action::Update
        };
        let sources: Vec<&str> = parts.iter().map(|item| item.source.as_str()).collect();
        out.push(Planned {
            path: path.clone(),
            action,
            item: Some(Item {
                path,
                body: Body::Bytes(text.into_bytes()),
                class: Class::Merged,
                source: sources.join(" + "),
            }),
        });
    }
    out.extend(dropped(root, items, lock, coming)?);
    retained::protect_all(root, &mut out, coming.map.as_ref())?;
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

/// Carries out `plan` under `root` and updates `lock`; the lines name each `.harness-new` copy.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when a file cannot be written or deleted.
/// Returns [`HarnessError::PendingCopy`] if an existing proposal cannot be reused.
pub fn apply(root: &Path, plan: &[Planned], lock: &mut Lock) -> Result<Vec<String>, HarnessError> {
    let mut lines = Vec::new();
    for step in plan {
        match (step.action, &step.item) {
            (Action::Add | Action::Update, Some(item)) => {
                files::install(root, &item.path, &item.body)?;
                lock.set(entry(item, item.digest()));
            }
            (Action::Keep, Some(item)) => lock.set(entry(item, item.digest())),
            (Action::SkipEdited, Some(item)) => {
                if let Body::Link(target) = &item.body {
                    lines.push(files::kept_real_path_line(
                        root, "upgrade", &item.path, target,
                    ));
                } else if let Body::Bytes(bytes) = &item.body {
                    let copy = format!("{}{NEW_SUFFIX}", item.path);
                    super::install::write_copy(root, &copy, bytes)?;
                    lines.push(format!("upgrade: settle {copy} into {}", item.path));
                }
                lock.set(entry(item, item.digest()));
            }
            (Action::SkipLocal, Some(item)) => {
                if lock.entry(&item.path).is_none() {
                    let found = disk_digest(root, &item.path).unwrap_or_default();
                    lock.set(entry(item, found));
                }
            }
            (Action::Remove, _) => {
                // The path comes from the lock: never delete outside the root.
                let full = retained::checked_path(root, &step.path)?;
                std::fs::remove_file(&full).map_err(|error| io_error(&full, &error))?;
                lock.files.retain(|entry| entry.path != step.path);
            }
            (Action::LeaveEdited | Action::LeaveLinked, _) => {
                lock.files.retain(|entry| entry.path != step.path);
            }
            (
                Action::Add
                | Action::Update
                | Action::Keep
                | Action::SkipEdited
                | Action::SkipLocal,
                None,
            ) => {}
        }
    }
    Ok(lines)
}

/// The lock entry of a generated file with `text`.
#[must_use]
pub fn generated(path: &str, text: &str) -> Entry {
    Entry {
        path: path.to_owned(),
        class: Class::Generated,
        sha256: digest(text.as_bytes()),
        source: "sync".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    fn lock() -> Lock {
        Lock {
            version: 1,
            template_version: "0.1.0".to_owned(),
            packs: Vec::new(),
            files: Vec::new(),
        }
    }

    /// A merged file `upgrade` cannot read as text is an edit to settle, never replaced.
    #[test]
    fn an_unreadable_merged_file_is_skipped_as_edited() {
        let fixture = Fixture::new("upgrade_unreadable_merged");
        let ours: &[u8] = b"/dist\n\xff not utf-8\n";
        std::fs::write(fixture.root().join(".gitignore"), ours).unwrap();
        let item = Item {
            path: ".gitignore".to_owned(),
            body: Body::Bytes(b"target/\n".to_vec()),
            class: Class::Merged,
            source: "template/.gitignore".to_owned(),
        };
        let mut lock = lock();
        let plan = plan(fixture.root(), &[item], &lock, &Coming::default()).unwrap();
        assert_eq!(
            plan.first().map(|step| step.action),
            Some(Action::SkipEdited)
        );
        apply(fixture.root(), &plan, &mut lock).unwrap();
        assert_eq!(
            std::fs::read(fixture.root().join(".gitignore")).unwrap(),
            ours
        );
        assert!(fixture.root().join(".gitignore.harness-new").is_file());
    }

    /// The lock holds the digest of the project's own text, so it proves no unedited copy.
    #[test]
    fn a_file_of_the_project_is_not_replaced_when_the_template_claims_it() {
        for class in [Class::Local, Class::Merged] {
            let fixture = Fixture::new("upgrade_claims_a_local_file");
            fixture.write("README.md", "# mine\n");
            let item = Item {
                path: "README.md".to_owned(),
                body: Body::Bytes(b"# template\n".to_vec()),
                class: Class::Template,
                source: "template/README.md".to_owned(),
            };
            let mut lock = lock();
            lock.set(Entry {
                class,
                ..generated("README.md", "# mine\n")
            });
            let plan = plan(fixture.root(), &[item], &lock, &Coming::default()).unwrap();
            assert_eq!(plan[0].action, Action::SkipEdited);
        }
    }

    /// A lock path that leaves the root through a folder link is never deleted by.
    #[cfg(unix)]
    #[test]
    fn a_remove_through_a_folder_link_is_refused() {
        let fixture = Fixture::new("upgrade_remove_through_link");
        let outside = Fixture::new("upgrade_remove_through_link_outside");
        outside.write("victim.md", "keep me\n");
        std::os::unix::fs::symlink(outside.root(), fixture.root().join("linked")).unwrap();
        let plan = [Planned {
            path: "linked/victim.md".to_owned(),
            action: Action::Remove,
            item: None,
        }];
        apply(fixture.root(), &plan, &mut lock()).unwrap_err();
        assert!(outside.root().join("victim.md").is_file());
    }
}

#[cfg(test)]
mod retained_tests;
