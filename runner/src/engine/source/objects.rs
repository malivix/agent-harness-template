//! One Git process that gives objects by name, one after the other.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Stdio};

use super::call::{fault, stop};
use crate::engine::Limits;
use crate::engine::facts::ObjectId;
use crate::exit::HarnessError;
use crate::git::{self, partial};

/// The longest first line of an answer: a name, a type and a size.
const HEADER: u64 = 4096;

/// What the first line of an answer says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Object {
    pub(super) id: ObjectId,
    /// Its size. Above [`Limits::FILE_BYTES`] the bytes are passed over.
    pub(super) size: u64,
}

/// A commit with the parents that it names, whether the clone holds them or not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Tip {
    pub(super) id: ObjectId,
    pub(super) parents: Vec<ObjectId>,
}

/// `git cat-file --batch`. It also answers what a branch is, so names and old files need one
/// start together.
#[derive(Debug)]
pub(super) struct Objects {
    child: Child,
    /// `None` after a fault: the place in the answers is lost then, and nothing more is read.
    pipes: Option<(ChildStdin, BufReader<ChildStdout>)>,
}

impl Objects {
    pub(super) fn open(root: &Path) -> Result<Self, HarnessError> {
        let mut child = partial::offline(root)
            .args(["cat-file", "--batch"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| git::start_error(&error))?;
        let pipes = child.stdin.take().zip(child.stdout.take());
        let pipes = pipes.map(|(input, output)| (input, BufReader::with_capacity(1 << 16, output)));
        Ok(Self { child, pipes })
    }

    /// The commit that `name` means, or `None` when it means none that the clone holds.
    pub(super) fn commit(&mut self, name: &str) -> Result<Option<Tip>, HarnessError> {
        let mut text = Vec::new();
        let found = self.get(&format!("{name}^{{commit}}"), "commit", &mut text)?;
        Ok(found.map(|object| Tip {
            id: object.id,
            parents: parents(&text),
        }))
    }

    /// Puts the bytes of a file into `into`. `None` when the clone does not hold it.
    pub(super) fn file(
        &mut self,
        id: ObjectId,
        into: &mut Vec<u8>,
    ) -> Result<Option<Object>, HarnessError> {
        self.get(&id.to_string(), "blob", into)
    }

    fn get(
        &mut self,
        name: &str,
        kind: &str,
        into: &mut Vec<u8>,
    ) -> Result<Option<Object>, HarnessError> {
        into.clear();
        if name.contains('\n') {
            return Ok(None);
        }
        let Some((input, output)) = &mut self.pipes else {
            return Err(fault("git cat-file stopped earlier"));
        };
        let answer = writeln!(input, "{name}")
            .and_then(|()| input.flush())
            .and_then(|()| receive(output, name, kind, into));
        answer.map_err(|error| {
            self.pipes = None;
            fault(&format!("git cat-file gave no answer: {error}"))
        })
    }
}

impl Drop for Objects {
    fn drop(&mut self) {
        self.pipes = None;
        stop(&mut self.child);
    }
}

/// Reads one answer to its end, also when nobody wants its bytes: the next one starts there.
fn receive(
    output: &mut impl BufRead,
    name: &str,
    kind: &str,
    into: &mut Vec<u8>,
) -> std::io::Result<Option<Object>> {
    let mut line = Vec::new();
    output.by_ref().take(HEADER).read_until(b'\n', &mut line)?;
    let line = String::from_utf8_lossy(&line);
    let Some(line) = line.strip_suffix('\n') else {
        return Err(invalid("the answer is cut"));
    };
    let absent = line.strip_prefix(name).unwrap_or_default();
    if matches!(absent, " missing" | " ambiguous") {
        return Ok(None);
    }
    let mut words = line.split(' ');
    let id = words.next().and_then(ObjectId::parse);
    let is_kind = words.next() == Some(kind);
    let size = words.next().and_then(|size| size.parse::<u64>().ok());
    let (Some(id), Some(size), None) = (id, size, words.next()) else {
        return Err(invalid("the first line is not known"));
    };
    let mut bytes = output.by_ref().take(size);
    if is_kind && size <= Limits::FILE_BYTES as u64 {
        bytes.read_to_end(into)?;
    } else {
        std::io::copy(&mut bytes, &mut std::io::sink())?;
    }
    let mut end = [0];
    if bytes.limit() != 0 || output.read_exact(&mut end).is_err() || end != *b"\n" {
        return Err(invalid("the length is wrong"));
    }
    Ok(is_kind.then_some(Object { id, size }))
}

fn invalid(what: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, what)
}

/// The `parent` lines in the head of a commit.
fn parents(text: &[u8]) -> Vec<ObjectId> {
    text.split(|byte| *byte == b'\n')
        .take_while(|line| !line.is_empty())
        .filter_map(|line| line.strip_prefix(b"parent "))
        .filter_map(|id| ObjectId::parse(std::str::from_utf8(id).ok()?))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    const ID: &str = "0123456789012345678901234567890123456789";

    fn answer(text: &str) -> std::io::Result<(Option<Object>, Vec<u8>)> {
        let mut into = Vec::new();
        receive(&mut text.as_bytes(), ID, "blob", &mut into).map(|found| (found, into))
    }

    #[test]
    fn a_whole_answer_is_taken_and_a_cut_one_is_not() {
        let (found, text) = answer(&format!("{ID} blob 3\na\nb\n")).unwrap();
        assert_eq!((found.unwrap().size, text.as_slice()), (3, &b"a\nb"[..]));
        assert_eq!(answer(&format!("{ID} missing\n")).unwrap().0, None);
        assert_eq!(answer(&format!("{ID} tree 1\na\n")).unwrap().0, None);
        for cut in [
            String::new(),
            format!("{ID} blob 3"),
            format!("{ID} blob 3\na\n"),
            format!("{ID} blob 1\na"),
            format!("{ID} blob 1\nab"),
            format!("{ID} blob x\na\n"),
            "x blob 1\na\n".to_owned(),
        ] {
            assert!(answer(&cut).is_err(), "{cut:?}");
        }
    }

    #[test]
    fn the_bytes_of_a_large_file_are_passed_over() {
        let size = Limits::FILE_BYTES + 1;
        let text = format!("{ID} blob {size}\n{}\nrest", "a".repeat(size));
        let (mut input, mut into) = (text.as_bytes(), Vec::new());
        let found = receive(&mut input, ID, "blob", &mut into).unwrap();
        assert_eq!(found.unwrap().size, size as u64);
        assert_eq!((into.len(), input), (0, &b"rest"[..]));
    }

    #[test]
    fn one_process_names_commits_and_gives_files() {
        let fixture = Fixture::new("objects_of_one_process");
        fixture.git_init();
        fixture.write("a", "text");
        let first = fixture.commit("a");
        let second = fixture.commit("b");
        let blob = fixture.git(&["rev-parse", "HEAD:a"]);
        let mut objects = Objects::open(fixture.root()).unwrap();
        let tip = objects.commit("HEAD").unwrap().unwrap();
        assert_eq!(tip.id.to_string(), second);
        assert_eq!(tip.parents, [ObjectId::parse(&first).unwrap()]);
        for none in ["nope", "a b", "HEAD\nHEAD", "HEAD^2", "HEAD:a"] {
            assert_eq!(objects.commit(none).unwrap(), None, "{none:?}");
        }
        let mut text = Vec::new();
        let id = ObjectId::parse(&blob).unwrap();
        assert_eq!(objects.file(id, &mut text).unwrap().unwrap().size, 4);
        assert_eq!(text, b"text");
        assert_eq!(objects.file(tip.id, &mut text).unwrap(), None);
    }
}
