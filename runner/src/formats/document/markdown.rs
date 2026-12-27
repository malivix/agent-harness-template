//! Splits Markdown into its blocks (<https://spec.commonmark.org/0.31.2/>, with the tables of
//! <https://github.github.com/gfm/>).
//!
//! It goes over the lines once and keeps only what is open: a block of code, a comment or a
//! paragraph. Containers are not kept as a tree, because no row asks in which list a text stands.

use super::super::{CodeBlock, Document, DocumentLink, Heading, Paragraph};
use super::inline;
use crate::counted;
use crate::engine::answer::{LineRange, Reason};
use crate::engine::{Limits, Work};

pub(super) fn read(text: &str, work: &Work, into: &mut Document) -> Result<(), Reason> {
    let mut blocks = Blocks {
        into,
        open: Open::Nothing,
        lists: Vec::new(),
        quotes: 0,
        work,
    };
    let front = front_lines(text);
    for (line, whole) in (1_u32..).zip(text.lines()).skip(front) {
        blocks.line(line, whole)?;
    }
    blocks.close()
}

/// The lines of settings at the start, which many site builders read.
fn front_lines(text: &str) -> usize {
    let mut lines = text.lines();
    let mark = lines.next().map(str::trim_end);
    let Some(mark) = mark.filter(|mark| matches!(*mark, "---" | "+++")) else {
        return 0;
    };
    let end = lines.position(|line| line.trim_end() == mark);
    end.map_or(0, |end| end + 2)
}

enum Open {
    Nothing,
    Paragraph {
        text: String,
        lines: LineRange,
    },
    /// Code between two fences. `depth` is how far the fence stands to the right.
    Fence {
        sign: char,
        length: usize,
        depth: usize,
        code: CodeBlock,
    },
    /// Code that stands four signs further right than the text.
    Indented {
        depth: usize,
        code: CodeBlock,
    },
    Comment,
}

struct Blocks<'d> {
    into: &'d mut Document,
    open: Open,
    /// How far the text of each open list item stands to the right, from the outside in.
    lists: Vec<usize>,
    /// The marks of quotes around what is open.
    quotes: usize,
    work: &'d Work,
}

impl Blocks<'_> {
    fn line(&mut self, line: u32, mut whole: &str) -> Result<(), Reason> {
        for quote in 0..self.quotes {
            let Some(inner) = indent(whole).1.strip_prefix('>') else {
                // The quote ends, and with it all but a paragraph.
                if !matches!(self.open, Open::Paragraph { .. }) {
                    self.close()?;
                }
                self.quotes = quote;
                break;
            };
            whole = inner.strip_prefix(' ').unwrap_or(inner);
        }
        let (depth, text) = indent(whole);
        // A block ends with the list item that it stands in, also without a mark of its end.
        if matches!(self.open, Open::Fence { .. } | Open::Comment)
            && depth < self.list()
            && !text.is_empty()
        {
            self.close()?;
        }
        let list = self.list();
        match &mut self.open {
            Open::Fence {
                sign,
                length,
                depth: start,
                code,
            } => {
                let rest = text.trim_start_matches(*sign);
                let is_end = text.len() - rest.len() >= *length && rest.trim().is_empty();
                if is_end && depth < list + 4 {
                    self.close()?;
                } else {
                    add_code(code, line, without(whole, *start));
                }
                return Ok(());
            }
            Open::Comment => {
                if text.contains("-->") {
                    self.open = Open::Nothing;
                }
                return Ok(());
            }
            Open::Indented { depth: start, code } if depth >= *start || text.is_empty() => {
                add_code(code, line, without(whole, *start));
                return Ok(());
            }
            Open::Indented { .. } => self.close()?,
            Open::Nothing | Open::Paragraph { .. } => {}
        }
        let is_open = matches!(self.open, Open::Paragraph { .. });
        if !is_open && !text.is_empty() {
            self.leave_items(depth);
        }
        if text.is_empty() {
            self.close()?;
        } else if !is_open && depth >= self.list() + 4 {
            let mut code = CodeBlock {
                language: None,
                text: String::new(),
                lines: LineRange::one(line),
            };
            let start = self.list() + 4;
            add_code(&mut code, line, without(whole, start));
            self.open = Open::Indented { depth: start, code };
        } else {
            self.start(line, (depth, text))?;
        }
        Ok(())
    }

    /// A line that is not inside of code or a comment. Marks of quotes and lists are taken off one
    /// after the other, and each leaves less text.
    fn start(&mut self, line: u32, (mut depth, mut text): (usize, &str)) -> Result<(), Reason> {
        for _ in 0..Limits::DEPTH {
            self.work.draw(text.len() as u64)?;
            if let Some(inner) = text.strip_prefix('>') {
                let (more, inner) = indent(inner);
                (depth, text) = (more.saturating_sub(1), inner);
                self.quotes += 1;
                self.lists.clear();
                // An empty line in a quote ends its paragraph.
                if text.is_empty() {
                    return self.close();
                }
                continue;
            }
            if depth >= self.list() && self.underline(text)? {
                return Ok(());
            }
            if is_break(text) {
                return self.close();
            }
            let Some((width, inner)) = item(text) else {
                return self.leaf(line, depth, text);
            };
            // "In 1914. It" can break before the number, so only a 1 starts a list in a text.
            let is_open = matches!(self.open, Open::Paragraph { .. });
            if is_open
                && self.list() == 0
                && width > 1
                && !text.starts_with("1.")
                && !text.starts_with("1)")
            {
                return self.leaf(line, depth, text);
            }
            self.close()?;
            self.leave_items(depth);
            let (more, inner) = indent(inner);
            // More than four signs are code in the item, and one belongs to the mark.
            let more = if more > 4 { 1 } else { more };
            depth += width + more;
            self.lists.push(depth);
            text = inner;
            if text.is_empty() {
                return Ok(());
            }
        }
        Err(Reason::TooDeep)
    }

    /// How far the text of the innermost open list item stands to the right.
    fn list(&self) -> usize {
        self.lists.last().copied().unwrap_or(0)
    }

    /// Ends the list items whose text stands right of `depth`.
    fn leave_items(&mut self, depth: usize) {
        while self.list() > depth {
            self.lists.pop();
        }
    }

    /// Ends what is open for a block at `depth`.
    fn leave(&mut self, depth: usize) -> Result<(), Reason> {
        self.close()?;
        self.leave_items(depth);
        Ok(())
    }

    fn leaf(&mut self, line: u32, depth: usize, text: &str) -> Result<(), Reason> {
        if let Some(open) = fence(line, depth, text) {
            self.leave(depth)?;
            self.open = open;
        } else if let Some((level, title)) = heading(text) {
            self.leave(depth)?;
            let title = self.inline(title, line)?;
            self.into.headings.push(Heading {
                level,
                text: title,
                line,
            });
        } else if let Some(rest) = text.strip_prefix("<!--") {
            self.leave(depth)?;
            if !rest.contains("-->") {
                self.open = Open::Comment;
            }
        } else if let Some(target) = definition(text) {
            self.leave(depth)?;
            self.into.links.push(DocumentLink {
                target: target.to_owned(),
                line,
            });
        } else if text.starts_with('|') {
            self.leave(depth)?;
            // Below the names of the columns stands a line without words.
            if text.chars().any(|sign| !"|-: \t".contains(sign)) {
                self.add(line, &text.replace('|', " "));
                self.close()?;
            }
        } else {
            // A further line of a paragraph can stand left of its item.
            self.add(line, text);
        }
        Ok(())
    }

    /// Adds a line to the open paragraph, or opens one.
    fn add(&mut self, line: u32, own: &str) {
        if let Open::Paragraph { text, lines } = &mut self.open {
            // The target of a definition can stand on the line after its name. Only the first line
            // can be such a name, so no line is looked at more than twice.
            let first = (lines.first == lines.last).then_some(text.as_str());
            let name = first.and_then(name).filter(|rest| rest.is_empty());
            if let Some(target) = name.and(target(own)) {
                self.into.links.push(DocumentLink {
                    target: target.to_owned(),
                    line: lines.first,
                });
                self.open = Open::Nothing;
                return;
            }
            text.push('\n');
            text.push_str(own);
            lines.last = line;
        } else {
            self.open = Open::Paragraph {
                text: own.to_owned(),
                lines: LineRange::one(line),
            };
        }
    }

    /// A line of `=` or `-` makes the paragraph above it a heading.
    fn underline(&mut self, own: &str) -> Result<bool, Reason> {
        let own = own.trim_end();
        let is_all = |sign| !own.is_empty() && own.chars().all(|other| other == sign);
        let level = match (is_all('='), is_all('-')) {
            (true, _) => 1,
            (_, true) => 2,
            _ => return Ok(false),
        };
        let open = std::mem::replace(&mut self.open, Open::Nothing);
        let Open::Paragraph { text, lines } = open else {
            self.open = open;
            return Ok(false);
        };
        let line = lines.first;
        let text = self.inline(&text, line)?;
        self.into.headings.push(Heading { level, text, line });
        Ok(true)
    }

    /// Puts what is open into the document.
    fn close(&mut self) -> Result<(), Reason> {
        match std::mem::replace(&mut self.open, Open::Nothing) {
            Open::Nothing | Open::Comment => {}
            Open::Paragraph { text, lines } => {
                let text = self.inline(&text, lines.first)?;
                if !text.is_empty() {
                    self.into.paragraphs.push(Paragraph { text, lines });
                }
            }
            Open::Fence { code, .. } => self.into.code.push(code),
            Open::Indented { mut code, .. } => {
                // Empty lines after the code do not belong to it.
                let kept = code.text.trim_end().len();
                let below = code.text[kept..].matches('\n').count().saturating_sub(1);
                code.text.truncate(kept);
                code.text.push('\n');
                let below = u32::try_from(below).unwrap_or(0);
                code.lines.last = code.lines.last.saturating_sub(below);
                self.into.code.push(code);
            }
        }
        Ok(())
    }

    fn inline(&mut self, text: &str, line: u32) -> Result<String, Reason> {
        inline::read(text, line, &mut self.into.links, self.work)
    }
}

/// How far the text stands to the right, and the text. A tab goes to the next multiple of four.
fn indent(line: &str) -> (usize, &str) {
    let mut depth = 0;
    let end = line.bytes().position(|byte| {
        match byte {
            b' ' => depth += 1,
            b'\t' => depth += 4 - depth % 4,
            _ => return true,
        }
        false
    });
    (depth, &line[end.unwrap_or(line.len())..])
}

/// The line without up to `depth` signs of space.
fn without(line: &str, depth: usize) -> &str {
    let is_space = |byte: &u8| matches!(byte, b' ' | b'\t');
    let spaces = line.bytes().take(depth).take_while(is_space).count();
    let tab = line.bytes().take(spaces).position(|byte| byte == b'\t');
    &line[tab.map_or(spaces, |tab| tab + 1)..]
}

fn add_code(code: &mut CodeBlock, line: u32, text: &str) {
    if code.text.is_empty() {
        code.lines.first = line;
    }
    code.text.push_str(text);
    code.text.push('\n');
    code.lines.last = line;
}

fn fence(line: u32, depth: usize, text: &str) -> Option<Open> {
    let sign = text
        .chars()
        .next()
        .filter(|sign| matches!(sign, '`' | '~'))?;
    let rest = text.trim_start_matches(sign);
    let length = text.len() - rest.len();
    // "```a```" in one line is code in a text.
    if length < 3 || (sign == '`' && rest.contains('`')) {
        return None;
    }
    let language = rest.split_whitespace().next().map(str::to_owned);
    Some(Open::Fence {
        sign,
        length,
        depth,
        code: CodeBlock {
            language,
            text: String::new(),
            // For a block without code these are its fences.
            lines: LineRange::one(line),
        },
    })
}

fn heading(text: &str) -> Option<(u8, &str)> {
    let rest = text.trim_start_matches('#');
    let level = u8::try_from(text.len() - rest.len()).ok()?;
    if !(1..=6).contains(&level) || !(rest.is_empty() || rest.starts_with([' ', '\t'])) {
        return None;
    }
    let title = rest.trim();
    let short = title.trim_end_matches('#');
    let is_closed = short.is_empty() || short.ends_with([' ', '\t']);
    Some((level, if is_closed { short.trim_end() } else { title }))
}

/// `---`, `***` or `___`, also with spaces between.
fn is_break(text: &str) -> bool {
    let mut signs = text.chars().filter(|sign| !matches!(sign, ' ' | '\t'));
    let Some(first) = signs.next().filter(|sign| "-*_".contains(*sign)) else {
        return false;
    };
    let mut count = 1;
    signs.all(|sign| {
        count += 1;
        sign == first
    }) && count >= 3
}

/// The width of the mark of a list item, and what follows it.
fn item(text: &str) -> Option<(usize, &str)> {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    let signs: &[char] = if digits == 0 {
        &['-', '*', '+']
    } else {
        &['.', ')']
    };
    let rest = text[digits..].strip_prefix(signs)?;
    let is_item = digits < 10 && (rest.is_empty() || rest.starts_with([' ', '\t']));
    is_item.then_some((digits + 1, rest))
}

/// The target of `[name]: target`.
fn definition(text: &str) -> Option<&str> {
    target(name(text)?)
}

/// What follows `[name]:`. `[^1]:` starts a note, which is text.
fn name(text: &str) -> Option<&str> {
    counted::add(text.len() as u64);
    let rest = text.strip_prefix('[')?;
    let (name, rest) = rest.split_once("]:")?;
    let is_name = !name.is_empty() && !name.starts_with('^') && !name.contains([']', '[']);
    is_name.then(|| rest.trim())
}

/// The target in `target "title"`. More words than a title make it a text.
fn target(text: &str) -> Option<&str> {
    let text = text.trim();
    let (target, rest) = match text.strip_prefix('<') {
        Some(inner) => inner.split_once('>')?,
        None => text.split_once([' ', '\t']).unwrap_or((text, "")),
    };
    let rest = rest.trim_start();
    let is_whole = rest.is_empty() || rest.starts_with(['"', '\'', '(']);
    (is_whole && !target.is_empty()).then_some(target)
}
