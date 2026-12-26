//! Files of the ledger with one JSON record on each line.

use std::fs::OpenOptions;
use std::io::{self, ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::Serialize;
use serde::de::DeserializeOwned;

use super::super::{FOLDER, environment, is_torn};
use crate::exit::HarnessError;
use crate::verify::cancellation::{Lock, wait_for_lock};

/// Adds `records` to the file `name` of the ledger at `root`, all of them in one write.
pub(super) fn add<T: Serialize>(
    root: &Path,
    name: &str,
    records: &[T],
) -> Result<(), HarnessError> {
    if records.is_empty() {
        return Ok(());
    }
    let mut text = String::new();
    for record in records {
        let line = serde_json::to_string(record)
            .map_err(|error| environment(format!("cannot encode a ledger record: {error}")))?;
        text.push_str(&line);
        text.push('\n');
    }
    // The ledger can be in another checkout than the one that the command checked.
    crate::own_paths::check(root)?;
    let path = root.join(FOLDER).join(name);
    append(&path, &text).map_err(|error| failed("write", &path, &error))
}

fn append(path: &Path, text: &str) -> io::Result<()> {
    let folder = path.parent().unwrap_or(path);
    std::fs::create_dir_all(folder)?;
    let ignore = folder.join(".gitignore");
    if !ignore.exists() {
        std::fs::write(&ignore, "*\n")?;
    }
    let mut options = OpenOptions::new();
    let options = options.create(true).append(true);
    let lock = options.open(folder.join("ledger.lock"))?;
    wait_for_lock(&lock, Lock::Ledger(Instant::now()))?;
    // A run that was killed can leave half a line.
    let start = if is_torn(path)? { "\n" } else { "" };
    let text = format!("{start}{text}");
    options.open(path)?.write_all(text.as_bytes())
}

/// The records of the file `name`, oldest first. No file is no record. A line that a killed run
/// left, or that a later runner wrote in another form, is passed over.
///
/// # Errors
///
/// When the file cannot be read, or has lines and none of them is a record.
pub(super) fn read<T: DeserializeOwned>(root: &Path, name: &str) -> Result<Vec<T>, HarnessError> {
    let path: PathBuf = root.join(FOLDER).join(name);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(failed("read", &path, &error)),
    };
    let lines = bytes.split(|byte| *byte == b'\n');
    let mut lines = lines.filter(|line| !line.is_empty()).peekable();
    let has_lines = lines.peek().is_some();
    let records: Vec<T> = lines
        .filter_map(|line| serde_json::from_slice(line).ok())
        .collect();
    if has_lines && records.is_empty() {
        return Err(environment(format!("{} has no record", path.display())));
    }
    Ok(records)
}

fn failed(what: &str, path: &Path, error: &io::Error) -> HarnessError {
    environment(format!("cannot {what} {}: {error}", path.display()))
}
