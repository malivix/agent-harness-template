//! From the tree of a function to its blocks: jumps and labels.

use super::super::answer::Reason;
use super::super::facts::{Keyword, Node, NodeKind, Operator, SourceLanguage, TokenKind};
use super::lower::Lowering;
use super::maker::{Exit, Frame, FrameKind, Maker};
use super::{EdgeKind, Layout};

impl Lowering<'_> {
    /// Leaves a part of the function: `return`, `throw`, `?`, `break` or `continue`.
    pub(super) fn leave(&mut self, node: usize) -> Result<(), Reason> {
        let own = self.node(node);
        let is_loop = |frame: &Frame| matches!(frame.kind, FrameKind::Loop(..));
        let layout = self.layout;
        let label = own.token + 1;
        let has_name = |frame: &Frame| {
            // `continue 'a` never means a block, and `break a` never a `try`.
            is_named(layout, frame.token, layout.value(label))
                && !matches!(frame.kind, FrameKind::Try(_) | FrameKind::Finally(..))
        };
        // Rust and Python have no `break` out of a `match`.
        let leaves_switch = own.kind == NodeKind::Break
            && (layout.is_script() || layout.language == SourceLanguage::Go);
        let is_continue = own.kind == NodeKind::Continue;
        let is_target = |frame: &Frame| {
            if own.kind == NodeKind::Return {
                frame.kind == FrameKind::Async
            } else if own.has(Node::LABELED) {
                has_name(frame) && (!is_continue || is_loop(frame))
            } else {
                is_loop(frame) || (leaves_switch && frame.kind == FrameKind::Switch)
            }
        };
        let is_error = own.has(Node::ON_ERROR) && own.kind == NodeKind::Return;
        let kind = if is_error {
            EdgeKind::Error
        } else {
            EdgeKind::Next
        };
        let found = self.make.frames.iter().rposition(is_target);
        let exit = if own.kind == NodeKind::Throw {
            Exit::Raise
        } else if let Some(at) = found {
            let frame = &self.make.frames[at];
            if let (FrameKind::Loop(again, resume), true) = (&frame.kind, is_continue) {
                self.make
                    .jumps
                    .push((self.make.current, own.token, *resume));
                Exit::To(*again, at + 1, EdgeKind::Back)
            } else {
                if own.kind == NodeKind::Break {
                    self.make
                        .jumps
                        .push((self.make.current, own.token, frame.end));
                }
                Exit::To(frame.after, at, kind)
            }
        } else if own.kind == NodeKind::Return {
            Exit::To(Maker::EXIT, 0, kind)
        } else {
            return Err(Reason::UnknownForm);
        };
        self.make.exit(exit);
        if is_error {
            self.make.cut();
        } else {
            self.make.start_dead();
        }
        Ok(())
    }

    pub(super) fn goto(&mut self, token: u32, name: u32) {
        match self.labels.get(&name) {
            Some(&(block, label)) => {
                self.make.jumps.push((self.make.current, token, label));
                self.make.edge(block, EdgeKind::Back);
            }
            None => self.jumps.push((self.make.current, token, name)),
        }
        self.make.start_dead();
    }

    /// Starts a block when a label stands before `token`.
    pub(super) fn place_labels(&mut self, token: u32) {
        if !self.has_goto || label_before(self.layout, token).is_none() {
            return;
        }
        self.make.cut();
        let mut place = token;
        while let Some(label) = label_before(self.layout, place) {
            self.labels
                .insert(self.layout.value(label), (self.make.current, label));
            place = label;
        }
    }

    pub(super) fn join_jumps(&mut self) -> Result<(), Reason> {
        for (from, token, name) in std::mem::take(&mut self.jumps) {
            let &(block, label) = self.labels.get(&name).ok_or(Reason::UnknownForm)?;
            self.make.jumps.push((from, token, label));
            self.make.edge_from(from, block, EdgeKind::Next);
        }
        Ok(())
    }
}

/// True when a label names what starts at `token`.
pub(super) fn has_label(layout: &Layout<'_>, token: u32) -> bool {
    layout.kind(token) == TokenKind::Lifetime || label_before(layout, token).is_some()
}

/// True when the label with this value names what starts at `token`.
fn is_named(layout: &Layout<'_>, token: u32, label: u32) -> bool {
    if layout.language == SourceLanguage::Rust {
        return layout.kind(token) == TokenKind::Lifetime && layout.value(token) == label;
    }
    let mut place = token;
    while let Some(own) = label_before(layout, place) {
        if layout.value(own) == label {
            return true;
        }
        place = own;
    }
    false
}

/// The `a` in `a: for`, and not that in `case b, a:`.
fn label_before(layout: &Layout<'_>, token: u32) -> Option<u32> {
    let label = token.checked_sub(2)?;
    let is_first = matches!(
        layout.operator_before(label),
        None | Some(
            Operator::BraceOpen
                | Operator::BraceClose
                | Operator::ParenClose
                | Operator::Semicolon
                | Operator::Colon
        )
    );
    let is_label = layout.operator_before(token) == Some(Operator::Colon)
        && layout.kind(label) == TokenKind::Name
        && layout.keyword_before(label) != Some(Keyword::Case);
    (is_label && is_first).then_some(label)
}
