//! The `ChangedCode` type.

use std::collections::BTreeSet;
use std::iter::Peekable;
use std::slice::Iter;
use std::sync::Arc;

use super::outside::{Outside, noted};
use super::ran::{Ran, Seen};
use crate::engine::Project;
use crate::engine::answer::{Gap, LineRange, Reason};
use crate::engine::facts::{
    ChangeStatus, ChangedFile, FileRecord, Function, FunctionFlags, KeptFunction, Node, NodeKind,
    PathClass, SideSet, SourceFile, SourceLanguage,
};
use crate::measures::View;

/// A changed file of the product with what the reports say about it.
#[derive(Debug)]
pub(super) struct ChangedCode<'a> {
    pub(super) file: &'a ChangedFile,
    pub(super) record: &'a FileRecord,
    pub(super) seen: Option<&'a Seen<'a>>,
    pub(super) source: &'a SourceFile,
    head: &'a Project,
}

/// A function that the change touches, and its lines in the reports.
#[derive(Debug)]
pub(super) struct ChangedFunction<'a> {
    /// Its row in the record of the file.
    pub(super) row: usize,
    pub(super) function: &'a Function,
    pub(super) lines: &'a [(u32, bool)],
    /// What the reports say about the function itself.
    entered: Option<bool>,
    is_script: bool,
}

impl<'a> ChangedFunction<'a> {
    /// The lines that run only when the function does.
    ///
    /// Python runs the line of `def` when it reads the file, and TypeScript that of
    /// `const f = () => 1`, so there the first line is none, unless it is the only one.
    pub(super) fn body(&self) -> &'a [(u32, bool)] {
        match self.lines {
            [(line, _), rest @ ..]
                if self.is_script && *line == self.function.lines.first && !rest.is_empty() =>
            {
                rest
            }
            all => all,
        }
    }

    /// Whether the body ran, or `None` when no report tells.
    pub(super) fn is_entered(&self) -> Option<bool> {
        if self.entered.is_some() || self.lines.is_empty() {
            return self.entered;
        }
        let has_run = self.body().iter().any(|(_, ran)| *ran);
        let is_first = |(line, _): &(u32, bool)| *line == self.function.lines.first;
        let is_unclear = has_run && self.is_script && self.body().iter().all(is_first);
        (!is_unclear).then_some(has_run)
    }

    /// It stands on one line, which ran, and no report tells whether the function did.
    pub(super) fn is_doubtful(&self) -> bool {
        self.lines.is_empty() || self.is_entered().is_none()
    }
}

/// Changed lines that never ran, with none between them that did.
#[derive(Debug)]
pub(super) struct NeverRan<'a> {
    /// Rising, and never empty.
    pub(super) lines: Vec<u32>,
    pub(super) function: Option<&'a Function>,
}

impl NeverRan<'_> {
    pub(super) fn range(&self) -> LineRange {
        let first = self.lines.first().copied().unwrap_or_default();
        LineRange {
            first,
            last: self.lines.last().copied().unwrap_or(first),
        }
    }
}

impl<'a> ChangedCode<'a> {
    /// `None` for a file that has no code of the product that could run.
    pub(super) fn of(
        view: &View<'a>,
        file: &'a ChangedFile,
        ran: &'a Ran<'a>,
    ) -> Result<Option<Self>, Gap> {
        if file.status == ChangeStatus::Deleted {
            return Ok(None);
        }
        let gap = |reason| Gap::file(&file.path, reason);
        let set = view.sources();
        let start = set.files.partition_point(|own| own.path < file.path);
        let mut own = set.numbered().skip(start);
        let own = own.find(|(_, own)| own.path != file.path || own.side.has(SideSet::HEAD));
        let Some((id, source)) = own.filter(|(_, own)| own.path == file.path) else {
            return Err(gap(Reason::Unreadable));
        };
        let (Some(language), PathClass::Product) = (source.language, source.class) else {
            return Ok(None);
        };
        if source.hidden {
            return Err(gap(Reason::HiddenByGit));
        }
        let record = view
            .head()
            .record(id)
            .ok_or_else(|| gap(Reason::PartUnread))?;
        let code = Self {
            file,
            record,
            seen: ran.of(&file.path),
            source,
            head: view.head(),
        };
        let last = code.seen.and_then(|seen| seen.lines.last());
        if last.is_some_and(|(line, _)| *line > record.lines.all) {
            return Err(gap(Reason::OtherTree));
        }
        if code.seen.is_none() {
            // Only these two run code outside of functions.
            let can_run =
                is_script(language) && !file.added.is_empty() || code.functions().next().is_some();
            return if can_run {
                Err(gap(Reason::NotReported))
            } else {
                Ok(None)
            };
        }
        Ok(Some(code))
    }

    pub(super) fn name(&self, function: &Function) -> &'a str {
        self.head.name(function.name)
    }

    pub(super) fn is_changed(&self, line: u32) -> bool {
        self.file.touches(LineRange::one(line))
    }

    /// The functions with a body that the change touches, without tests.
    pub(super) fn functions(&self) -> impl Iterator<Item = ChangedFunction<'a>> + '_ {
        let all = self.record.functions.iter().enumerate();
        let own = all.filter(|(_, function)| {
            let flags = function.flags;
            !flags.has(FunctionFlags::TEST)
                && !flags.has(FunctionFlags::NO_BODY)
                && self.file.touches(function.lines)
        });
        own.map(|(row, function)| ChangedFunction {
            row,
            function,
            lines: self.lines_of(function.lines),
            entered: self.enters(function.lines.first),
            is_script: is_script(self.record.language),
        })
    }

    /// What the reports say about the function that starts here. `coverage.py` only looks whether a
    /// line of it ran, also that of a `def` alone, and it names the line of the body.
    fn enters(&self, line: u32) -> Option<bool> {
        if self.record.language == SourceLanguage::Python {
            return None;
        }
        self.seen?.functions.get(&line).copied()
    }

    /// What the reports know of these lines.
    pub(super) fn lines_of(&self, range: LineRange) -> &'a [(u32, bool)] {
        let all = self.seen.map_or(&[][..], |seen| &seen.lines);
        let start = all.partition_point(|(line, _)| *line < range.first);
        let end = all.partition_point(|(line, _)| *line <= range.last);
        all.get(start..end).unwrap_or_default()
    }

    /// Whether a line ran, or `None` when the reports do not know it.
    pub(super) fn ran_at(&self, line: u32) -> Option<bool> {
        self.lines_of(LineRange::one(line))
            .first()
            .map(|(_, ran)| *ran)
    }

    /// The innermost functions of lines that only rise.
    pub(super) fn owners(&self) -> Owners<'a> {
        Owners {
            rest: self.record.functions.iter().peekable(),
            open: Vec::new(),
        }
    }

    /// What stands in changed lines outside of the functions with a name.
    pub(super) fn outside(&self) -> impl Iterator<Item = Outside> + '_ {
        noted(self.record).filter(|own| self.is_changed(own.line))
    }

    /// The lines of the reports, and for Python and TypeScript also the changed lines that belong to
    /// a statement above them: some tools name only the first line of a statement.
    fn with_rests(&self, view: &View<'a>) -> Result<Vec<(u32, bool)>, Reason> {
        let mut lines = self.seen.map_or_else(Vec::new, |seen| seen.lines.clone());
        if !is_script(self.record.language) {
            return Ok(lines);
        }
        let known = lines.len();
        for own in self.kept(view)? {
            let starts = own.nodes.iter().filter(|node| is_statement(node.kind));
            let tokens = &own.tokens;
            let mut place = tokens.line_reader();
            let start = |token: u32| tokens.start.get(token as usize).copied();
            let starts = starts.filter_map(|node| start(node.token));
            let starts: Vec<u32> = starts
                .map(|byte| own.first_line + place.at(byte) - 1)
                .collect();
            let mut lines_with_code = tokens.line_reader();
            let mut last = 0;
            for &byte in &tokens.start {
                let line = own.first_line + lines_with_code.at(byte) - 1;
                if line == last || !self.is_changed(line) || self.ran_at(line).is_some() {
                    continue;
                }
                last = line;
                let at = starts.partition_point(|first| *first <= line);
                let above = at.checked_sub(1).and_then(|at| starts.get(at));
                if let Some(ran) = above.and_then(|above| self.ran_at(*above)) {
                    lines.push((line, ran));
                }
            }
        }
        let mut owners = self.owners();
        let mut statements = noted(self.record).filter(|own| !own.is_error()).peekable();
        let mut open: Vec<Outside> = Vec::new();
        for line in 1..=self.record.lines.all {
            while let Some(own) = statements.next_if(|own| own.line <= line) {
                open.push(own);
            }
            while open.pop_if(|own| own.last < line).is_some() {}
            let is_asked = self.is_changed(line) && self.ran_at(line).is_none();
            if owners.at(line).is_some() || !is_asked {
                continue;
            }
            if let Some(ran) = open.last().and_then(|own| self.ran_at(own.line)) {
                lines.push((line, ran));
            }
        }
        if lines.len() > known {
            // A function inside of another one is there twice, and it says more about itself.
            lines.sort_by_key(|(line, _)| *line);
            lines.dedup_by_key(|(line, _)| *line);
        }
        Ok(lines)
    }

    /// The functions of the file with their tokens.
    pub(super) fn kept(&self, view: &View<'a>) -> Result<&'a [Arc<KeptFunction>], Reason> {
        let kept = view.head().kept(view.work())?;
        let start = kept.partition_point(|own| own.row.file < self.record.file);
        let end = kept.partition_point(|own| own.row.file <= self.record.file);
        Ok(kept.get(start..end).unwrap_or_default())
    }

    /// The rows of functions with a decision or an exit in a line that `is_asked` and that no report
    /// knows, though it knows other lines of them. A Go profile that was cut between two lines looks
    /// like this, and so does code that a mark keeps out of the report.
    pub(super) fn known_in_part(
        &self,
        view: &View<'a>,
        is_asked: impl Fn(u32) -> bool,
    ) -> Result<BTreeSet<usize>, Reason> {
        use NodeKind::{If, Loop, Return, Switch, Throw};
        let mut rows = BTreeSet::new();
        for own in self.kept(view)? {
            let mut place = own.tokens.line_reader();
            let has_line = |kind| matches!(kind, If | Loop | Return | Switch | Throw);
            let nodes = own.nodes.iter().filter(|node| has_line(node.kind));
            // The `?` of Rust can stand in a line that goes on from the one before.
            for node in nodes.filter(|node| !node.has(Node::ON_ERROR)) {
                let start = own.tokens.start.get(node.token as usize).copied();
                let line = own.first_line + place.at(start.unwrap_or_default()) - 1;
                if is_asked(line) && self.ran_at(line).is_none() {
                    rows.insert(own.row.row as usize);
                    break;
                }
            }
        }
        Ok(rows)
    }

    /// The changed lines that never ran, rising.
    pub(super) fn never_ran(&self, view: &View<'a>) -> Result<Vec<NeverRan<'a>>, Reason> {
        let mut runs: Vec<NeverRan<'a>> = Vec::new();
        let mut text = Vec::new();
        view.bytes().read(self.source, &mut text)?;
        let mut words = text.split(|byte| *byte == b'\n').zip(1_u32..).peekable();
        let mut owners = self.owners();
        let mut is_open = false;
        for (line, ran) in self.with_rests(view)? {
            let is_dead = |own: &Function| own.lines == LineRange::one(line);
            let is_dead = self.enters(line) == Some(false) && owners.at(line).is_some_and(is_dead);
            if ran && !is_dead {
                is_open = false;
                continue;
            }
            while words.next_if(|(_, at)| *at < line).is_some() {}
            let function = owners.at(line);
            let is_test = function.is_some_and(|own| own.flags.has(FunctionFlags::TEST));
            // A brace or a comment does nothing, whatever the tool counts for it.
            if is_test
                || !self.is_changed(line)
                || !words.peek().is_some_and(|(own, _)| has_code(own))
            {
                continue;
            }
            let lines = |own: Option<&Function>| own.map(|own| own.lines);
            match runs.last_mut() {
                Some(run) if is_open && lines(run.function) == lines(function) => {
                    run.lines.push(line);
                }
                _ => runs.push(NeverRan {
                    lines: vec![line],
                    function,
                }),
            }
            is_open = true;
        }
        Ok(runs)
    }
}

/// Only these languages run code outside of functions, and functions are values there.
pub(super) fn is_script(language: SourceLanguage) -> bool {
    !matches!(language, SourceLanguage::Rust | SourceLanguage::Go)
}

fn is_statement(kind: NodeKind) -> bool {
    use NodeKind::{Break, Continue, Function, If, Loop, Return, Statement, Switch, Throw, Try};
    let known = [
        Statement, If, Loop, Switch, Try, Return, Throw, Break, Continue, Function,
    ];
    known.contains(&kind)
}

/// False for a line with braces or a comment alone, and for a word that only parts two blocks.
fn has_code(line: &[u8]) -> bool {
    let line = line.trim_ascii();
    let is_comment = [&b"//"[..], b"#", b"/*", b"*"]
        .iter()
        .any(|start| line.starts_with(start));
    let words = line.split(|byte| !byte.is_ascii_alphanumeric());
    let mut words = words.filter(|word| !word.is_empty());
    !is_comment && words.any(|word| !matches!(word, b"else" | b"try" | b"finally"))
}

/// Finds the innermost function around each line of a file from front to back.
#[derive(Debug)]
pub(super) struct Owners<'a> {
    rest: Peekable<Iter<'a, Function>>,
    open: Vec<&'a Function>,
}

impl<'a> Owners<'a> {
    /// The function around `line`, which is not before the one that was asked last.
    pub(super) fn at(&mut self, line: u32) -> Option<&'a Function> {
        while let Some(next) = self.rest.next_if(|own| own.lines.first <= line) {
            while self
                .open
                .pop_if(|own| own.lines.last < next.lines.first)
                .is_some()
            {}
            self.open.push(next);
        }
        while self.open.pop_if(|own| own.lines.last < line).is_some() {}
        self.open.last().copied()
    }
}
