//! The tree reader for Go: the shape of each statement, the marks, and what happens to code that
//! is damaged.

mod damage;
mod marks;
mod nodes;

use super::super::super::Fuel;
use super::super::super::answer::Reason;
use super::super::super::facts::{Node, NodeKind, SourceLanguage, TokenSpan, Tokens, Tree};

/// A file that was read, with what its places mean.
struct Parsed {
    text: String,
    tokens: Tokens,
    tree: Tree,
}

fn lex(text: &str) -> Tokens {
    let mut tokens = Tokens::default();
    let mut fuel = Fuel::for_text(text.len());
    let go = SourceLanguage::Go;
    super::super::super::tokens(go, text.as_bytes(), &mut fuel, &mut tokens).unwrap();
    tokens
}

fn try_parse(text: &str) -> Result<(Parsed, u64), Reason> {
    let (tokens, mut tree) = (lex(text), Tree::default());
    let mut fuel = Fuel::for_tree(tokens.len());
    let go = SourceLanguage::Go;
    super::super::tree(go, text.as_bytes(), &tokens, &mut fuel, &mut tree)?;
    let text = text.to_owned();
    Ok((Parsed { text, tokens, tree }, fuel.spent()))
}

/// Reads a file that must have no gap.
fn parse(text: &str) -> Parsed {
    let parsed = try_parse(text).unwrap().0;
    assert_eq!(parsed.gaps(), [""; 0], "{text}");
    parsed
}

/// Reads statements inside of a function.
fn body(text: &str) -> Parsed {
    parse(&format!("func f() {{\n{text}\n}}\n"))
}

impl Parsed {
    fn token(&self, token: u32) -> &str {
        std::str::from_utf8(self.tokens.text(token, self.text.as_bytes())).unwrap()
    }

    fn span(&self, span: TokenSpan) -> &str {
        let start = self.tokens.start[span.first as usize] as usize;
        &self.text[start..self.tokens.end[span.last as usize] as usize]
    }

    fn gaps(&self) -> Vec<&str> {
        let gaps = self.tree.gaps.iter();
        gaps.map(|gap| self.span(gap.span)).collect()
    }

    /// True when a bracket behind the name of a type made names.
    fn list_of_types(&self) -> bool {
        !self.tree.names.is_empty()
    }

    /// All nodes as `Kind+flags*count:token(below)`, without what is 0 or none.
    fn shape(&self) -> String {
        self.shape_of(0, self.tree.nodes.len())
    }

    /// The nodes in the body of the first function.
    fn inside(&self) -> String {
        let block = 1;
        assert_eq!(self.tree.nodes[block].kind, NodeKind::Block);
        let below = self.tree.nodes[block].size as usize;
        self.shape_of(block + 1, block + 1 + below)
    }

    fn shape_of(&self, mut place: usize, end: usize) -> String {
        let mut parts = Vec::new();
        while place < end {
            let node = self.tree.nodes[place];
            let next = place + 1 + node.size as usize;
            let mut part = self.node_text(node);
            if node.size > 0 {
                part = format!("{part}({})", self.shape_of(place + 1, next));
            }
            parts.push(part);
            place = next;
        }
        parts.join(" ")
    }

    fn node_text(&self, node: Node) -> String {
        let mut text = format!("{:?}", node.kind);
        if node.flags > 0 {
            text = format!("{text}+{}", node.flags);
        }
        if node.count > 0 {
            text = format!("{text}*{}", node.count);
        }
        let named = matches!(
            node.kind,
            NodeKind::Function | NodeKind::Assign | NodeKind::Define | NodeKind::Call
        );
        if named {
            text = format!("{text}:{}", self.token(node.token));
        }
        text
    }
}
