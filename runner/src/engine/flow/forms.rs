//! From the tree of a function to its blocks: what branches and what repeats.

use super::super::answer::Reason;
use super::super::facts::{Keyword, Node, NodeKind, Operator, SourceLanguage};
use super::EdgeKind;
use super::lower::{Lowering, Part};
use super::maker::{Exit, Frame, FrameKind};
use super::writes::{WriteForm, guard, is_each};

impl Lowering<'_> {
    fn needed(&self, node: usize, kind: NodeKind) -> Result<usize, Reason> {
        self.child(node, kind).ok_or(Reason::UnknownForm)
    }

    /// Asks `condition` and goes on in the block where it holds.
    fn ask(&mut self, condition: usize, other: u32) -> Result<(), Reason> {
        let holds = self.make.block();
        self.open_text(condition);
        self.make.step(condition);
        self.test(self.part(condition), holds, other)?;
        self.make.start(holds);
        self.close_text();
        Ok(())
    }

    /// A loop, because there are chains of thousands of `else if`.
    pub(super) fn branch(&mut self, first: usize) -> Result<(), Reason> {
        let after = self.make.block();
        let mut node = first;
        loop {
            let condition = self.needed(node, NodeKind::Condition)?;
            let block = self.needed(node, NodeKind::Block)?;
            let next = self.layout.children(node).nth(2);
            if self.is_let_else(node) {
                let other = self.make.block();
                self.open_text(condition);
                self.make.step(condition);
                self.test(self.part(condition), after, other)?;
                self.close_text();
                self.make.start(other);
                self.block(block)?;
                break;
            }
            let Some(next) = next else {
                self.ask(condition, after)?;
                self.block(block)?;
                break;
            };
            let other = self.make.block();
            self.ask(condition, other)?;
            self.block(block)?;
            self.make.edge(after, EdgeKind::Next);
            self.make.start(other);
            if self.node(next).kind != NodeKind::If {
                self.block(next)?;
                break;
            }
            node = next;
        }
        self.make.edge(after, EdgeKind::Next);
        self.make.start(after);
        Ok(())
    }

    /// `let Some(x) = y else { return };`: its block runs when the pattern does not fit.
    fn is_let_else(&self, node: usize) -> bool {
        let token = self.node(node).token;
        self.layout.language == SourceLanguage::Rust
            && self.layout.keyword(token) != Some(Keyword::If)
    }

    pub(super) fn repeat(&mut self, node: usize) -> Result<(), Reason> {
        let own = self.node(node);
        let block = self.needed(node, NodeKind::Block)?;
        let condition = self.child(node, NodeKind::Condition);
        let children = self.layout.children(node);
        let (mut first, mut update, mut last) = (None, None, None);
        for child in children {
            match self.node(child) {
                part if part.kind == NodeKind::Statement && part.has(Node::UPDATE) => {
                    update = Some(child);
                }
                part if part.kind == NodeKind::Statement => first = Some(child),
                part if part.kind == NodeKind::Block && child != block => last = Some(child),
                _ => {}
            }
        }
        if let Some(first) = first {
            self.statement(first)?;
        }
        let each = condition.filter(|&asked| is_each(self.layout, self.node(asked).token));
        if let Some(each) = each {
            // What is walked over is computed once.
            self.open_text(each);
            self.run(self.part(each))?;
        }
        let (head, after) = (self.make.block(), self.make.block());
        let is_after = own.has(Node::AFTER);
        let again = if is_after || update.is_some() {
            self.make.block()
        } else {
            head
        };
        let other = if last.is_some() {
            self.make.block()
        } else {
            after
        };
        self.make.edge(head, EdgeKind::Next);
        self.make.start(head);
        match condition {
            Some(condition) if each.is_some() => {
                self.make.step(condition);
                let next = self.make.block();
                self.make.edge(next, EdgeKind::True);
                self.make.edge(other, EdgeKind::False);
                self.make.start(next);
                self.close_text();
            }
            Some(condition) if !is_after => self.ask(condition, other)?,
            _ => {}
        }
        let resume = update
            .or(condition.filter(|_| is_after))
            .map_or(own.token, |part| self.node(part).token);
        self.make.push(Frame {
            token: own.token,
            end: self.layout.end(node),
            kind: FrameKind::Loop(again, resume),
            after,
        });
        self.block(block)?;
        self.make.pop();
        if again != head {
            self.make.edge(again, EdgeKind::Next);
            self.make.start(again);
        }
        if let Some(update) = update {
            self.statement(update)?;
        } else if let Some(condition) = condition.filter(|_| is_after) {
            self.ask(condition, other)?;
        }
        self.make.edge(head, EdgeKind::Back);
        if let Some(last) = last {
            self.make.start(other);
            self.block(last)?;
            self.make.edge(after, EdgeKind::Next);
        }
        self.make.start(after);
        Ok(())
    }

    pub(super) fn switch(&mut self, node: usize) -> Result<(), Reason> {
        let layout = self.layout;
        let own = self.node(node);
        let mut arms = Vec::new();
        for child in layout.children(node) {
            if self.node(child).kind == NodeKind::Condition {
                self.value(child)?;
            } else {
                arms.push((child, self.make.block()));
            }
        }
        self.work.draw(arms.len() as u64)?;
        let after = self.make.block();
        let default = arms.iter().find(|&&(arm, _)| self.is_default(arm));
        let default = default.map(|&(_, block)| block);
        let last = arms.iter().rposition(|&(arm, _)| !self.is_default(arm));
        // `match` has an arm for each value, and `select` waits for one.
        let is_sure = default.is_none()
            && (layout.language == SourceLanguage::Rust
                || layout.keyword(own.token) == Some(Keyword::Select));
        if last.is_none() {
            self.make.edge(default.unwrap_or(after), EdgeKind::Next);
        }
        if let Some(default) = default {
            // Its body can stand before the question that leads to it.
            self.make.foresee(default);
        }
        let mut test = self.make.current;
        if last.is_some() && arms.first().is_some_and(|&(arm, _)| self.is_default(arm)) {
            // Its body comes between this block and the first question.
            test = self.make.block();
            self.make.edge(test, EdgeKind::Next);
        }
        self.make.push(Frame {
            token: own.token,
            end: self.layout.end(node),
            kind: FrameKind::Switch,
            after,
        });
        for (index, &(arm, body)) in arms.iter().enumerate() {
            let condition = self.child(arm, NodeKind::Condition);
            if self.is_default(arm) {
                self.make.start(body);
                if let Some(condition) = condition {
                    self.value(condition)?;
                }
            } else {
                let is_last = last == Some(index);
                let next = if is_last {
                    default.unwrap_or(after)
                } else {
                    self.make.block()
                };
                if self.make.current != test {
                    self.make.start(test);
                }
                self.arm(condition, body, (!is_last || !is_sure).then_some(next))?;
                test = next;
            }
            let block = self.needed(arm, NodeKind::Block)?;
            self.block(block)?;
            let next = arms
                .get(index + 1)
                .filter(|_| self.node(arm).has(Node::FALLS_THROUGH));
            self.make
                .edge(next.map_or(after, |&(_, other)| other), EdgeKind::Next);
        }
        self.make.pop();
        self.make.start(after);
        Ok(())
    }

    fn is_default(&self, arm: usize) -> bool {
        self.node(arm).kind == NodeKind::DefaultArm
            && self
                .child(arm, NodeKind::Condition)
                .is_none_or(|condition| guard(self.layout, condition).is_none())
    }

    /// Asks whether an arm fits, and goes on in its `body`. Without `other` it fits for sure.
    fn arm(
        &mut self,
        condition: Option<usize>,
        body: u32,
        other: Option<u32>,
    ) -> Result<(), Reason> {
        let Some(condition) = condition else {
            self.make.edge(body, EdgeKind::True);
            self.make.start(body);
            return Ok(());
        };
        let whole = self.part(condition);
        self.open_text(condition);
        self.make.step(condition);
        let guard = guard(self.layout, condition);
        let nodes = self.layout.nodes;
        let pattern = Part {
            last_node: guard.map_or(whole.last_node, |guard| {
                let is_before = |&node: &usize| nodes[node].token < guard;
                let inside = (whole.node..whole.last_node).take_while(is_before);
                whole.node + inside.count()
            }),
            end: guard.unwrap_or(whole.end),
            ..whole
        };
        self.run(pattern)?;
        let fits = if guard.is_some() {
            self.make.block()
        } else {
            body
        };
        self.make.edge(fits, EdgeKind::True);
        if let Some(other) = other {
            self.make.edge(other, EdgeKind::False);
        }
        self.make.start(fits);
        if let Some(guard) = guard {
            self.write_until(guard, WriteForm::OnMatch);
            let part = Part {
                node: pattern.last_node,
                start: guard + 1,
                ..whole
            };
            self.test(part, body, other.unwrap_or(body))?;
            self.make.start(body);
        }
        self.close_text();
        Ok(())
    }

    pub(super) fn guarded(&mut self, node: usize) -> Result<(), Reason> {
        let token = self.node(node).token;
        let (after, caught) = (self.make.block(), self.make.block());
        let depth = self.make.frames.len();
        let done = Exit::To(after, depth, EdgeKind::Next);
        let last = self.child(node, NodeKind::Finally);
        let frame = |kind| Frame {
            token,
            end: self.layout.end(node),
            kind,
            after,
        };
        let finally = self.make.block();
        if last.is_some() {
            self.make
                .push(frame(FrameKind::Finally(finally, Vec::new())));
        }
        let has_handler = self.child(node, NodeKind::Handler).is_some();
        if has_handler {
            self.make.push(frame(FrameKind::Try(caught)));
        }
        self.make.cut();
        let mut children = self.layout.children(node);
        self.block(children.next().ok_or(Reason::UnknownForm)?)?;
        if has_handler {
            self.make.pop();
        }
        let children: Vec<usize> = children.collect();
        let other = children
            .iter()
            .find(|&&own| self.node(own).kind == NodeKind::Block);
        if let Some(&other) = other {
            self.make.cut();
            self.block(other)?;
        }
        self.make.exit(done);
        if has_handler {
            self.make.start(caught);
            for &child in &children {
                if self.node(child).kind == NodeKind::Handler {
                    self.handler(child, done)?;
                }
            }
            self.make.exit(Exit::Raise);
        }
        if let Some(last) = last {
            let waiting = match self.make.pop().map(|popped| popped.kind) {
                Some(FrameKind::Finally(_, waiting)) => waiting,
                _ => Vec::new(),
            };
            self.make.start(finally);
            self.block(self.needed(last, NodeKind::Block)?)?;
            for exit in waiting {
                self.make.exit(exit);
            }
        }
        self.make.start(after);
        Ok(())
    }

    /// The block of a `with` in Python. What it opened can end an error, as `suppress(E)` does, and
    /// then control goes on behind the block. Nobody can tell from the text, so both ways are there.
    pub(super) fn managed(&mut self, node: usize) -> Result<(), Reason> {
        let (after, caught) = (self.make.block(), self.make.block());
        self.make.push(Frame {
            token: self.node(node).token,
            end: self.layout.end(node),
            kind: FrameKind::Try(caught),
            after,
        });
        self.make.cut();
        self.block(node)?;
        self.make.pop();
        self.make.edge(after, EdgeKind::Next);
        self.make.start(caught);
        self.make.edge(after, EdgeKind::Next);
        self.make.exit(Exit::Raise);
        self.make.start(after);
        Ok(())
    }

    /// Goes on where the handler does not take the error.
    fn handler(&mut self, node: usize, done: Exit) -> Result<(), Reason> {
        let layout = self.layout;
        if layout.operator(self.node(node).token + 1) == Some(Operator::Star) {
            // More than one `except*` can run.
            return Err(Reason::UnknownForm);
        }
        let next = self.make.block();
        let block = self.needed(node, NodeKind::Block)?;
        match self.child(node, NodeKind::Condition) {
            // `catch (e)` takes all.
            Some(condition) if layout.is_script() => self.value(condition)?,
            Some(condition) => {
                let fits = self.make.block();
                self.arm(Some(condition), fits, Some(next))?;
            }
            None => {}
        }
        self.block(block)?;
        self.make.exit(done);
        self.make.start(next);
        Ok(())
    }

    pub(super) fn ternary(&mut self, node: usize) -> Result<(), Reason> {
        let layout = self.layout;
        let (after, other) = (self.make.block(), self.make.block());
        let is_tested = |&child: &usize| layout.nodes[child].has(Node::TESTED);
        let tested = layout.children(node).find(is_tested);
        self.ask(tested.ok_or(Reason::UnknownForm)?, other)?;
        let mut values = layout.children(node).filter(|child| !is_tested(child));
        let (first, second) = (values.next(), values.next());
        self.value(first.ok_or(Reason::UnknownForm)?)?;
        self.make.edge(after, EdgeKind::Next);
        self.make.start(other);
        self.value(second.ok_or(Reason::UnknownForm)?)?;
        self.make.edge(after, EdgeKind::Next);
        self.make.start(after);
        Ok(())
    }
}
