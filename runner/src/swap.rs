//! Replaces a file in one rename, so a reader sees the old file or the new one, never a part
//! of either.

use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};

use crate::exit::HarnessError;

/// The temp file beside `dest`: `.<name>.new-<process id>`.
fn temp_of(dest: &Path) -> PathBuf {
    let name = dest
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    dest.with_file_name(format!(".{name}.new-{}", std::process::id()))
}

/// Whether the bytes must be on the disk before the rename.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flush {
    /// A power loss must not leave an empty file or a partial record.
    First,
    /// Only for a new file in a debug build, see [`replace_kept`].
    Skip,
}

/// Writes a new file beside `dest` through `write`, syncs it to disk, then renames it over
/// `dest`.
///
/// The temp file is created new, so a file or link that already holds its name is an error
/// and is never written through. `install` is the hint of the error. When the temp file
/// already exists, the hint names it instead.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when the temp file cannot be created, written,
/// synced or renamed. A temp file that cannot be removed after a failure is named too.
pub fn replace_file(
    dest: &Path,
    install: &str,
    write: impl FnOnce(&mut File) -> std::io::Result<()>,
) -> Result<(), HarnessError> {
    replace_file_after((dest, &temp_of(dest)), install, Flush::First, write, || {
        Ok(())
    })
}

/// [`replace_file`] with `bytes`, keeping the permissions of the file at `dest`.
///
/// A debug build does not sync a file that is new at `dest`: one flush takes about 5 ms on macOS,
/// and the tests write many projects. A release build always syncs. `init`, `sync` and `upgrade`
/// take an empty file for the project's own text, so they would never repair it.
///
/// # Errors
///
/// The errors of [`replace_file`].
pub fn replace_kept(dest: &Path, bytes: &[u8]) -> Result<(), HarnessError> {
    use std::io::Write as _;

    let kept = std::fs::metadata(dest).ok().map(|meta| meta.permissions());
    if kept.as_ref().is_some_and(std::fs::Permissions::readonly) {
        return Err(HarnessError::Environment {
            what: format!("{} is read-only", dest.display()),
            install: "allow yourself to write it, then run this again".to_owned(),
        });
    }
    let flush = if kept.is_some() || !cfg!(debug_assertions) {
        Flush::First
    } else {
        Flush::Skip
    };
    let write = |file: &mut File| {
        file.write_all(bytes)?;
        kept.map_or(Ok(()), |mode| file.set_permissions(mode))
    };
    let hint = "check the folder permissions";
    replace_file_after((dest, &temp_of(dest)), hint, flush, write, || Ok(()))
}

/// Buffer the small writes from the JSON encoder. Flush before syncing
/// so a short write cannot leave a partial record under the final name.
pub(crate) fn replace_json_after(
    dest: &Path,
    install: &str,
    value: &impl serde::Serialize,
    before_publish: impl FnOnce() -> Result<(), HarnessError>,
) -> Result<(), HarnessError> {
    use std::io::Write as _;

    // A container can restart with the same PID after a crash. Never
    // reuse or remove a previous writer's partial record.
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temp = temp_of(dest).with_added_extension(stamp.to_string());
    replace_file_after(
        (dest, &temp),
        install,
        Flush::First,
        |file| {
            let mut writer = std::io::BufWriter::new(file);
            serde_json::to_writer_pretty(&mut writer, value)?;
            writer.write_all(b"\n")?;
            writer.flush()
        },
        before_publish,
    )
}

/// Prepare and sync the bytes first. Publish them only after the caller
/// has saved the evidence that permits this replacement.
fn replace_file_after(
    (dest, temp): (&Path, &Path),
    install: &str,
    flush: Flush,
    write: impl FnOnce(&mut File) -> std::io::Result<()>,
    before_publish: impl FnOnce() -> Result<(), HarnessError>,
) -> Result<(), HarnessError> {
    let problem = |error: &std::io::Error| HarnessError::Environment {
        what: format!("cannot write {}: {error}", dest.display()),
        install: install.to_owned(),
    };
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(temp)
        .map_err(|error| {
            let mut failure = problem(&error);
            // A crash can leave the temp file, and a later run with the same process id then
            // stops here. The hint names the file, so the owner knows what to remove.
            if error.kind() == std::io::ErrorKind::AlreadyExists
                && let HarnessError::Environment { install: hint, .. } = &mut failure
            {
                *hint = format!(
                    "{} is left from an earlier run; remove it if no other run is writing, \
                     then retry",
                    temp.display()
                );
            }
            failure
        })?;
    let prepared = write(&mut file).and_then(|()| match flush {
        Flush::First => file.sync_all(),
        Flush::Skip => Ok(()),
    });
    drop(file);
    let published = prepared
        .map_err(|error| problem(&error))
        .and_then(|()| before_publish())
        .and_then(|()| std::fs::rename(temp, dest).map_err(|error| problem(&error)));
    let Err(mut failure) = published else {
        return Ok(());
    };
    // This call made the temp file, so it removes it. One that stays is named in the error.
    if let Err(left) = std::fs::remove_file(temp)
        && left.kind() != std::io::ErrorKind::NotFound
        && let HarnessError::Environment { what, .. } = &mut failure
    {
        *what = format!("{what}; {} remains: {left}", temp.display());
    }
    Err(failure)
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::*;
    use crate::fixture::Fixture;

    #[test]
    fn writes_new_text() {
        let fixture = Fixture::new("swap_writes_new_text");
        let dest = fixture.root().join("a.txt");
        fixture.write("a.txt", "old\n");
        replace_file(&dest, "hint", |file| file.write_all(b"new\n")).unwrap();
        assert_eq!(std::fs::read_to_string(&dest).unwrap(), "new\n");
        assert!(!temp_of(&dest).exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_kept_file_keeps_its_permissions() {
        use std::os::unix::fs::PermissionsExt as _;
        let fixture = Fixture::new("swap_a_kept_file_keeps_its_permissions");
        fixture.write("run.sh", "old");
        let path = fixture.root().join("run.sh");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o750)).unwrap();
        replace_kept(&path, b"new").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o750);
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o440)).unwrap();
        assert!(replace_kept(&path, b"newer").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
    }

    #[test]
    fn failed_write_keeps_old_file() {
        let fixture = Fixture::new("swap_failed_write_keeps_old_file");
        let dest = fixture.root().join("a.txt");
        fixture.write("a.txt", "old\n");
        let result = replace_file(&dest, "hint", |_| Err(std::io::Error::other("full disk")));
        match result {
            Err(HarnessError::Environment { what, install }) => {
                assert!(what.contains("cannot write"), "{what}");
                assert!(what.contains("full disk"), "{what}");
                assert_eq!(install, "hint");
            }
            other => panic!("expected an environment error, got {other:?}"),
        }
        assert_eq!(std::fs::read_to_string(&dest).unwrap(), "old\n");
        assert!(!temp_of(&dest).exists());
    }

    #[test]
    fn existing_temp_is_left_alone() {
        let fixture = Fixture::new("swap_existing_temp_is_left_alone");
        let dest = fixture.root().join("a.txt");
        let temp = temp_of(&dest);
        std::fs::write(&temp, "planted\n").unwrap();
        let result = replace_file(&dest, "hint", |file| file.write_all(b"new\n"));
        match result {
            Err(HarnessError::Environment { what, .. }) => {
                assert!(what.contains("cannot write"), "{what}");
            }
            other => panic!("expected an environment error, got {other:?}"),
        }
        assert_eq!(std::fs::read_to_string(&temp).unwrap(), "planted\n");
        assert!(!dest.exists());
    }

    #[test]
    fn existing_temp_is_named_in_hint() {
        let fixture = Fixture::new("swap_existing_temp_is_named_in_hint");
        let dest = fixture.root().join("a.txt");
        let temp = temp_of(&dest);
        std::fs::write(&temp, "left by a crash\n").unwrap();
        let result = replace_file(&dest, "hint", |file| file.write_all(b"new\n"));
        match result {
            Err(HarnessError::Environment { install, .. }) => assert_eq!(
                install,
                format!(
                    "{} is left from an earlier run; remove it if no other run is writing, \
                     then retry",
                    temp.display()
                )
            ),
            other => panic!("expected an environment error, got {other:?}"),
        }
        assert_eq!(std::fs::read_to_string(&temp).unwrap(), "left by a crash\n");
        assert!(!dest.exists());
    }
}
