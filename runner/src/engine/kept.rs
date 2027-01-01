//! Copies the functions that flow needs while their file is read.

use super::answer::Reason;
use super::facts::{
    Comment, FileText, FunctionMark, KeptFunction, NameId, Node, RowRef, TextGap, TextName,
    TokenKind, Tokens,
};
use super::names::Texts;

/// Copies the function at `row` of `file.tree.functions`, with the names in the numbers of
/// `texts`.
///
/// The functions inside it are copied too. When its name stands before its first token, as in
/// `const f = () => 1`, the node of the function has the first token instead.
///
/// # Errors
///
/// As `NameTable::add`, or [`Reason::UnknownForm`] when the file has no such row or its tokens
/// do not fit.
pub(super) fn keep(
    file: &FileText<'_>,
    row: u32,
    texts: &mut Texts<'_>,
) -> Result<KeptFunction, Reason> {
    let mark = file.tree.functions.get(row as usize);
    let mark = mark.ok_or(Reason::UnknownForm)?;
    let part = Part::new(file.tokens, mark).ok_or(Reason::UnknownForm)?;
    let text = file.text.get(part.start as usize..part.end as usize);
    let parameters = mark.parameters.of(&file.tree.parameters).iter();
    let parameters = parameters.filter_map(|parameter| parameter.name);
    let parameters = parameters.map(|name| texts.token(name));
    Ok(KeptFunction {
        row: RowRef { file: file.id, row },
        language: file.language,
        in_sample: false,
        parameters: parameters.collect::<Result<Box<[NameId]>, Reason>>()?,
        single_arguments: part.single_arguments(file, mark),
        first_line: file.tokens.line_of(part.start),
        text: text.ok_or(Reason::UnknownForm)?.into(),
        tokens: part.tokens(texts)?,
        nodes: part.nodes(file, mark),
    })
}

/// The part of the tokens of a file that becomes a list of its own.
struct Part<'a> {
    all: &'a Tokens,
    /// The first token, and the one after the last.
    first: usize,
    after: usize,
    /// The first byte, and the one after the last.
    start: u32,
    end: u32,
}

impl<'a> Part<'a> {
    fn new(all: &'a Tokens, mark: &FunctionMark) -> Option<Self> {
        let (first, last) = (mark.span.first as usize, mark.span.last as usize);
        if first > last || last >= all.len() {
            return None;
        }
        Some(Self {
            all,
            first,
            after: last + 1,
            start: all.start[first],
            end: all.end[last],
        })
    }

    fn tokens(&self, texts: &mut Texts<'_>) -> Result<Tokens, Reason> {
        let part = self.first..self.after;
        let length = part.len() + 1;
        let mut value = Vec::with_capacity(length);
        for index in part.clone() {
            let own = self.all.value[index];
            let has_name = matches!(self.all.kind[index], TokenKind::Name | TokenKind::Lifetime);
            value.push(if has_name {
                texts.name(own)?.number()
            } else {
                own
            });
        }
        let mut kind = with_room(&self.all.kind[part.clone()]);
        let mut flags = with_room(&self.all.flags[part.clone()]);
        let mut start = self.moved(&self.all.start[part.clone()]);
        let mut end = self.moved(&self.all.end[part.clone()]);
        let mut mate = Vec::with_capacity(length);
        mate.extend(self.all.mate[part].iter().map(|&own| self.mate(own)));
        // Every list of tokens has a last one.
        let last = self.end - self.start;
        kind.push(TokenKind::End);
        value.push(0);
        start.push(last);
        end.push(last);
        mate.push(Tokens::NONE);
        flags.push(0);
        let lines = &self.all.line_starts;
        let next_line = lines.partition_point(|&line| line <= self.start);
        let lines = lines[next_line..]
            .iter()
            .take_while(|&&line| line < self.end);
        let line_starts = [0].into_iter();
        let line_starts = line_starts.chain(lines.map(|line| line - self.start));
        Ok(Tokens {
            kind,
            value,
            start,
            end,
            mate,
            flags,
            line_starts: line_starts.collect(),
            comments: self.comments(),
            gaps: self.gaps(),
            text_names: self.text_names(texts)?,
            ..Tokens::default()
        })
    }

    fn moved(&self, places: &[u32]) -> Vec<u32> {
        let mut moved = Vec::with_capacity(places.len() + 1);
        moved.extend(places.iter().map(|place| place - self.start));
        moved
    }

    /// The number that a token of the file has here.
    fn local(&self, token: u32) -> Option<u32> {
        let index = token as usize;
        let is_inside = (self.first..self.after).contains(&index);
        is_inside.then(|| u32::try_from(index - self.first).unwrap_or(0))
    }

    fn mate(&self, mate: u32) -> u32 {
        self.local(mate).unwrap_or(Tokens::NONE)
    }

    fn comments(&self) -> Vec<Comment> {
        let all = &self.all.comments;
        let next = all.partition_point(|comment| comment.start < self.start);
        let inside = all[next..]
            .iter()
            .take_while(|comment| comment.end <= self.end);
        let moved = inside.map(|comment| Comment {
            start: comment.start - self.start,
            end: comment.end - self.start,
        });
        moved.collect()
    }

    fn gaps(&self) -> Vec<TextGap> {
        let all = &self.all.gaps;
        let next = all.partition_point(|gap| gap.start < self.start);
        let inside = all[next..].iter().take_while(|gap| gap.end <= self.end);
        let moved = inside.map(|gap| TextGap {
            start: gap.start - self.start,
            end: gap.end - self.start,
            ..*gap
        });
        moved.collect()
    }

    fn text_names(&self, texts: &mut Texts<'_>) -> Result<Vec<TextName>, Reason> {
        let all = &self.all.text_names;
        let next = all.partition_point(|text| (text.token as usize) < self.first);
        let inside = all[next..].iter();
        let inside = inside.map_while(|text| Some((self.local(text.token)?, text.name)));
        let moved = inside.map(|(token, name)| {
            let name = texts.name(name)?.number();
            Ok(TextName { token, name })
        });
        moved.collect()
    }

    // Calls are in node order. Use the parser's value spans so that type
    // arguments, optional calls and named arguments need no second parser.
    fn single_arguments(&self, file: &FileText<'_>, mark: &FunctionMark) -> Box<[u32]> {
        let start = mark.node.index();
        let size = file.tree.nodes.get(start).map_or(0, |n| n.size as usize);
        let calls = &file.tree.calls;
        let first = calls.partition_point(|c| c.node.index() < start);
        calls[first..]
            .iter()
            .take_while(|c| c.node.index() <= start + size)
            .flat_map(|c| c.arguments.of(&file.tree.arguments))
            .filter(|a| a.value.first == a.value.last)
            .filter_map(|a| self.local(a.value.first))
            .collect()
    }

    fn nodes(&self, file: &FileText<'_>, mark: &FunctionMark) -> Box<[Node]> {
        let nodes = file.tree.nodes.get(mark.node.index()..);
        let nodes = nodes.unwrap_or_default();
        let size = nodes.first().map_or(0, |own| own.size as usize + 1);
        let own = nodes.iter().take(size).map(|node| Node {
            token: self.local(node.token).unwrap_or(0),
            ..*node
        });
        own.collect()
    }
}

/// A copy with room for the last token.
fn with_room<T: Copy>(part: &[T]) -> Vec<T> {
    let mut copy = Vec::with_capacity(part.len() + 1);
    copy.extend_from_slice(part);
    copy
}
