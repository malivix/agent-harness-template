//! From the tree of a function to its blocks: the statements.
//!
//! Every part runs in the order of the language. The tree leaves out brackets and where a value
//! ends, so the tokens are read along with it ([`Layout`]).
//!
//! - A block below a `try` leads to the handler as well.
//! - A `finally` stands once in the graph. All ways into it join there, and one goes out for each
//!   place that waits behind it. So a way can come in by a `return` and go out as if there was
//!   none: more ways than there are, and never fewer.
//! - `defer f(x)` computes `x` where it stands. The call at the end of the function is no step.
//! - A closure or a function inside is one value. Its own statements are no steps.

use std::cmp::Reverse;
use std::collections::HashMap;

use super::super::Work;
use super::super::answer::Reason;
use super::super::facts::{Keyword, Node, NodeKind, Operator, SourceLanguage, TokenKind};
use super::jumps::has_label;
use super::maker::{Act, Frame, FrameKind, Maker, number};
use super::writes::{Write, WriteForm, writes};
use super::{EdgeKind, FlowGraph, Layout};

/// A run of nodes and the tokens that belong to them.
#[derive(Clone, Copy, Debug)]
pub(super) struct Part {
    pub(super) node: usize,
    pub(super) last_node: usize,
    pub(super) start: u32,
    pub(super) end: u32,
}

#[derive(Debug)]
pub(super) struct Lowering<'a> {
    pub(super) layout: &'a Layout<'a>,
    pub(super) work: &'a Work,
    pub(super) make: Maker,
    /// Sorted by the part that computes the value, and then by the time.
    writes: Vec<Write>,
    /// For each statement or condition that is open, the rows of `writes` that are left.
    texts: Vec<(usize, usize)>,
    /// The last block that wrote each name.
    written: HashMap<u32, u32>,
    /// The block at each label, and the jumps that wait for theirs. Only Go has `goto`.
    pub(super) labels: HashMap<u32, (u32, u32)>,
    pub(super) jumps: Vec<(u32, u32, u32)>,
    pub(super) has_goto: bool,
    /// The names of the results in Go, which a `return` alone reads.
    results: Vec<u32>,
}

/// Makes the graph of the function that `layout` describes.
pub(in crate::engine) fn lower(layout: &Layout<'_>, work: &Work) -> Result<FlowGraph, Reason> {
    // Some passes over the tokens and the nodes. A part that is read again draws again.
    work.draw(u64::from(layout.count()) * 3 + layout.nodes.len() as u64 * 4)?;
    let mut writes = writes(layout);
    // In `a = b = c` the inner one is written first.
    writes.sort_by_key(|write| (write.around, write.at, Reverse(write.node)));
    let tokens = 0..layout.count();
    let mut lowering = Lowering {
        layout,
        work,
        make: Maker::new(),
        writes,
        texts: Vec::new(),
        written: HashMap::new(),
        labels: HashMap::new(),
        jumps: Vec::new(),
        has_goto: tokens
            .into_iter()
            .any(|token| layout.keyword(token) == Some(Keyword::Goto)),
        results: results(layout).collect(),
    };
    for child in layout.children(0) {
        if layout.nodes[child].kind == NodeKind::Condition {
            lowering.value(child)?;
        } else {
            lowering.one(child)?;
        }
    }
    lowering.make.edge(Maker::EXIT, EdgeKind::Next);
    lowering.join_jumps()?;
    lowering.make.finish(layout.function, lowering.writes, work)
}

/// The tokens of the named results of Go. They stand before the brace of the body.
pub(in crate::engine) fn results<'a>(layout: &'a Layout<'_>) -> impl Iterator<Item = u32> + 'a {
    let is_go = layout.language == SourceLanguage::Go;
    let body = layout.children(0).next().filter(|_| is_go).unwrap_or(0);
    let first = layout.children(body).next();
    let is_before = |&node: &usize| layout.nodes[node].token < layout.nodes[body].token;
    let made = first.filter(is_before).map(|node| layout.children(node));
    made.into_iter()
        .flatten()
        .map(|child| layout.nodes[child].token)
}

/// True for a `return` without a value.
pub(in crate::engine) fn is_bare_return(layout: &Layout<'_>, node: usize) -> bool {
    let own = layout.nodes[node];
    own.kind == NodeKind::Return
        && layout.keyword(own.token) == Some(Keyword::Return)
        && (layout.operator(own.token + 1) == Some(Operator::Semicolon)
            || layout.opening(own.token + 1).is_some()
            || layout.kind(own.token + 1) == TokenKind::LineEnd)
}

impl Lowering<'_> {
    pub(super) fn node(&self, node: usize) -> Node {
        self.layout.nodes[node]
    }

    pub(super) fn part(&self, node: usize) -> Part {
        Part {
            node: node + 1,
            last_node: self.layout.after(node),
            start: self.node(node).token,
            end: self.layout.end(node),
        }
    }

    pub(super) fn child(&self, node: usize, kind: NodeKind) -> Option<usize> {
        let mut children = self.layout.children(node);
        children.find(|&child| self.node(child).kind == kind)
    }

    /// The statements of a block, or the value of an arm.
    pub(super) fn block(&mut self, node: usize) -> Result<(), Reason> {
        let layout = self.layout;
        let own = self.node(node);
        // A label with its colon, and `async`.
        let words = (own.token..own.token + 3).take_while(|&token| layout.closing(token).is_none());
        let is_async = layout.language == SourceLanguage::Rust
            && words
                .into_iter()
                .any(|token| layout.keyword(token) == Some(Keyword::Async));
        if is_async {
            return self.framed(node, FrameKind::Async);
        }
        if has_label(layout, own.token) {
            return self.framed(node, FrameKind::Block);
        }
        self.statements(node)
    }

    /// Something that a jump can leave, and that is no loop and no `switch`.
    fn framed(&mut self, node: usize, frame: FrameKind) -> Result<(), Reason> {
        let after = self.make.block();
        self.make.push(Frame {
            token: self.node(node).token,
            end: self.layout.end(node),
            kind: frame,
            after,
        });
        let kind = self.node(node).kind;
        if kind == NodeKind::Block {
            self.statements(node)?;
        } else if kind == NodeKind::If {
            self.branch(node)?;
        } else {
            self.guarded(node)?;
        }
        self.make.pop();
        self.make.edge(after, EdgeKind::Next);
        self.make.start(after);
        Ok(())
    }

    fn statements(&mut self, node: usize) -> Result<(), Reason> {
        let layout = self.layout;
        for child in layout.children(node) {
            self.place_labels(self.node(child).token);
            let is_block = self.node(child).kind == NodeKind::Block;
            if is_block && layout.language == SourceLanguage::Python {
                self.managed(child)?;
            } else {
                self.one(child)?;
            }
        }
        if layout.language == SourceLanguage::Go {
            // `end: }`.
            self.place_labels(layout.end(node).saturating_sub(1));
        }
        Ok(())
    }

    /// One statement of a block.
    fn one(&mut self, node: usize) -> Result<(), Reason> {
        let own = self.node(node);
        if own.kind == NodeKind::Statement {
            return self.statement(node);
        }
        if matches!(own.kind, NodeKind::If | NodeKind::Try) && has_label(self.layout, own.token) {
            return self.framed(node, FrameKind::Block);
        }
        if has_blocks(own.kind) {
            return self.structured(node);
        }
        self.make.step(node);
        self.run(Part {
            node,
            last_node: self.layout.after(node),
            start: own.token,
            end: self.layout.end(node),
        })
    }

    pub(super) fn statement(&mut self, node: usize) -> Result<(), Reason> {
        let token = self.node(node).token;
        if self.layout.keyword(token) == Some(Keyword::Goto) {
            self.make.step(node);
            self.goto(token, self.layout.value(token + 1));
            return Ok(());
        }
        self.value(node)
    }

    /// A statement, or a condition that is asked only for its value.
    pub(super) fn value(&mut self, node: usize) -> Result<(), Reason> {
        self.open_text(node);
        self.make.step(node);
        self.run(self.part(node))?;
        self.close_text();
        Ok(())
    }

    /// Everything that has blocks of its own.
    pub(super) fn structured(&mut self, node: usize) -> Result<(), Reason> {
        let kind = self.node(node).kind;
        if kind == NodeKind::Block {
            self.block(node)
        } else if kind == NodeKind::If {
            self.branch(node)
        } else if kind == NodeKind::Loop {
            self.repeat(node)
        } else if kind == NodeKind::Switch {
            self.switch(node)
        } else if kind == NodeKind::Try {
            self.guarded(node)
        } else {
            self.ternary(node)
        }
    }

    pub(super) fn open_text(&mut self, node: usize) {
        let around = number(node);
        let first = self.writes.partition_point(|write| write.around < around);
        let count = self.writes[first..]
            .iter()
            .take_while(|write| write.around == around)
            .count();
        self.texts.push((first, first + count));
    }

    /// Does the writes that are left.
    pub(super) fn close_text(&mut self) {
        self.write_until(u32::MAX, WriteForm::Always);
        self.write_until(u32::MAX, WriteForm::OnMatch);
        self.texts.pop();
    }

    /// Does the next writes of this form that come up to `token`.
    pub(super) fn write_until(&mut self, token: u32, form: WriteForm) {
        while let Some(&(next, last)) = self.texts.last() {
            let Some(write) = self.writes[next..last].first() else {
                return;
            };
            if write.at > token || write.form != form {
                return;
            }
            self.write_next();
        }
    }

    pub(super) fn write_next(&mut self) {
        let Some((next, _)) = self.texts.last_mut().filter(|(next, last)| next < last) else {
            return;
        };
        let index = *next;
        *next += 1;
        let node = self.writes[index].node;
        let name = self.layout.value(self.layout.nodes[node as usize].token);
        if self.make.needs_cut() {
            self.make.cut();
        }
        self.make.act(Act::Write(number(index)));
        self.make.wrote();
        self.written.insert(name, self.make.current);
    }

    /// Runs plain tokens. A block never reads a name that it wrote before, so what reaches its
    /// start reaches each of its reads.
    pub(super) fn read(&mut self, start: u32, end: u32) {
        let mut first = start;
        for token in start..end {
            let next = self
                .texts
                .last()
                .and_then(|&(next, last)| self.writes[next..last].first().map(|write| write.at));
            let is_write = next.is_some_and(|at| at <= token);
            if !is_write && !self.is_written_here(token) {
                continue;
            }
            self.tokens(first, token);
            first = token;
            if is_write {
                self.write_until(token, WriteForm::Always);
            }
            if self.is_written_here(token) {
                self.make.cut();
            }
        }
        self.tokens(first, end);
    }

    fn tokens(&mut self, start: u32, end: u32) {
        if start < end {
            self.make.act(Act::Tokens(start, end));
        }
    }

    fn is_written_here(&self, token: u32) -> bool {
        let is_here = |name: u32| self.written.get(&name) == Some(&self.make.current);
        let kind = self.layout.kind(token);
        if kind == TokenKind::Name {
            is_here(self.layout.value(token))
        } else if kind == TokenKind::Text {
            // The names in a text of Rust.
            let names = &self.layout.tokens.text_names;
            let first = names.partition_point(|name| name.token < token);
            let mut inside = names[first..].iter().take_while(|name| name.token == token);
            inside.any(|name| is_here(name.name))
        } else {
            let mut results = self.results.iter();
            self.layout.keyword(token) == Some(Keyword::Return)
                && results.any(|&result| is_here(self.layout.value(result)))
        }
    }

    /// A function or closure inside: a value that uses names around it, nobody knows when.
    pub(super) fn inner_function(&mut self, node: usize, start: u32, end: u32) {
        self.read(start, end);
        let inside = node..self.layout.after(node);
        for own in &self.layout.nodes[inside] {
            if own.kind == NodeKind::Assign {
                let name = self.layout.value(own.token);
                self.written.insert(name, self.make.current);
                self.make.wrote();
            }
        }
    }
}

/// True for what [`Lowering::structured`] knows.
fn has_blocks(kind: NodeKind) -> bool {
    matches!(
        kind,
        NodeKind::Block
            | NodeKind::If
            | NodeKind::Loop
            | NodeKind::Switch
            | NodeKind::Try
            | NodeKind::Ternary
    )
}
