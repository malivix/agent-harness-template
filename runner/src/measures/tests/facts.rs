//! What is written down of a file while it is read, and how the rows get it back.
//!
//! A file on both sides gets few notes: nobody compares it with itself.

use super::super::UnitName;
use super::super::changed::is_changed;
use super::reader::{Block, Detail, Role, blocks};
use super::strict;
use super::words::{self, Reach};
use super::{NAME, View};
use crate::engine::Notes;
use crate::engine::answer::Reason;
use crate::engine::facts::{
    FileId, FileRecord, FileText, NameId, Note, PathClass, SourceFile, SourceLanguage, TokenKind,
};

/// How many characters of a check a finding shows.
const SHOWN: usize = 120;

/// The first note of a file with test code: how many tests it has. Its line is 1 when the file
/// has all notes.
const FILE: u16 = 0;
/// A block, before all notes on it. The value holds its flags and the number of its checks.
const BLOCK: u16 = 1;
/// The hash of the body of a test.
const BODY: u16 = 2;
/// A check, with its [`strict`] key.
pub(super) const CHECK: u16 = 3;
/// A skip. The value is its reach.
pub(super) const SKIP: u16 = 4;
/// A call of a test or a helper in which nothing can fail by itself. The value is 1 when the
/// function can stand in another folder.
pub(super) const CALL: u16 = 5;
/// How many of the next blocks stand in a group with a skip.
const INSIDE: u16 = 6;
/// A name in product code by which it can tell that a test runs.
const RUNNER: u16 = 7;
/// The name of something that a test of a changed file calls. The value is 1 when a call stands
/// outside of the checks.
pub(super) const USE: u16 = 8;

/// The values of a skip.
pub(super) const SOMETIMES: i64 = 0;
pub(super) const ALWAYS: i64 = 1;
pub(super) const OTHERS: i64 = 2;

const IS_TEST: i64 = 1;
const IS_GROUP: i64 = 2;
const CAN_FAIL: i64 = 4;
/// The number of checks stands above these flags.
const FLAG_BITS: u32 = 3;

/// Writes down what stands in `file`.
pub(super) fn note(file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    let is_whole = is_changed(file.file);
    let detail = if is_whole {
        Detail::Bodies
    } else {
        Detail::Short
    };
    if is_whole && file.file.class == PathClass::Product {
        add_runner_names(file, notes)?;
    }
    let found = blocks(file, detail);
    if found.is_empty() {
        return Ok(());
    }
    let line = |token: u32| {
        let start = file.tokens.start.get(token as usize);
        file.tokens.line_of(start.copied().unwrap_or_default())
    };
    let tests = found
        .iter()
        .filter(|block| block.role == Role::Test)
        .count();
    notes.add(FILE, u32::from(is_whole), None, number(tests))?;
    for (at, block) in found.iter().enumerate() {
        let can_help = block.can_fail || !block.calls.is_empty();
        let is_named = block.role != Role::Test || has_functions(file.language);
        let is_helper = block.role != Role::Group && is_named && can_help;
        let is_open = block.role == Role::Test && !block.can_fail;
        if !is_whole && !is_helper && !is_open && block.skips.is_empty() {
            continue;
        }
        let role = match block.role {
            Role::Helper => 0,
            Role::Test => IS_TEST,
            Role::Group => IS_GROUP,
        };
        let flags = role | if block.can_fail { CAN_FAIL } else { 0 };
        let value = flags | number(block.checks.len()) << FLAG_BITS;
        notes.add(BLOCK, line(block.span.0), Some(&block.name), value)?;
        if is_whole {
            add_checks(block, (line, file.language), notes)?;
        }
        for (skip, token) in &block.skips {
            let reach = match skip.reach {
                Reach::Sometimes => SOMETIMES,
                Reach::Always => ALWAYS,
                Reach::Others => OTHERS,
            };
            notes.add(SKIP, line(*token), Some(&skip.text), reach)?;
        }
        if block.role == Role::Group && !block.skips.is_empty() {
            // The blocks have the order of the text.
            let end = found.partition_point(|own| own.span.0 <= block.span.1);
            notes.add(INSIDE, 0, None, number(end.saturating_sub(at + 1)))?;
        }
        for call in block.calls.iter().filter(|_| !block.can_fail) {
            notes.add(CALL, 0, Some(call.name), i64::from(call.is_far))?;
        }
    }
    Ok(())
}

/// True where a test is a function that others can call. In JavaScript its name is a title.
pub(super) fn has_functions(language: SourceLanguage) -> bool {
    match language {
        SourceLanguage::Rust | SourceLanguage::Python | SourceLanguage::Go => true,
        SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => false,
    }
}

fn add_checks(
    block: &Block<'_>,
    (line, language): (impl Fn(u32) -> u32, SourceLanguage),
    notes: &mut Notes<'_>,
) -> Result<(), Reason> {
    if block.role == Role::Test {
        notes.add(BODY, 0, None, hash(&block.body))?;
    }
    for (text, token) in &block.checks {
        let shown: String = text.chars().take(SHOWN).collect();
        notes.add(
            CHECK,
            line(*token),
            Some(&shown),
            strict::of(text, language).key(hash(text)),
        )?;
    }
    for (name, is_outside) in &block.uses {
        notes.add(USE, 0, Some(name), i64::from(*is_outside))?;
    }
    Ok(())
}

/// Finds `PYTEST_CURRENT_TEST`, `cfg!(test)`, `#[cfg(not(test))]`, `"pytest" in sys.modules`,
/// `testing.Testing()` and `NODE_ENV === "test"`.
fn add_runner_names(file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    let text = |at: usize| {
        let token = u32::try_from(at).unwrap_or(u32::MAX);
        file.tokens.text(token, file.text)
    };
    let is_quoted = |own: &[u8], word: &str| {
        own.len() == word.len() + 2 && own.get(1..=word.len()) == Some(word.as_bytes())
    };
    let count = file.tokens.len();
    for (at, kind) in file.tokens.kind.iter().enumerate() {
        if !matches!(kind, TokenKind::Name | TokenKind::Text) {
            continue;
        }
        let own = text(at);
        let next = |by: usize| if at + by < count { text(at + by) } else { &[] };
        let before = |by: usize| at.checked_sub(by).map_or(&[] as &[u8], &text);
        let named = words::RUNNER_NAMES
            .iter()
            .find(|name| own == name.as_bytes() || is_quoted(own, name));
        let name = match own {
            b"cfg" if next(1) == b"!" && next(3) == b"test" && next(4) == b")" => {
                Some("cfg!(test)")
            }
            b"cfg" if next(2) == b"not" && next(4) == b"test" && next(5) == b")" => {
                Some("cfg(not(test))")
            }
            b"testing" if next(1) == b"." && next(2) == b"Testing" => Some("testing.Testing()"),
            _ if is_quoted(own, "pytest") && next(1) == b"in" && next(2) == b"sys" => {
                Some("\"pytest\" in sys.modules")
            }
            _ if own == b"NODE_ENV" || is_quoted(own, "NODE_ENV") => {
                // `process.env.NODE_ENV` or `process.env["NODE_ENV"]`, on either side.
                let after = usize::from(next(1) == b"]") + 1;
                let is_compared = |sign: &[u8]| sign.starts_with(b"==") || sign.starts_with(b"!=");
                let is_left = is_compared(next(after)) && is_quoted(next(after + 1), "test");
                let is_right = is_compared(before(5)) && is_quoted(before(6), "test");
                (is_left || is_right).then_some("NODE_ENV === \"test\"")
            }
            _ => named.copied(),
        };
        if let Some(name) = name {
            let start = file.tokens.start[at];
            notes.add(RUNNER, file.tokens.line_of(start), Some(name), 0)?;
        }
    }
    Ok(())
}

/// The names in a changed product file by which it can tell that a test runs, with their lines.
pub(super) fn runner_names(record: &FileRecord) -> impl Iterator<Item = (NameId, u32)> {
    let own = record.notes_of(UnitName(NAME)).iter();
    let own = own.filter(|note| note.kind == RUNNER);
    own.filter_map(|note| Some((note.name?, note.line)))
}

fn number(count: usize) -> i64 {
    i64::try_from(count).unwrap_or(i64::MAX >> FLAG_BITS)
}

fn hash(text: &str) -> i64 {
    let digest = crate::sha256::digest(text.as_bytes());
    let first = digest.first_chunk::<8>();
    first.map_or(0, |first| i64::from_le_bytes(*first))
}

/// A test, a group of tests, a function in test code, or the top of a test file with the name "".
#[derive(Clone, Copy, Debug)]
pub(super) struct Seen<'a> {
    pub(super) name: NameId,
    pub(super) line: u32,
    pub(super) role: Role,
    pub(super) can_fail: bool,
    pub(super) checks: u64,
    pub(super) notes: &'a [Note],
}

impl<'a> Seen<'a> {
    pub(super) fn of(self, kind: u16) -> impl Iterator<Item = &'a Note> {
        self.notes.iter().filter(move |note| note.kind == kind)
    }

    /// The hash of its body. Only a test of a whole file has one.
    pub(super) fn body(self) -> Option<i64> {
        self.of(BODY).next().map(|note| note.value)
    }

    /// How many of the next blocks stand in it. Only a group with a skip knows it.
    pub(super) fn inside(self) -> usize {
        let count = self.of(INSIDE).next().map(|note| note.value);
        count.map_or(0, |count| usize::try_from(count).unwrap_or(0))
    }
}

/// What a file has.
#[derive(Debug)]
pub(super) struct SeenFile<'a> {
    pub(super) id: FileId,
    pub(super) file: &'a SourceFile,
    pub(super) tests: u64,
    /// It has all notes.
    pub(super) is_whole: bool,
    pub(super) blocks: Vec<Seen<'a>>,
}

/// The files with test code on one side.
pub(super) fn files<'a>(
    view: &View<'a>,
    records: &'a [std::sync::Arc<FileRecord>],
) -> Result<Vec<SeenFile<'a>>, Reason> {
    let mut all = Vec::new();
    for record in records {
        view.work().draw(1 + record.notes.len() as u64)?;
        let own = record.notes_of(UnitName(NAME));
        // The notes on product code come first.
        let own = &own[own.partition_point(|note| note.kind == RUNNER)..];
        let Some((head, rest)) = own.split_first() else {
            continue;
        };
        let Some(file) = view.sources().file(record.file) else {
            continue;
        };
        let groups = rest.chunk_by(|_, next| next.kind != BLOCK);
        let blocks = groups.filter_map(|group| {
            let (block, notes) = group.split_first()?;
            Some(Seen {
                name: block.name?,
                line: block.line,
                role: match block.value & (IS_TEST | IS_GROUP) {
                    IS_TEST => Role::Test,
                    IS_GROUP => Role::Group,
                    _ => Role::Helper,
                },
                can_fail: block.value & CAN_FAIL != 0,
                checks: u64::try_from(block.value >> FLAG_BITS).unwrap_or(0),
                notes,
            })
        });
        all.push(SeenFile {
            id: record.file,
            file,
            tests: u64::try_from(head.value).unwrap_or(0),
            is_whole: head.line == 1,
            blocks: blocks.collect(),
        });
    }
    Ok(all)
}
