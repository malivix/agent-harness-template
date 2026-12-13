//! Read a single tree by object ID. Only requested blobs travel through the pipe.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};

use super::{Index, command, environment, reject_option, resolve, run};
use crate::exit::HarnessError;

/// A private Git process for one inventory. The caller requests one blob at a time.
#[derive(Debug)]
pub(crate) struct Blobs(RefCell<Child>);

impl Blobs {
    pub(crate) fn open(root: &Path) -> Result<Self, HarnessError> {
        command(root, Index::Drop)
            .args(["cat-file", "--batch"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map(|child| Self(RefCell::new(child)))
            .map_err(|error| environment(format!("cannot start git cat-file: {error}")))
    }

    pub(crate) fn text(&self, id: &str) -> Result<String, HarnessError> {
        if !object_id(id) {
            return Err(environment("invalid Git object ID".to_owned()));
        }
        let mut child = self.0.borrow_mut();
        let Child {
            stdin: Some(input),
            stdout: Some(output),
            ..
        } = &mut *child
        else {
            return Err(environment("git cat-file has no pipe".to_owned()));
        };
        writeln!(input, "{id}").map_err(|error| environment(format!("git cat-file: {error}")))?;
        // Git waits for a new request before it writes another header.
        read_blob(&mut BufReader::new(output), id)
    }
}

impl Drop for Blobs {
    fn drop(&mut self) {
        let child = self.0.get_mut();
        // An early return can leave Git blocked writing a partial response.
        drop(child.stdin.take());
        drop(child.stdout.take());
        drop(child.wait());
    }
}

fn object_id(id: &str) -> bool {
    matches!(id.len(), 40 | 64) && id.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn read_blob(input: &mut impl BufRead, id: &str) -> Result<String, HarnessError> {
    let invalid = || environment(format!("git cat-file did not return blob {id}"));
    let mut header = String::new();
    input
        .read_line(&mut header)
        .map_err(|error| environment(format!("cannot read blob {id}: {error}")))?;
    let size = header
        .strip_prefix(id)
        .and_then(|tail| tail.strip_prefix(" blob "))
        .and_then(|tail| tail.strip_suffix('\n'))
        .and_then(|size| size.parse::<u64>().ok())
        .ok_or_else(invalid)?;
    let mut bytes = Vec::new();
    let count = input
        .take(size)
        .read_to_end(&mut bytes)
        .map_err(|error| environment(format!("cannot read blob {id}: {error}")))?;
    let mut end = [0];
    if count as u64 != size || input.read_exact(&mut end).is_err() || end != *b"\n" {
        return Err(invalid());
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Use full object IDs. Paths can contain tabs and newlines, so keep them out of the protocol.
pub(crate) fn objects(root: &Path, rev: &str) -> Result<BTreeMap<PathBuf, String>, HarnessError> {
    reject_option(rev)?;
    let sha = resolve(root, rev)?.ok_or_else(|| environment(format!("no commit for {rev}")))?;
    let output = run(root, &["ls-tree", "-r", "-z", &sha])?;
    if !output.status.success() {
        return Err(environment(format!("cannot list tree of {sha}")));
    }
    let invalid = || environment(format!("invalid git ls-tree entry for {sha}"));
    if !output.stdout.is_empty() && !output.stdout.ends_with(&[0]) {
        return Err(invalid());
    }
    let mut files = BTreeMap::new();
    for entry in output
        .stdout
        .split(|byte| *byte == 0)
        .filter(|entry| !entry.is_empty())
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
            .map_err(|error| environment(format!("invalid Git path: {error}")))?;
        let (_, id) = info
            .rsplit_once(' ')
            .filter(|(_, id)| object_id(id))
            .ok_or_else(invalid)?;
        if files.insert(PathBuf::from(path), id.to_owned()).is_some() {
            return Err(invalid());
        }
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_only_the_requested_blob_and_its_separator() {
        let mut input = &b"abc blob 3\na\0b\ndef blob 0\n\n"[..];
        assert_eq!(read_blob(&mut input, "abc").unwrap(), "a\0b");
        assert_eq!(read_blob(&mut input, "def").unwrap(), "");
        for bad in [
            "abc missing\n",
            "xyz blob 1\na\n",
            "abc tree 1\na\n",
            "abc blob 2\na\n",
            "abc blob 1\na!",
            "abc blob 7\na",
        ] {
            assert!(read_blob(&mut bad.as_bytes(), "abc").is_err(), "{bad:?}");
        }
    }
}
