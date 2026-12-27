//! The `Code` type: the tokens of one file as the rows compare them.

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::rc::Rc;

use super::growth::{Growth, growth};
use crate::engine::answer::{Gap, LineRange, Reason};
use crate::engine::facts::{
    ChangedFile, FileId, FileRecord, FunctionFlags, PathClass, SideSet, TokenKind, Tokens,
};
use crate::engine::{CopySpan, FoundCopies, Fuel, Project, tokens};
use crate::measures::View;

/// A token that somebody wrote.
#[derive(Clone, Copy, Debug)]
pub(super) struct Token {
    /// Its number in the lexer, which also counts tokens that nobody wrote.
    number: u32,
    start: u32,
    end: u32,
    pub(super) line: u32,
    /// What it is. All names are one shape, and so are all numbers and texts.
    pub(super) shape: (u8, u32),
    /// The outermost function around it that is no test.
    pub(super) function: Option<u32>,
}

impl Token {
    /// True for a name, a number or a text: a copy can write it in another way.
    pub(super) fn can_differ(self) -> bool {
        self.shape.0 >= NAME
    }
}

/// The fewest lines of a copy in new code, and of a gap that can hide one.
pub(super) const LINES: u32 = 5;

const NAME: u8 = 4;
const VALUE: u8 = 5;

/// One version of one file.
#[derive(Debug)]
pub(super) struct Code {
    pub(super) file: FileId,
    text: Vec<u8>,
    pub(super) tokens: Vec<Token>,
    /// The outermost functions that are no test, with the positions of their tokens.
    pub(super) functions: BTreeMap<u32, Range<usize>>,
}

impl Code {
    fn read(view: &View<'_>, project: &Project, file: FileId) -> Result<Self, Reason> {
        let source = view.sources().file(file).ok_or(Reason::PartUnread)?;
        let record = project.record(file).ok_or(Reason::PartUnread)?;
        let (mut text, mut all) = (Vec::new(), Tokens::default());
        view.bytes().read(source, &mut text)?;
        let mut fuel = Fuel::for_text(text.len());
        tokens(record.language, &text, &mut fuel, &mut all)?;
        view.work().draw(all.len() as u64)?;
        let functions = functions_by_line(record);
        let mut lines = all.line_reader();
        let mut found = Vec::with_capacity(all.len());
        for (number, (kind, &value)) in (0..).zip(all.kind.iter().zip(&all.value)) {
            let shape = match kind {
                TokenKind::Keyword => (0, value),
                TokenKind::Operator => (1, value),
                TokenKind::TemplateStart => (2, 0),
                TokenKind::TemplateEnd => (3, 0),
                TokenKind::Name => (NAME, 0),
                TokenKind::Lifetime | TokenKind::Number | TokenKind::Text | TokenKind::Markup => {
                    (VALUE, 0)
                }
                TokenKind::LineEnd | TokenKind::Indent | TokenKind::Dedent | TokenKind::End => {
                    continue;
                }
            };
            let start = all.start[number as usize];
            let line = lines.at(start);
            found.push(Token {
                number,
                start,
                end: all.end[number as usize],
                line,
                shape,
                function: functions.get(line as usize).copied().flatten(),
            });
        }
        let mut ranges: BTreeMap<u32, Range<usize>> = BTreeMap::new();
        for (at, token) in found.iter().enumerate() {
            if let Some(row) = token.function {
                ranges.entry(row).or_insert(at..at).end = at + 1;
            }
        }
        Ok(Self {
            file,
            text,
            tokens: found,
            functions: ranges,
        })
    }

    /// The position of the token with this number of the lexer, or of the next one.
    pub(super) fn position(&self, number: u32) -> usize {
        self.tokens.partition_point(|token| token.number < number)
    }

    /// The number that the lexer gave to a position.
    pub(super) fn number(&self, position: usize) -> u32 {
        self.tokens.get(position).map_or(u32::MAX, |own| own.number)
    }

    pub(super) fn text(&self, position: usize) -> &[u8] {
        let token = self.tokens.get(position);
        let bytes = token.and_then(|own| self.text.get(own.start as usize..own.end as usize));
        bytes.unwrap_or_default()
    }

    /// The positions of the tokens that start in these lines.
    pub(super) fn in_lines(&self, lines: LineRange) -> Range<usize> {
        let start = self.tokens.partition_point(|own| own.line < lines.first);
        let end = self.tokens.partition_point(|own| own.line <= lines.last);
        start..end.max(start)
    }

    /// The lines from the first to the last of `length` tokens. `length` is not 0.
    pub(super) fn lines(&self, start: usize, length: usize) -> LineRange {
        let line = |at: usize| self.tokens.get(at).map_or(1, |own| own.line);
        LineRange {
            first: line(start),
            last: line(start + length - 1),
        }
    }
}

/// For each line, counted from 1, the outermost function that is no test.
fn functions_by_line(record: &FileRecord) -> Vec<Option<u32>> {
    let mut found = vec![None; record.lines.all as usize + 2];
    let mut end = 0;
    for (row, function) in (0..).zip(&record.functions) {
        // One that ends inside of the last one stands in it.
        if function.lines.last <= end {
            continue;
        }
        let first = function.lines.first.max(end + 1);
        end = function.lines.last;
        if function.flags.has(FunctionFlags::TEST) {
            continue;
        }
        if let Some(lines) = found.get_mut(first as usize..=end as usize) {
            lines.fill(Some(row));
        }
    }
    found
}

/// The files that the rows have read so far.
#[derive(Debug)]
pub(super) struct Codes<'a> {
    pub(super) view: &'a View<'a>,
    known: BTreeMap<FileId, Rc<Code>>,
    found: BTreeMap<FileId, Rc<FoundCopies>>,
    growth: Option<Rc<[Growth]>>,
}

impl<'a> Codes<'a> {
    pub(super) fn new(view: &'a View<'a>) -> Self {
        Self {
            view,
            known: BTreeMap::new(),
            found: BTreeMap::new(),
            growth: None,
        }
    }

    pub(super) fn get(&mut self, project: &Project, file: FileId) -> Result<Rc<Code>, Reason> {
        if let Some(known) = self.known.get(&file) {
            return Ok(Rc::clone(known));
        }
        let code = Rc::new(Code::read(self.view, project, file)?);
        self.known.insert(file, Rc::clone(&code));
        Ok(code)
    }

    /// The blocks of `file` that `project` holds a second time. A file that has another text on
    /// another side is another file, so one answer for each is enough.
    pub(super) fn copies(
        &mut self,
        project: &Project,
        file: FileId,
    ) -> Result<Rc<FoundCopies>, Reason> {
        self.search(project, &[file])?;
        self.found.get(&file).cloned().ok_or(Reason::PartUnread)
    }

    /// Searches for these files together, which is faster than one by one.
    pub(super) fn search(&mut self, project: &Project, files: &[FileId]) -> Result<(), Reason> {
        let mut files = files.to_vec();
        files.retain(|file| !self.found.contains_key(file));
        let (bytes, work) = (self.view.bytes(), self.view.work());
        let found = project.copies(work)?.search(&files, bytes, work)?;
        self.found
            .extend(files.into_iter().zip(found.into_iter().map(Rc::new)));
        Ok(())
    }

    /// What the product holds more often now, for each merge base.
    pub(super) fn growth(&mut self) -> Result<Rc<[Growth]>, Reason> {
        if let Some(known) = &self.growth {
            return Ok(Rc::clone(known));
        }
        let bases = (0..).zip(self.view.bases()?);
        let all: Rc<[Growth]> = bases.map(|(at, base)| growth(self, base, at)).collect();
        self.growth = Some(Rc::clone(&all));
        Ok(all)
    }

    /// The files of the product that the change wrote and that were read, as they are now. Their
    /// copies are searched.
    pub(super) fn changed_now(
        &mut self,
        head: &Project,
    ) -> Result<Vec<(FileId, &'a ChangedFile)>, Reason> {
        let changes = &self.view.change()?.files;
        let changed: HashMap<_, _> = changes.iter().map(|own| (&own.path, own)).collect();
        let files = self.view.sources().numbered();
        let asked = files.filter_map(|(id, file)| {
            let own = *changed.get(&file.path)?;
            let is_asked = file.side.has(SideSet::HEAD) && self.is_product(id);
            (is_asked && head.record(id).is_some()).then_some((id, own))
        });
        let asked: Vec<(FileId, &'a ChangedFile)> = asked.collect();
        let ids: Vec<FileId> = asked.iter().map(|own| own.0).collect();
        self.search(head, &ids)?;
        Ok(asked)
    }

    /// True for a file whose copies are worth a word: code of the product.
    pub(super) fn is_product(&self, file: FileId) -> bool {
        let source = self.view.sources().file(file);
        source.is_some_and(|own| own.class == PathClass::Product)
    }

    /// What can hide the other place of a copy on `side`: a file of the product that was not read,
    /// and lines of one that gave no tokens. A link has no code of its own.
    ///
    /// The scope of a row on copies is only the change, because a gap elsewhere mostly does not
    /// matter: the search needs the tokens and not the tree.
    pub(super) fn hidden(&self, project: &Project, side: SideSet) -> Vec<Gap> {
        let mut found = Vec::new();
        for (id, file) in self.view.sources().numbered() {
            if !file.side.has(side)
                || file.language.is_none()
                || file.look.is_link()
                || !self.is_product(id)
            {
                continue;
            }
            let Some(record) = project.record(id) else {
                found.push(Gap::file(&file.path, Reason::PartUnread));
                continue;
            };
            let is_silent = |gap: &&Gap| {
                gap.lines.is_none_or(|lines| {
                    let marks = &record.copy_marks;
                    let next = marks.partition_point(|mark| mark.line < lines.first);
                    let has_mark = marks.get(next).is_some_and(|mark| mark.line <= lines.last);
                    lines.last - lines.first + 1 >= LINES && !has_mark
                })
            };
            found.extend(record.gaps.iter().filter(is_silent).cloned());
        }
        found
    }
}

/// Why tokens of a block at this place in `code` may belong to a function that nobody knows: the
/// tree reader did not understand their lines, and they stand in no function.
pub(super) fn unclear(project: &Project, code: &Code, place: CopySpan) -> Option<Gap> {
    let is_open = |gap: &&Gap| {
        let lines = gap.lines.unwrap_or(place.lines);
        let both = LineRange {
            first: lines.first.max(place.lines.first),
            last: lines.last.min(place.lines.last),
        };
        let mut tokens = code.tokens[code.in_lines(both)].iter();
        tokens.any(|own| own.function.is_none())
    };
    project
        .record(code.file)?
        .gaps
        .iter()
        .find(is_open)
        .cloned()
}
