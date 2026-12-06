//! The `format` hook: runs `rustfmt` on an edited `.rs` file (harness.md section 5.2).
//!
//! The file goes to `rustfmt --edition 2024` on stdin, so rustfmt never follows `mod` lines
//! into other files. The output is written back only when rustfmt exits 0 and the text
//! changed. A path outside the worktree, a symlink and a file of another type are skipped.
//! The file is opened once and checked against its path, and rustfmt runs under a limit.
//! The output goes to a sibling temp file that is renamed over the file, so a failed write
//! never leaves the file cut short.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use super::child;
use super::child::GateOutcome;

/// What the hook did with one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Formatted {
    /// rustfmt changed the text, and the file now holds its output.
    Rewritten,
    /// The text was already formatted.
    Unchanged,
    /// The file was left alone. The text says why, on one line.
    Skipped(String),
}

/// The file the hook formats for the edit `path`, or the reason it skips the path.
///
/// `path` joins `cwd` when it is relative. The file must end in `.rs`, sit inside `worktree`
/// once `..` parts and symlinked folders resolve, and be a regular file, not a symlink.
///
/// # Errors
///
/// Returns the reason, on one line, when the hook skips the path.
pub fn target(worktree: &Path, cwd: &Path, path: &Path) -> Result<PathBuf, String> {
    let file = normalize(&cwd.join(path));
    let shown = file.display();
    if file.extension().is_none_or(|ext| ext != "rs") {
        return Err(format!("{shown} is not a .rs file"));
    }
    let meta = std::fs::symlink_metadata(&file).map_err(|e| format!("cannot read {shown}: {e}"))?;
    if !meta.file_type().is_file() {
        return Err(format!("{shown} is a symlink or not a file"));
    }
    let real_root =
        std::fs::canonicalize(worktree).map_err(|e| format!("cannot resolve the worktree: {e}"))?;
    let real_file = file
        .parent()
        .and_then(|parent| std::fs::canonicalize(parent).ok())
        .zip(file.file_name())
        .map(|(parent, name)| parent.join(name));
    match real_file {
        Some(real) if real.starts_with(&real_root) => Ok(real),
        Some(_) | None => Err(format!("{shown} is outside the worktree")),
    }
}

/// How long rustfmt may run on one file before the hook kills it.
pub const RUSTFMT_LIMIT: Duration = Duration::from_secs(30);

/// Runs `rustfmt --edition 2024` on `file` through stdin, with `worktree` as its folder so
/// it finds the worktree's config, and writes the output back when it changed.
///
/// `logs` names the scratch pair that takes rustfmt's output. It sits under `.harness/state/`,
/// never in the worktree, and is removed after.
#[must_use]
pub fn format_file(worktree: &Path, file: &Path, logs: &Path) -> Formatted {
    format_with("rustfmt", worktree, file, logs, RUSTFMT_LIMIT)
}

/// [`format_file`] with the program and the limit given, so a test can plant a hung rustfmt.
fn format_with(
    program: &str,
    worktree: &Path,
    file: &Path,
    logs: &Path,
    limit: Duration,
) -> Formatted {
    let shown = file.display();
    let mut handle = match open_regular(file) {
        Ok(handle) => handle,
        Err(reason) => return Formatted::Skipped(reason),
    };
    let mut before = Vec::new();
    if handle.read_to_end(&mut before).is_err() {
        return Formatted::Skipped(format!("cannot read {shown}"));
    }
    let after = match rustfmt(program, worktree, &handle, logs, limit) {
        Ok(Some(after)) if after.is_empty() && !before.is_empty() => {
            return Formatted::Skipped(format!("rustfmt gave no output for {shown}"));
        }
        Ok(Some(after)) => after,
        Ok(None) => return Formatted::Skipped(format!("rustfmt could not format {shown}")),
        Err(problem) => return Formatted::Skipped(problem),
    };
    if after == before {
        return Formatted::Unchanged;
    }
    match replace(file, &handle, &after) {
        Ok(()) => Formatted::Rewritten,
        Err(e) => Formatted::Skipped(format!("cannot write {shown}: {e}")),
    }
}

/// Writes `text` to a new sibling temp file and renames it over `file`, so a failed write
/// never leaves `file` cut short. The temp file takes the permissions of `handle`. The rename
/// happens only while the path still names the file that `handle` opened.
///
/// # Errors
///
/// Returns the I/O error when the temp file cannot be made or written, or the rename fails.
fn replace(file: &Path, handle: &File, text: &[u8]) -> std::io::Result<()> {
    let name = file.file_name().map_or_else(
        || std::ffi::OsString::from("file"),
        std::ffi::OsStr::to_os_string,
    );
    let mut temp_name = std::ffi::OsString::from(".");
    temp_name.push(&name);
    temp_name.push(format!(".xtask-format-{}.tmp", std::process::id()));
    let temp = file.with_file_name(temp_name);
    let written = write_temp(&temp, handle, text).and_then(|()| {
        let named = std::fs::symlink_metadata(file)?;
        if named.file_type().is_file() && same_file(&handle.metadata()?, &named) {
            std::fs::rename(&temp, file)
        } else {
            Err(std::io::Error::other("the path changed during the format"))
        }
    });
    if written.is_err() {
        let _gone = std::fs::remove_file(&temp);
    }
    written
}

/// Makes `temp` new, with the permissions of `handle`, and writes `text` to it.
fn write_temp(temp: &Path, handle: &File, text: &[u8]) -> std::io::Result<()> {
    let mut out = File::options().write(true).create_new(true).open(temp)?;
    out.set_permissions(handle.metadata()?.permissions())?;
    out.write_all(text)?;
    out.sync_all()
}

/// Opens `file` to read and write, and checks that the open handle is the regular file the
/// path names, not a symlink's target. Reads and writes then go through the handle, so a path
/// swapped after the check cannot redirect them.
///
/// # Errors
///
/// Returns one line when the path is a symlink, not a file, or cannot be opened.
fn open_regular(file: &Path) -> Result<File, String> {
    let shown = file.display();
    let refused = || format!("{shown} is a symlink or not a file");
    let handle = File::options()
        .read(true)
        .write(true)
        .open(file)
        .map_err(|e| format!("cannot open {shown}: {e}"))?;
    let opened = handle
        .metadata()
        .map_err(|e| format!("cannot read {shown}: {e}"))?;
    let named = std::fs::symlink_metadata(file).map_err(|e| format!("cannot read {shown}: {e}"))?;
    if !named.file_type().is_file() || !opened.file_type().is_file() || !same_file(&opened, &named)
    {
        return Err(refused());
    }
    Ok(handle)
}

#[cfg(unix)]
fn same_file(opened: &std::fs::Metadata, named: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    opened.dev() == named.dev() && opened.ino() == named.ino()
}

#[cfg(not(unix))]
fn same_file(_opened: &std::fs::Metadata, _named: &std::fs::Metadata) -> bool {
    true
}

/// The output of rustfmt for the text of `handle`, or `None` when rustfmt exits non-zero.
///
/// # Errors
///
/// Returns one line when rustfmt cannot start, runs past `limit`, or its output is lost.
fn rustfmt(
    program: &str,
    worktree: &Path,
    handle: &File,
    logs: &Path,
    limit: Duration,
) -> Result<Option<Vec<u8>>, String> {
    let mut input = handle
        .try_clone()
        .map_err(|e| format!("cannot hand the file to rustfmt: {e}"))?;
    input
        .seek(SeekFrom::Start(0))
        .map_err(|e| format!("cannot hand the file to rustfmt: {e}"))?;
    let mut command = child::program(
        program,
        &["--edition", "2024", "--emit", "stdout"],
        worktree,
    );
    command.stdin(input);
    let ran = child::run_limited(command, logs, limit);
    child::remove_logs(logs);
    match ran.outcome {
        GateOutcome::Exited(0) if !ran.captured => {
            Err("rustfmt output could not be saved; the file is left alone".to_owned())
        }
        GateOutcome::Exited(0) => Ok(Some(ran.stdout)),
        GateOutcome::Exited(_) => Ok(None),
        GateOutcome::FailedToStart => Err(format!("cannot start {program}")),
        GateOutcome::TimedOut => Err(format!(
            "{program} ran past the {}-second limit and was killed",
            limit.as_secs()
        )),
    }
}

/// Removes `.` parts, and each `..` part with the part before it. A `..` at the root stays at
/// the root, as the file system reads it.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(_) | Component::RootDir | Component::Normal(_) => {
                out.push(component.as_os_str());
            }
            Component::CurDir => {}
            Component::ParentDir => {
                let popped =
                    matches!(out.components().next_back(), Some(Component::Normal(_))) && out.pop();
                if !popped && !out.has_root() {
                    out.push(component.as_os_str());
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_refuses_other_extensions() {
        let root = Path::new("/r");
        let err = target(root, root, Path::new("a.toml")).unwrap_err();
        let shown = normalize(&root.join("a.toml"));
        assert_eq!(err, format!("{} is not a .rs file", shown.display()));
    }

    /// A fresh folder under `target/hook-fixtures/`.
    fn fixture(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/hook-fixtures")
            .join(name);
        if dir.exists() {
            std::fs::remove_dir_all(&dir).unwrap();
        }
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::canonicalize(dir).unwrap()
    }

    /// A path swapped for a symlink after `target` checked it is refused again on open.
    #[cfg(unix)]
    #[test]
    fn format_file_refuses_a_symlink() {
        let dir = fixture("format-symlink");
        let real = dir.join("real.rs");
        std::fs::write(&real, "fn  a(){}\n").unwrap();
        let link = dir.join("link.rs");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let done = format_file(&dir, &link, &dir.join("logs"));
        assert_eq!(
            done,
            Formatted::Skipped(format!("{} is a symlink or not a file", link.display()))
        );
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "fn  a(){}\n");
    }

    /// A rustfmt that never ends is killed at the limit, and the file is left alone.
    #[cfg(unix)]
    #[test]
    fn format_file_kills_a_hung_rustfmt() {
        use std::os::unix::fs::PermissionsExt;
        let dir = fixture("format-hung-rustfmt");
        let fake = dir.join("rustfmt");
        std::fs::write(&fake, "#!/bin/sh\nexec sleep 30\n").unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let file = dir.join("a.rs");
        std::fs::write(&file, "fn  a(){}\n").unwrap();
        let logs = dir.join("logs");
        let program = fake.to_str().unwrap();
        let done = format_with(program, &dir, &file, &logs, Duration::ZERO);
        assert_eq!(
            done,
            Formatted::Skipped(format!(
                "{program} ran past the 0-second limit and was killed"
            ))
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "fn  a(){}\n");
        assert!(!dir.join("logs.stdout").exists());
    }

    /// A rustfmt that prints new text, so a test sees the write path without the real rustfmt.
    #[cfg(unix)]
    fn fake_rustfmt(dir: &Path) -> String {
        use std::os::unix::fs::PermissionsExt;
        let fake = dir.join("rustfmt");
        std::fs::write(&fake, "#!/bin/sh\ncat >/dev/null\nprintf 'fn a() {}\\n'\n").unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        fake.to_str().unwrap().to_owned()
    }

    /// A rewrite keeps the file's mode and leaves no temp file behind.
    #[cfg(unix)]
    #[test]
    fn format_file_rewrites_through_a_temp_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = fixture("format-temp-rename");
        let program = fake_rustfmt(&dir);
        let file = dir.join("a.rs");
        std::fs::write(&file, "fn  a(){}\n").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640)).unwrap();
        let done = format_with(&program, &dir, &file, &dir.join("logs"), RUSTFMT_LIMIT);
        assert_eq!(done, Formatted::Rewritten);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "fn a() {}\n");
        let mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o640);
        let left: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(left.is_empty(), "{left:?}");
    }

    /// When the temp file cannot be made, the write fails and the file keeps its text.
    #[cfg(unix)]
    #[test]
    fn format_file_keeps_the_text_when_the_write_fails() {
        use std::os::unix::fs::PermissionsExt;
        let dir = fixture("format-write-fails");
        let program = fake_rustfmt(&dir);
        let src = dir.join("src");
        std::fs::create_dir(&src).unwrap();
        let file = src.join("a.rs");
        std::fs::write(&file, "fn  a(){}\n").unwrap();
        std::fs::set_permissions(&src, std::fs::Permissions::from_mode(0o555)).unwrap();
        let done = format_with(&program, &dir, &file, &dir.join("logs"), RUSTFMT_LIMIT);
        std::fs::set_permissions(&src, std::fs::Permissions::from_mode(0o755)).unwrap();
        let Formatted::Skipped(reason) = done else {
            panic!("expected a skip, got {done:?}");
        };
        assert!(
            reason.starts_with(&format!("cannot write {}: ", file.display())),
            "{reason}"
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "fn  a(){}\n");
    }

    #[test]
    fn target_refuses_a_missing_file() {
        let root = Path::new("/r");
        let err = target(root, root, Path::new("no/a.rs")).unwrap_err();
        let shown = normalize(&root.join("no").join("a.rs"));
        assert!(
            err.starts_with(&format!("cannot read {}: ", shown.display())),
            "{err}"
        );
    }

    #[test]
    fn planted_format_outside_worktree() {
        let dir = fixture("planted-format");
        let worktree = dir.join("wt");
        std::fs::create_dir_all(worktree.join(".git")).unwrap();
        std::fs::write(dir.join("outside.rs"), "fn  a(){}\n").unwrap();
        let err = target(&worktree, &worktree, Path::new("../outside.rs")).unwrap_err();
        assert!(err.ends_with("is outside the worktree"), "{err}");
    }
}
