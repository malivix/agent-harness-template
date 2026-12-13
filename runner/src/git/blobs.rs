//! Read a single tree by object ID. Only requested blobs travel through the pipe.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::sync::mpsc::{self, SyncSender};

use super::{Index, command};
use crate::exit::HarnessError;

mod object_id;
mod process;
mod tree;

pub(crate) use object_id::ObjectId;
use process::{Process, RESPONSE, receive};
pub(crate) use tree::objects;

const HEADER_BYTES: u64 = 128;
const BLOB_BYTES: u64 = 128 * 1024 * 1024;

type Request = (ObjectId, SyncSender<Result<String, HarnessError>>);

fn fault(reason: &str) -> HarnessError {
    HarnessError::Environment {
        what: format!("git-inventory: {reason}"),
        install: "check `git ls-tree -r <base>` and `git fsck`, then retry in a clean checkout"
            .to_owned(),
    }
}

fn io_fault(error: &std::io::Error) -> HarnessError {
    fault(&format!("Git pipe failed: {error}"))
}

/// One Git process per inventory. At most one blob is in flight.
#[derive(Debug)]
pub(crate) struct Blobs {
    requests: SyncSender<Request>,
    process: Process<()>,
}

impl Blobs {
    pub(crate) fn open(root: &Path) -> Result<Self, HarnessError> {
        let (requests, incoming) = mpsc::sync_channel::<Request>(1);
        let process = Process::start(
            command(root, Index::Drop).args(["cat-file", "--batch"]),
            move |mut input, output| {
                let mut reader = BufReader::new(output);
                loop {
                    let (id, reply) = match incoming.recv_timeout(RESPONSE) {
                        Ok(request) => request,
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            return Err(fault("idle inventory timed out"));
                        }
                    };
                    let result = writeln!(input, "{}", id.as_str())
                        .map_err(|error| io_fault(&error))
                        .and_then(|()| read_blob(&mut reader, id.as_str()));
                    let failed = result.is_err();
                    if reply.try_send(result).is_err() || failed {
                        return Err(fault("incomplete blob exchange"));
                    }
                }
                drop(input);
                expect_end(&mut reader)
            },
        )?;
        Ok(Self { requests, process })
    }

    pub(crate) fn text(&self, id: &ObjectId) -> Result<String, HarnessError> {
        let (reply, result) = mpsc::sync_channel(1);
        self.requests
            .try_send((id.clone(), reply))
            .map_err(|error| fault(&format!("cannot request blob: {error}")))?;
        receive(&result, RESPONSE)
    }

    pub(crate) fn finish(self) -> Result<(), HarnessError> {
        drop(self.requests);
        self.process.finish(RESPONSE)
    }
}

fn expect_end(input: &mut impl BufRead) -> Result<(), HarnessError> {
    if !input
        .fill_buf()
        .map_err(|error| io_fault(&error))?
        .is_empty()
    {
        return Err(fault("extra bytes after the final Git blob"));
    }
    Ok(())
}

fn read_blob(input: &mut impl BufRead, id: &str) -> Result<String, HarnessError> {
    let mut header = String::new();
    input
        .take(HEADER_BYTES)
        .read_line(&mut header)
        .map_err(|error| io_fault(&error))?;
    let size = header
        .strip_prefix(id)
        .and_then(|tail| tail.strip_prefix(" blob "))
        .and_then(|tail| tail.strip_suffix('\n'))
        .and_then(|size| size.parse::<u64>().ok())
        .ok_or_else(|| fault(&format!("missing or invalid blob header for `{id}`")))?;
    if size > BLOB_BYTES {
        return Err(fault(&format!("blob `{id}` exceeds `{BLOB_BYTES}` bytes")));
    }
    let mut bytes = Vec::new();
    let count = input
        .take(size)
        .read_to_end(&mut bytes)
        .map_err(|error| io_fault(&error))?;
    let mut end = [0];
    if count as u64 != size || input.read_exact(&mut end).is_err() || end != *b"\n" {
        return Err(fault(&format!("wrong length or separator for blob `{id}`")));
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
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

    #[test]
    fn rejects_a_large_blob_before_reading_its_payload() {
        let mut input = &b"abc blob 134217729\nremaining"[..];
        let error = read_blob(&mut input, "abc").unwrap_err();
        assert!(error.to_string().contains("exceeds"), "{error}");
        assert_eq!(input, b"remaining");
    }
}
