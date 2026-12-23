//! Use full object IDs. Paths can contain tabs and newlines, so keep them out of the protocol.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use super::process::{Process, RESPONSE};
use super::{ObjectId, fault, io_fault};
use crate::exit::HarnessError;
use crate::git::{Index, command, reject_option};

const TREE_BYTES: u64 = 256 * 1024 * 1024;

/// Take the paths and IDs of the files from the same Git tree walk. A submodule is no file, and
/// this repository has no object for its ID.
pub(crate) fn objects(root: &Path, rev: &str) -> Result<BTreeMap<PathBuf, ObjectId>, HarnessError> {
    reject_option(rev)?;
    let tree = Process::start(
        command(root, Index::Drop).args(["ls-tree", "-r", "-z", rev, "--"]),
        |input, output| {
            drop(input);
            let mut bytes = Vec::new();
            if output
                .take(TREE_BYTES + 1)
                .read_to_end(&mut bytes)
                .map_err(|error| io_fault(&error))? as u64
                > TREE_BYTES
            {
                return Err(fault(&format!("tree listing exceeds `{TREE_BYTES}` bytes")));
            }
            Ok(bytes)
        },
    )?
    .finish(RESPONSE)?;
    let invalid = || fault(&format!("invalid tree entry for `{rev}`"));
    if !tree.is_empty() && !tree.ends_with(&[0]) {
        return Err(invalid());
    }
    let mut files = BTreeMap::new();
    for entry in tree
        .split(|byte| *byte == 0)
        .filter(|entry| !entry.is_empty() && !entry.starts_with(b"160000 "))
    {
        let mut fields = entry.splitn(2, |byte| *byte == b'\t');
        let info = fields
            .next()
            .and_then(|part| std::str::from_utf8(part).ok())
            .ok_or_else(invalid)?;
        let raw = fields
            .next()
            .filter(|name| !name.is_empty())
            .ok_or_else(invalid)?;
        #[cfg(unix)]
        let path = <std::ffi::OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(raw);
        #[cfg(not(unix))]
        let path = std::str::from_utf8(raw)
            .map_err(|error| fault(&format!("invalid Git path: {error}")))?;
        let id = info
            .rsplit_once(' ')
            .and_then(|(_, id)| ObjectId::parse(id))
            .ok_or_else(invalid)?;
        if files.insert(PathBuf::from(path), id).is_some() {
            return Err(invalid());
        }
    }
    Ok(files)
}
