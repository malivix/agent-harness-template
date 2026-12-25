//! `migrations/<version>.toml` (format in `migrations/README.md`): file renames and moved keys
//! that `harness upgrade` applies before it plans, for each version above the lock's, and packs
//! that a project adopts when its lock still holds their files as template files.

use std::path::Path;

use serde::Deserialize;

use super::lock::{Class, Lock};
use super::{config, io_error, toml_text};
use crate::exit::HarnessError;
use crate::pack::render::inline;

/// One file move.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rename {
    /// The old path.
    pub from: String,
    /// The new path.
    pub to: String,
}

/// One key move inside a TOML file.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoveKey {
    /// The file, relative to the root.
    pub file: String,
    /// `<table>.<key>` now.
    pub from: String,
    /// `<table>.<key>` after.
    pub to: String,
}

/// A pack that took over template files: a project whose lock holds one of the pack's install
/// paths as a template file gets the pack, so the upgrade keeps those files.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdoptPack {
    /// The pack name, a folder of `packs/`.
    pub pack: String,
}

/// One migration file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Migration {
    /// The format version, 1.
    pub version: u32,
    /// File moves.
    #[serde(default)]
    pub rename: Vec<Rename>,
    /// Key moves.
    #[serde(default)]
    pub move_key: Vec<MoveKey>,
    /// Packs that took over template files.
    #[serde(default)]
    pub adopt_pack: Vec<AdoptPack>,
}

/// `major.minor.patch` as numbers; a part that is not a number counts as 0.
#[must_use]
pub fn version_key(text: &str) -> Vec<u64> {
    text.trim()
        .split('.')
        .map(|part| part.parse().unwrap_or(0))
        .collect()
}

/// The migrations under `dir/migrations` above `from` and at most `to`, in version order.
///
/// # Errors
///
/// Returns [`HarnessError::Config`] for an invalid migration file.
pub fn pending(dir: &Path, from: &str, to: &str) -> Result<Vec<(String, Migration)>, HarnessError> {
    let (low, high) = (version_key(from), version_key(to));
    Ok(every(dir)?
        .into_iter()
        .filter(|(version, _)| {
            let key = version_key(version);
            key > low && key <= high
        })
        .collect())
}

/// Every migration under `dir/migrations`, in version order.
fn every(dir: &Path) -> Result<Vec<(String, Migration)>, HarnessError> {
    let mut found = Vec::new();
    for entry in crate::config::entries(&dir.join("migrations"))? {
        let path = entry.path();
        let Some(version) = path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_suffix(".toml"))
        else {
            continue;
        };
        let migration: Migration = crate::config::parse_toml(&crate::config::read(&path)?, &path)?;
        let paths = migration
            .rename
            .iter()
            .flat_map(|rename| [&rename.from, &rename.to])
            .chain(migration.move_key.iter().map(|step| &step.file));
        if let Some(bad) = paths
            .into_iter()
            .find(|named| !super::lock::is_inside(named))
        {
            return Err(config(
                &path,
                format!(
                    "`{bad}` is no path inside the project; a migration path is relative, \
                     with no `..`"
                ),
            ));
        }
        if let Some(bad) = migration
            .adopt_pack
            .iter()
            .find(|step| !pack_name(&step.pack))
        {
            return Err(config(
                &path,
                format!(
                    "`{}` is no pack name; use lower-case letters, digits and `-`",
                    bad.pack
                ),
            ));
        }
        found.push((version_key(version), version.to_owned(), migration));
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(found
        .into_iter()
        .map(|(_, version, migration)| (version, migration))
        .collect())
}

fn pack_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// The packs of `[[adopt_pack]]` in any migration of the source at `dir` that the project
/// with `lock` must take: the lock holds one of the pack's install paths as a template file,
/// and the pack is not chosen yet.
///
/// Unlike a rename, an adoption does not wait for the version: it only adds a pack, so it is
/// safe to run on any upgrade, and an upgrade from a template of the same version (a commit
/// between releases) must keep the files too. Once the pack owns the files, the lock rows have
/// class `pack` and the step no longer applies. A pack cannot be removed: the lock keeps it
/// when `packs` of the project file drops it.
///
/// # Errors
///
/// Returns [`HarnessError::Config`] for an invalid migration file or pack.
pub fn adoptions(dir: &Path, packs_dir: &Path, lock: &Lock) -> Result<Vec<String>, HarnessError> {
    let mut names: Vec<String> = Vec::new();
    for (_, migration) in every(dir)? {
        for step in migration.adopt_pack {
            if lock.packs.contains(&step.pack) || names.contains(&step.pack) {
                continue;
            }
            let pack = crate::pack::load(packs_dir, &step.pack)?;
            let held = pack.files.values().any(|target| {
                let to = match target {
                    crate::pack::Target::Path(to) | crate::pack::Target::When { to, .. } => to,
                };
                lock.entry(to)
                    .is_some_and(|entry| entry.class == Class::Template)
            });
            if held {
                names.push(step.pack);
            }
        }
    }
    Ok(names)
}

/// Checks each path of `pending` before the first one is applied.
///
/// # Errors
///
/// Returns [`HarnessError::Config`] for a path that leaves the root.
pub fn check_paths(root: &Path, pending: &[(String, Migration)]) -> Result<(), HarnessError> {
    for (_, migration) in pending {
        let moves = migration
            .rename
            .iter()
            .flat_map(|step| [&step.from, &step.to]);
        for path in moves.chain(migration.move_key.iter().map(|step| &step.file)) {
            super::lock::checked_path(root, path)?;
        }
    }
    Ok(())
}

/// Applies `migration` to the project at `root` and its `lock`; the lines say what moved.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when a file cannot be moved or written.
pub fn apply(
    root: &Path,
    lock: &mut Lock,
    migration: &Migration,
) -> Result<Vec<String>, HarnessError> {
    let mut lines = Vec::new();
    for rename in &migration.rename {
        let from = super::lock::checked_path(root, &rename.from)?;
        let to = super::lock::checked_path(root, &rename.to)?;
        // `symlink_metadata`, not `exists`: a link at `to`, even a broken one, is taken, and a
        // rename must never replace it.
        if std::fs::symlink_metadata(&from).is_err() || std::fs::symlink_metadata(&to).is_ok() {
            continue;
        }
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).map_err(|error| io_error(parent, &error))?;
        }
        std::fs::rename(&from, &to).map_err(|error| io_error(&from, &error))?;
        if let Some(entry) = lock
            .files
            .iter_mut()
            .find(|entry| entry.path == rename.from)
        {
            entry.path.clone_from(&rename.to);
        }
        lines.push(format!("migrate: renamed {} to {}", rename.from, rename.to));
    }
    for step in &migration.move_key {
        if let Some(line) = move_key(root, step)? {
            lines.push(line);
        }
    }
    Ok(lines)
}

fn split(dotted: &str) -> (&str, &str) {
    dotted.rsplit_once('.').unwrap_or(("", dotted))
}

fn move_key(root: &Path, step: &MoveKey) -> Result<Option<String>, HarnessError> {
    let path = super::lock::checked_path(root, &step.file)?;
    // Never write through a link: a key move edits a real file only.
    if std::fs::symlink_metadata(&path).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return Ok(None);
    }
    let Some(text) = crate::config::present(&path, std::fs::read_to_string(&path))? else {
        return Ok(None);
    };
    let Some(text) = moved_text(&path, &text, step)? else {
        return Ok(None);
    };
    crate::sync::write_file(&path, &text)?;
    Ok(Some(format!(
        "migrate: moved {} to {} in {}",
        step.from, step.to, step.file
    )))
}

/// Check the result of project key moves before the new schema reads the old keys.
/// The same conversion runs again when the migration writes the file.
pub(crate) fn preview_project(
    root: &Path,
    pending: &[(String, Migration)],
) -> Result<Option<String>, HarnessError> {
    let file = crate::config::project::FILE;
    let mut steps = pending
        .iter()
        .flat_map(|(_, migration)| &migration.move_key)
        .filter(|step| step.file == file)
        .peekable();
    if steps.peek().is_none() {
        return Ok(None);
    }
    let path = super::lock::checked_path(root, file)?;
    if !std::fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_file()) {
        return Ok(None);
    }
    let mut text = crate::config::read(&path)?;
    for step in steps {
        if let Some(after) = moved_text(&path, &text, step)? {
            text = after;
        }
    }
    Ok(Some(text))
}

fn moved_text(path: &Path, text: &str, step: &MoveKey) -> Result<Option<String>, HarnessError> {
    let (old_table, old_key) = split(&step.from);
    let (new_table, new_key) = split(&step.to);
    let text = if old_table == new_table
        && let Some(renamed) = toml_text::rename_key(text, old_table, old_key, new_key)
    {
        renamed
    } else {
        let (text, Some(value)) = toml_text::remove_key(text, old_table, old_key) else {
            return Ok(None);
        };
        toml_text::set_key(&text, new_table, new_key, &inline(&value))
    };
    toml::from_str::<toml::Table>(&text)
        .map_err(|error| config(path, format!("the migrated file does not parse: {error}")))?;
    Ok(Some(text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    #[test]
    fn pending_picks_the_versions_between() {
        let fixture = Fixture::new("scaffold_migrations_pending");
        for version in ["0.1.0", "0.2.0", "0.10.0", "1.0.0"] {
            fixture.write(&format!("migrations/{version}.toml"), "version = 1\n");
        }
        let found = pending(fixture.root(), "0.1.0", "0.10.0").unwrap();
        let versions: Vec<&str> = found.iter().map(|(version, _)| version.as_str()).collect();
        assert_eq!(versions, ["0.2.0", "0.10.0"]);
    }

    /// A migration path outside the project is refused when the file is read, so `upgrade`
    /// never renames or writes outside the root.
    #[test]
    fn a_migration_path_outside_the_root_is_refused() {
        let fixture = Fixture::new("scaffold_migrations_outside");
        for (key, bad) in [("to", "../x.md"), ("from", "/etc/passwd")] {
            let other = if key == "to" { "from" } else { "to" };
            fixture.write(
                "migrations/0.2.0.toml",
                &format!("version = 1\n[[rename]]\n{key} = \"{bad}\"\n{other} = \"docs/a.md\"\n"),
            );
            let error = pending(fixture.root(), "0.1.0", "0.2.0").unwrap_err();
            assert!(error.to_string().contains("inside the project"), "{error}");
        }
        fixture.write(
            "migrations/0.2.0.toml",
            "version = 1\n[[move_key]]\nfile = \"../p.toml\"\nfrom = \"a.b\"\nto = \"a.c\"\n",
        );
        pending(fixture.root(), "0.1.0", "0.2.0").unwrap_err();
    }

    #[cfg(unix)]
    #[test]
    fn a_migrations_folder_that_cannot_be_read_is_an_error() {
        let fixture = Fixture::new("scaffold_migrations_unreadable");
        assert_eq!(pending(fixture.root(), "0.1.0", "0.2.0").unwrap(), []);
        std::os::unix::fs::symlink("migrations", fixture.root().join("migrations")).unwrap();
        let error = pending(fixture.root(), "0.1.0", "0.2.0").unwrap_err();
        assert!(error.to_string().contains("cannot read"), "{error}");
    }

    #[test]
    fn a_key_move_in_a_file_that_cannot_be_read_is_an_error() {
        let fixture = Fixture::new("scaffold_migrations_not_utf8");
        let step = MoveKey {
            file: "harness/a.toml".to_owned(),
            from: "a.old".to_owned(),
            to: "a.new".to_owned(),
        };
        assert_eq!(move_key(fixture.root(), &step).unwrap(), None);
        fixture.write("harness/a.toml", "");
        let bytes = b"[a]\nold = 1 # \xff\n";
        std::fs::write(fixture.root().join("harness/a.toml"), bytes).unwrap();
        let error = move_key(fixture.root(), &step).unwrap_err();
        assert!(error.to_string().contains("cannot read"), "{error}");
    }

    /// A rename never replaces a link at its target, nor follows one: `to` counts as taken
    /// when a link stands there, even a broken one.
    #[cfg(unix)]
    #[test]
    fn a_rename_onto_a_link_is_skipped() {
        let fixture = Fixture::new("scaffold_migrations_link_target");
        fixture.write("docs/old.md", "x\n");
        std::os::unix::fs::symlink("missing-target", fixture.root().join("docs/new.md")).unwrap();
        let migration: Migration = toml::from_str(
            "version = 1\n[[rename]]\nfrom = \"docs/old.md\"\nto = \"docs/new.md\"\n",
        )
        .unwrap();
        let mut lock = Lock {
            version: 1,
            template_version: "0.1.0".to_owned(),
            packs: Vec::new(),
            files: Vec::new(),
        };
        let lines = apply(fixture.root(), &mut lock, &migration).unwrap();
        assert_eq!(lines, Vec::<String>::new());
        assert!(fixture.root().join("docs/old.md").is_file());
        let link = std::fs::symlink_metadata(fixture.root().join("docs/new.md")).unwrap();
        assert!(link.file_type().is_symlink());
    }

    #[test]
    fn a_rename_and_a_key_move_apply() {
        let fixture = Fixture::new("scaffold_migrations_apply");
        fixture.write("docs/old.md", "x\n");
        fixture.write(
            "harness/project.toml",
            "[docs]\nold = \"v\" # note\n\n[paths]\nstate = \"s\"\n",
        );
        let migration: Migration = toml::from_str(
            "version = 1\n[[rename]]\nfrom = \"docs/old.md\"\nto = \"docs/new.md\"\n\
             [[move_key]]\nfile = \"harness/project.toml\"\nfrom = \"docs.old\"\nto = \"paths.new\"\n",
        )
        .unwrap();
        let mut lock = Lock {
            version: 1,
            template_version: "0.1.0".to_owned(),
            packs: Vec::new(),
            files: Vec::new(),
        };
        let lines = apply(fixture.root(), &mut lock, &migration).unwrap();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(fixture.root().join("docs/new.md").is_file());
        let text = std::fs::read_to_string(fixture.root().join("harness/project.toml")).unwrap();
        let parsed: toml::Table = toml::from_str(&text).unwrap();
        assert_eq!(parsed["paths"]["new"].as_str(), Some("v"));
        assert!(parsed["docs"].get("old").is_none());
    }
}
