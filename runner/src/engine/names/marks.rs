//! How each name of a file is used, as far as the tokens and the tree say.

use super::super::facts::{
    FileText, Keyword, NameFlags, NameReach, NodeKind, Operator, SourceLanguage, TokenKind, Tokens,
};

/// One byte for each token.
#[derive(Debug)]
pub(in crate::engine) struct TokenMarks(Vec<u8>);

/// It names an item, a function, a member or an import. These have rows of their own, so such a
/// place is no use of the name.
const DECLARED: u8 = 1;
/// It makes a name inside of a function.
const MADE: u8 = 2;
/// It stands behind a dot or is the name of an argument.
const KEY: u8 = 4;
/// The first token of a closure.
const CLOSURE_FIRST: u8 = 8;
/// The last token of a closure.
const CLOSURE_LAST: u8 = 16;
/// The name can mean one that a type around it makes, such as a type parameter.
const REACHED: u8 = 32;
/// It names a field too, as `x` in `Point { x }`.
const FIELD: u8 = 64;

impl TokenMarks {
    /// The marks of `file`.
    pub(in crate::engine) fn new(file: &FileText<'_>) -> Self {
        let mut marks = Self(vec![0; file.tokens.len()]);
        let tree = file.tree;
        for item in &tree.items {
            marks.set(item.name, DECLARED);
        }
        for function in &tree.functions {
            marks.set(function.name, DECLARED);
        }
        for member in &tree.members {
            marks.set(member.name, DECLARED);
        }
        for import in &tree.imports {
            for &token in import.path.of(&tree.segments) {
                marks.set(token, DECLARED);
            }
        }
        for here in tree.imports.iter().filter_map(|import| import.here) {
            marks.set(here, DECLARED);
        }
        for name in &tree.import_names {
            marks.set(name.name, DECLARED);
            marks.set(name.here.unwrap_or(name.name), DECLARED);
        }
        for here in tree.exports.iter().filter_map(|own| own.here) {
            marks.set(here, DECLARED);
        }
        for name in tree
            .parameters
            .iter()
            .filter_map(|parameter| parameter.name)
        {
            marks.set(name, MADE);
        }
        for node in tree
            .nodes
            .iter()
            .filter(|node| node.kind == NodeKind::Define)
        {
            marks.set(node.token, MADE);
        }
        for name in tree.arguments.iter().filter_map(|argument| argument.name) {
            marks.set(name, KEY);
        }
        for name in &tree.names {
            let mark = match name.reach {
                NameReach::Function | NameReach::Until(_) => MADE,
                NameReach::Nowhere => KEY,
                NameReach::Field => FIELD,
            };
            marks.set(name.token, mark);
        }
        marks.reach(file);
        for closure in &tree.closures {
            marks.set(closure.span.first, CLOSURE_FIRST);
            marks.set(closure.span.last, CLOSURE_LAST);
        }
        marks
    }

    /// Marks each use of a name between the token that makes it and the last one that it reaches.
    fn reach(&mut self, file: &FileText<'_>) {
        let tokens = file.tokens;
        let names = file.tree.names.iter().filter_map(|name| match name.reach {
            NameReach::Until(last) => Some((name.token, last)),
            NameReach::Function | NameReach::Nowhere | NameReach::Field => None,
        });
        let mut names = names.peekable();
        // Types lie inside each other, so the last one that began is the first one that ends.
        let mut open: Vec<(u32, u32)> = Vec::new();
        let mut reached = vec![0_u32; tokens.names.len() as usize];
        let count = u32::try_from(tokens.len()).unwrap_or(u32::MAX);
        for token in names.peek().map_or(count, |&(first, _)| first)..count {
            let is_name = tokens.kind[token as usize] == TokenKind::Name;
            let name = tokens.value[token as usize];
            while let Some((_, ended)) = open.pop_if(|&mut (last, _)| last < token) {
                reached[ended as usize] -= 1;
            }
            while let Some((_, last)) = names.next_if(|&(first, _)| first <= token) {
                if is_name {
                    open.push((last, name));
                    reached[name as usize] += 1;
                }
            }
            if is_name && reached[name as usize] > 0 {
                self.set(token, REACHED);
            }
        }
    }

    /// True when a closure starts at `first` and one ends at `last`.
    pub(in crate::engine) fn is_closure(&self, first: u32, last: u32) -> bool {
        self.has(first, CLOSURE_FIRST) && self.has(last, CLOSURE_LAST)
    }

    /// How the name at `token` is used there. `None` for a declaration and for a macro.
    pub(in crate::engine) fn usage(&self, file: &FileText<'_>, token: u32) -> Option<NameFlags> {
        let usage = self.own_usage(file, token);
        if self.has(token, FIELD) {
            return Some(usage.unwrap_or_default().with(NameFlags::KEY));
        }
        usage
    }

    /// As [`TokenMarks::usage`], without the field of the same name.
    fn own_usage(&self, file: &FileText<'_>, token: u32) -> Option<NameFlags> {
        if self.has(token, DECLARED) || is_macro_name(file, token) {
            return None;
        }
        if self.has(token, MADE) {
            // `let MAX = f();` makes a name, but `let Unit = f();` compares with one.
            let is_large = file.language == SourceLanguage::Rust
                && file
                    .tokens
                    .text(token, file.text)
                    .first()
                    .is_some_and(u8::is_ascii_uppercase);
            return Some(if is_large {
                NameFlags::MADE_HERE.with(NameFlags::PLAIN)
            } else {
                NameFlags::MADE_HERE
            });
        }
        if self.has(token, KEY) {
            return Some(NameFlags::KEY);
        }
        let usage = written_usage(file, token);
        Some(if self.has(token, REACHED) && usage.has(NameFlags::PLAIN) {
            usage.with(NameFlags::MADE_HERE)
        } else {
            usage
        })
    }

    fn has(&self, token: u32, mark: u8) -> bool {
        self.0
            .get(token as usize)
            .is_some_and(|own| own & mark != 0)
    }

    fn set(&mut self, token: u32, mark: u8) {
        if let Some(own) = self.0.get_mut(token as usize) {
            *own |= mark;
        }
    }
}

/// True for `name` in `name!()`. A macro and a function can share a name.
fn is_macro_name(file: &FileText<'_>, token: u32) -> bool {
    file.language == SourceLanguage::Rust && operator(file.tokens, token + 1) == Some(Operator::Not)
}

/// From the tokens beside the name. Where they allow both, the answer is both: then no link
/// through the name is certain, and none is lost.
fn written_usage(file: &FileText<'_>, token: u32) -> NameFlags {
    let tokens = file.tokens;
    let before = token
        .checked_sub(1)
        .and_then(|index| operator(tokens, index));
    if matches!(
        before,
        Some(Operator::Dot | Operator::OptionalDot | Operator::PathSeparator)
    ) && has_name_before(tokens, token)
    {
        return NameFlags::KEY;
    }
    let after = operator(tokens, token + 1);
    let both = NameFlags::KEY.with(NameFlags::PLAIN);
    let is_first = matches!(
        before,
        Some(Operator::BraceOpen | Operator::Comma | Operator::Semicolon)
    );
    match file.language {
        // `Point { x: 1 }` and the type `fn(x: u8)`. A field that is declared has a row of its own.
        SourceLanguage::Rust
            if (is_first || before == Some(Operator::ParenOpen))
                && after == Some(Operator::Colon) =>
        {
            NameFlags::KEY
        }
        SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
            let is_optional = after == Some(Operator::Question)
                && operator(tokens, token + 2) == Some(Operator::Colon);
            let is_key = is_optional || after == Some(Operator::Colon);
            match (is_key, before) {
                // `case a, b:` and `(a, b) ? c, d : e` are rare, and they look like a key.
                (true, Some(Operator::Comma)) if !is_in_braces(tokens, token) => both,
                (true, _) if is_first => NameFlags::KEY,
                // Types only: `(a: A, ...b: B[]) => C`, `[a: A]` and `{ [a: string]: A }`.
                (true, Some(Operator::ParenOpen | Operator::BracketOpen | Operator::Ellipsis)) => {
                    NameFlags::KEY
                }
                // The members of an interface can stand without a separator.
                (true, None) if starts_line(tokens, token) => both,
                _ => NameFlags::PLAIN,
            }
        }
        // `Point{X: 1}` names a field, `map[string]int{key: 1}` reads a constant, and `case a, b:`
        // reads two. The types would tell.
        SourceLanguage::Go if after == Some(Operator::Colon) => both,
        // `class A(metaclass=B)`; the arguments of calls are marked by the tree.
        SourceLanguage::Python
            if after == Some(Operator::Equal)
                && matches!(before, Some(Operator::ParenOpen | Operator::Comma)) =>
        {
            both
        }
        SourceLanguage::Rust | SourceLanguage::Go | SourceLanguage::Python => NameFlags::PLAIN,
    }
}

/// `::a` and Go's `. "math"` start a path and do not continue one.
fn has_name_before(tokens: &Tokens, token: u32) -> bool {
    let Some(index) = token.checked_sub(2).map(|index| index as usize) else {
        return false;
    };
    if operator(tokens, token - 1) != Some(Operator::PathSeparator) {
        return true;
    }
    let is_keyword = |keyword: Keyword| tokens.value[index] == keyword.code();
    match tokens.kind[index] {
        TokenKind::Name => true,
        TokenKind::Keyword => [
            Keyword::SelfType,
            Keyword::SelfValue,
            Keyword::Super,
            Keyword::Crate,
        ]
        .into_iter()
        .any(is_keyword),
        // `Vec<u8>::new` and `<T as A>::new`.
        TokenKind::Operator => matches!(
            operator(tokens, token - 2),
            Some(Operator::Greater | Operator::ShiftRight)
        ),
        TokenKind::Number
        | TokenKind::Text
        | TokenKind::LineEnd
        | TokenKind::Indent
        | TokenKind::Dedent
        | TokenKind::Lifetime
        | TokenKind::TemplateStart
        | TokenKind::TemplateEnd
        | TokenKind::Markup
        | TokenKind::End => false,
    }
}

/// True when the token before the comma ends another key or its value: a look at eight tokens.
fn is_in_braces(tokens: &Tokens, token: u32) -> bool {
    let first = token.saturating_sub(8);
    let mut near = (first..token).rev();
    near.find_map(
        |index| match (tokens.kind[index as usize], operator(tokens, index)) {
            (TokenKind::Keyword, _) if tokens.value[index as usize] == Keyword::Case.code() => {
                Some(false)
            }
            (_, Some(Operator::Question | Operator::ParenOpen)) => Some(false),
            (_, Some(Operator::BraceOpen | Operator::Colon)) => Some(true),
            _ => None,
        },
    )
    .unwrap_or(false)
}

fn starts_line(tokens: &Tokens, token: u32) -> bool {
    tokens.is_after_break(token)
}

pub(super) fn operator(tokens: &Tokens, token: u32) -> Option<Operator> {
    let index = token as usize;
    if tokens.kind.get(index) != Some(&TokenKind::Operator) {
        return None;
    }
    Operator::from_code(*tokens.value.get(index)?)
}
