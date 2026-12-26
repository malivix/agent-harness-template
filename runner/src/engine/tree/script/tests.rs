//! Tests of both parts of the reader, the lexer and the tree.

mod facts;
mod functions;
mod growth;
mod random;
mod shapes;
mod tokens;

use std::fmt::Write as _;

use super::super::super::answer::Reason;
use super::super::super::facts::{SourceLanguage, TokenKind, Tokens, Tree};
use super::super::super::{Fuel, tokens as lex, tree as grow};

/// A file after both readers.
struct Read<'a> {
    text: &'a [u8],
    tokens: Tokens,
    tree: Tree,
    /// The steps of the lexer and of the tree reader.
    steps: (u64, u64),
}

/// Reads TypeScript without markup.
fn read(text: &str) -> Read<'_> {
    try_read(SourceLanguage::TypeScript, text.as_bytes()).expect("the file is read")
}

/// Reads a file that can have markup.
fn read_markup(text: &str) -> Read<'_> {
    try_read(SourceLanguage::Script, text.as_bytes()).expect("the file is read")
}

fn try_read(language: SourceLanguage, text: &[u8]) -> Result<Read<'_>, Reason> {
    let (mut tokens, mut tree) = (Tokens::default(), Tree::default());
    let mut lexing = Fuel::for_text(text.len());
    lex(language, text, &mut lexing, &mut tokens)?;
    let mut reading = Fuel::for_tree(tokens.len());
    grow(language, text, &tokens, &mut reading, &mut tree)?;
    Ok(Read {
        text,
        tokens,
        tree,
        steps: (lexing.spent(), reading.spent()),
    })
}

impl Read<'_> {
    fn gaps(&self) -> usize {
        self.tokens.gaps.len() + self.tree.gaps.len()
    }

    fn bytes(&self, first: u32, last: u32) -> String {
        let range =
            self.tokens.start[first as usize] as usize..self.tokens.end[last as usize] as usize;
        String::from_utf8(self.text[range].to_vec()).expect("the test text is UTF-8")
    }

    fn token(&self, token: u32) -> String {
        self.bytes(token, token)
    }

    /// All tokens as `Kind:text`, without the end.
    fn list(&self) -> Vec<String> {
        (0..self.tokens.len())
            .filter(|&index| self.tokens.kind[index] != TokenKind::End)
            .map(|index| {
                let text = self.token(u32::try_from(index).expect("a small file"));
                format!("{:?}:{text}", self.tokens.kind[index])
            })
            .collect()
    }

    /// The nodes with their children in brackets, and with their flags where they have some.
    fn shape(&self) -> String {
        let mut shape = String::new();
        let mut ends: Vec<usize> = Vec::new();
        for (index, node) in self.tree.nodes.iter().enumerate() {
            while ends.last().is_some_and(|&end| end <= index) {
                ends.pop();
                shape.push(')');
            }
            if !shape.is_empty() && !shape.ends_with('(') {
                shape.push(' ');
            }
            write!(shape, "{:?}", node.kind).expect("a string takes all");
            if node.flags != 0 {
                write!(shape, "+{}", node.flags).expect("a string takes all");
            }
            if node.size > 0 {
                shape.push('(');
                ends.push(index + 1 + node.size as usize);
            }
        }
        shape.extend(ends.iter().map(|_| ')'));
        shape
    }
}

/// The shape of a text that must be understood in full.
fn shape(text: &str) -> String {
    let read = read(text);
    assert_eq!(
        read.gaps(),
        0,
        "{text}: {:?} {:?}",
        read.tokens.gaps,
        read.tree.gaps
    );
    read.shape()
}
