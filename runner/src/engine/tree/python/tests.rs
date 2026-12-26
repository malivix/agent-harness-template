//! What all tests of the reader for Python use: a file with its tokens and its tree.

mod damage;
mod marks;
mod second_reader;
mod shapes;

use super::super::super::Fuel;
use super::super::super::answer::Reason;
use super::super::super::facts::{Node, NodeKind, SourceLanguage, TokenSpan, Tokens, Tree};
use super::super::super::lexer::tokens;
use super::super::tree;

struct File<'a> {
    text: &'a str,
    tokens: Tokens,
    tree: Tree,
    steps: u64,
}

fn read(text: &str) -> Result<File<'_>, Reason> {
    let language = SourceLanguage::Python;
    let mut into = Tokens::default();
    let bytes = text.as_bytes();
    tokens(language, bytes, &mut Fuel::for_text(bytes.len()), &mut into)?;
    let mut found = Tree::default();
    let mut fuel = Fuel::for_tree(into.len());
    tree(language, bytes, &into, &mut fuel, &mut found)?;
    Ok(File {
        text,
        tokens: into,
        tree: found,
        steps: fuel.spent(),
    })
}

/// A file that must be understood as a whole.
fn file(text: &str) -> File<'_> {
    let file = read(text).unwrap();
    assert_eq!(file.tree.gaps, [], "{text}");
    file
}

impl File<'_> {
    fn text(&self, token: u32) -> &str {
        let bytes = self.tokens.text(token, self.text.as_bytes());
        std::str::from_utf8(bytes).unwrap()
    }

    /// The bytes of a span, as written.
    fn span(&self, span: TokenSpan) -> &str {
        let start = self.tokens.start[span.first as usize] as usize;
        &self.text[start..self.tokens.end[span.last as usize] as usize]
    }

    /// The tree in one line: `!` for a flag, the count, the name, and what is below in brackets.
    fn shape(&self) -> String {
        let mut shown = String::new();
        let mut ends: Vec<u32> = Vec::new();
        for (index, node) in (0..).zip(&self.tree.nodes) {
            while ends.last().is_some_and(|&end| end <= index) {
                ends.pop();
                shown.push(')');
            }
            if !shown.is_empty() && !shown.ends_with('(') {
                shown.push(' ');
            }
            shown.push_str(&self.node(*node));
            if node.size > 0 {
                shown.push('(');
                ends.push(index + 1 + node.size);
            }
        }
        shown.push_str(&")".repeat(ends.len()));
        shown
    }

    fn node(&self, node: Node) -> String {
        let flag = if node.flags > 0 { "!" } else { "" };
        let count = match node.count {
            0 => String::new(),
            count => count.to_string(),
        };
        let has_name = matches!(
            node.kind,
            NodeKind::Define | NodeKind::Assign | NodeKind::Call | NodeKind::Function
        );
        let name = if has_name { self.text(node.token) } else { "" };
        let mark = if has_name { ":" } else { "" };
        format!("{:?}{flag}{count}{mark}{name}", node.kind)
    }
}
