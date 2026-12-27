//! From the tree of a function to its blocks: values, and `&&`, `||` and `??` inside them.

use super::super::answer::Reason;
use super::super::facts::{Keyword, NodeKind, Operator, SourceLanguage, TokenKind, Tokens};
use super::EdgeKind;
use super::layout::{assigns, decides, is_logic};
use super::lower::{Lowering, Part};
use super::writes::WriteForm;

/// Where a value leads.
#[derive(Clone, Copy, Debug)]
enum Goal {
    /// To this block, whatever it is.
    Value(u32),
    /// To the first block when it holds, or else to the second.
    Test(u32, u32),
}

impl Lowering<'_> {
    /// Runs `part` from left to right. Only the values behind `&&` and its like can be left out.
    pub(super) fn run(&mut self, part: Part) -> Result<(), Reason> {
        let mut place = part.start;
        let mut node = part.node;
        while node < part.last_node {
            let own = self.node(node);
            let after = self.layout.after(node);
            let end = self.layout.end(node).min(part.end);
            match own.kind {
                NodeKind::And | NodeKind::Or | NodeKind::Coalesce => {
                    let rest = Part {
                        node,
                        start: place,
                        ..part
                    };
                    let done = self.operators(rest, part.start)?;
                    (node, place) = (done.last_node, done.end);
                    continue;
                }
                NodeKind::Define
                | NodeKind::Assign
                | NodeKind::Call
                | NodeKind::Await
                | NodeKind::ListLoop
                | NodeKind::ListFilter => {
                    node += 1;
                    continue;
                }
                NodeKind::Function | NodeKind::Closure => {
                    self.read(place, own.token);
                    self.inner_function(node, place.max(own.token), end);
                    place = place.max(end);
                }
                NodeKind::Return | NodeKind::Throw | NodeKind::Break | NodeKind::Continue => {
                    self.read(place, own.token);
                    let rest = Part {
                        node: node + 1,
                        start: place.max(own.token),
                        ..part
                    };
                    let done = self.jump(node, rest)?;
                    (node, place) = (done.last_node, done.end);
                    continue;
                }
                NodeKind::Statement | NodeKind::Condition => {
                    self.read(place, own.token);
                    self.statement(node)?;
                    place = place.max(end);
                }
                NodeKind::Block
                | NodeKind::If
                | NodeKind::Loop
                | NodeKind::Switch
                | NodeKind::Try
                | NodeKind::Ternary => {
                    self.read(place, own.token);
                    self.structured(node)?;
                    place = place.max(end);
                }
                // These stand only in their own forms.
                NodeKind::Arm | NodeKind::DefaultArm | NodeKind::Handler | NodeKind::Finally => {
                    return Err(Reason::UnknownForm);
                }
            }
            node = after;
        }
        self.read(place, part.end);
        Ok(())
    }

    /// A jump inside an expression. Its value runs first. `rest` starts at its token, and the
    /// answer ends where the jump does.
    fn jump(&mut self, node: usize, rest: Part) -> Result<Part, Reason> {
        let own = self.node(node);
        let is_rust = self.layout.language == SourceLanguage::Rust;
        let is_question = self.layout.operator(own.token) == Some(Operator::Question);
        let is_loop_word = matches!(own.kind, NodeKind::Break | NodeKind::Continue);
        let has_no_value = is_question || own.kind == NodeKind::Continue;
        let value_end = if has_no_value || (is_loop_word && !is_rust) {
            own.token + 1
        } else if is_rust {
            self.layout.part_end(own.token)
        } else {
            self.layout.end(node)
        };
        let end = value_end.min(rest.end).max(rest.start);
        // The value of a `break` stands beside it and not below.
        let last_node = if own.kind == NodeKind::Break {
            let inside =
                (rest.node..rest.last_node).take_while(|&other| self.node(other).token < end);
            rest.node + inside.count()
        } else {
            self.layout.after(node)
        };
        let value = Part {
            last_node,
            end,
            ..rest
        };
        if matches!(own.kind, NodeKind::Return | NodeKind::Throw) {
            self.open_text(node);
            self.run(value)?;
            self.close_text();
        } else {
            self.run(value)?;
        }
        self.leave(node)?;
        Ok(value)
    }

    /// Runs the operators that begin at the first node of `rest`. The answer is what is done. The
    /// expression around began at `origin`, and what stands before `rest` has run.
    fn operators(&mut self, rest: Part, origin: u32) -> Result<Part, Reason> {
        let layout = self.layout;
        let first = self.node(rest.node).token;
        if first < rest.start {
            return Ok(Part {
                last_node: rest.node + 1,
                end: rest.start,
                ..rest
            });
        }
        if layout.operator(first).is_some_and(decides) {
            return self.write_or_not(rest);
        }
        let mut operator = first;
        // `(a || b) && c`: the outer one says where `a` leads.
        loop {
            let bracket = layout.around(operator);
            if bracket == Tokens::NONE
                || bracket < origin
                || (bracket > origin && !self.is_group(bracket))
            {
                break;
            }
            let close = layout.closing(bracket).unwrap_or(rest.end);
            match layout.next_logic(close + 1).filter(|&next| next < rest.end) {
                Some(next) if !layout.operator(next).is_some_and(decides) => {
                    let found = self.split_at(rest, next)?;
                    if found.0.is_empty() {
                        // It belongs to a later part of a comprehension.
                        break;
                    }
                    operator = next;
                }
                _ => break,
            }
        }
        let (operators, part) = self.split_at(rest, operator)?;
        if operators.is_empty() {
            return Err(Reason::UnknownForm);
        }
        let start = self.first_value(part, self.node(operators[0]).token);
        self.read(part.start, start);
        let after = self.make.block();
        self.join(Part { start, ..part }, &operators, Goal::Value(after))?;
        self.make.start(after);
        Ok(part)
    }

    /// Where the first value before `operator` starts, when it is a group: behind `return` in
    /// `return (a || b) && c`. The way out of a group depends on what stands in it.
    fn first_value(&self, part: Part, operator: u32) -> u32 {
        let layout = self.layout;
        let bracket = layout.around(operator);
        let start = if bracket == Tokens::NONE || bracket < part.start {
            part.start
        } else {
            bracket + 1
        };
        let Some(open) = layout.opening(operator - 1).filter(|&open| open > start) else {
            return start;
        };
        let first = if self.is_not(open - 1) {
            open - 1
        } else {
            open
        };
        let is_behind_sign = first > start
            && (layout
                .operator_before(first)
                .is_some_and(|sign| assigns(sign) || sign == Operator::Comma)
                || matches!(
                    layout.keyword_before(first),
                    Some(Keyword::Return | Keyword::Yield | Keyword::Throw | Keyword::Case)
                ));
        if is_behind_sign { first } else { start }
    }

    fn is_not(&self, token: u32) -> bool {
        self.layout.operator(token) == Some(Operator::Not)
            || self.layout.keyword(token) == Some(Keyword::Not)
    }

    /// `a ||= b` writes only when it computes `b`.
    fn write_or_not(&mut self, rest: Part) -> Result<Part, Reason> {
        let own = self.node(rest.node);
        self.read(rest.start, own.token);
        let (value, after) = (self.make.block(), self.make.block());
        let (left_out, computed) = if own.kind == NodeKind::And {
            (EdgeKind::False, EdgeKind::True)
        } else {
            (EdgeKind::True, EdgeKind::False)
        };
        self.make.edge(after, left_out);
        self.make.edge(value, computed);
        self.make.start(value);
        self.make.step(rest.node);
        let end = self.layout.part_end(own.token).min(rest.end);
        let nodes = rest.node + 1..rest.last_node;
        let inside = nodes.take_while(|&node| self.node(node).token < end);
        let part = Part {
            node: rest.node + 1,
            last_node: rest.node + 1 + inside.count(),
            start: own.token,
            end,
        };
        self.run(part)?;
        self.write_next();
        self.make.edge(after, EdgeKind::Next);
        self.make.start(after);
        Ok(part)
    }

    /// True when the bracket holds a value, and not the arguments of a call.
    fn is_group(&self, bracket: u32) -> bool {
        let Some(before) = bracket.checked_sub(1) else {
            return true;
        };
        self.layout.operator(bracket) == Some(Operator::ParenOpen)
            && self.layout.kind(before) != TokenKind::Name
            && self.layout.opening(before).is_none()
    }

    fn split_at(&self, rest: Part, operator: u32) -> Result<(Vec<usize>, Part), Reason> {
        let end = self.layout.part_end(operator).min(rest.end);
        self.split(Part { end, ..rest }, self.layout.around(operator))
    }

    /// The operators of `part` that stand directly in `bracket`, and `part` without what follows a
    /// value in a comprehension.
    fn split(&self, part: Part, bracket: u32) -> Result<(Vec<usize>, Part), Reason> {
        let mut operators = Vec::new();
        let mut node = part.node;
        while node < part.last_node {
            let own = self.node(node);
            self.work.draw(1)?;
            let is_here = self.layout.around(own.token) == bracket;
            if own.token >= part.end {
                break;
            }
            if is_here && matches!(own.kind, NodeKind::ListLoop | NodeKind::ListFilter) {
                let part = Part {
                    last_node: node,
                    end: own.token,
                    ..part
                };
                return Ok((operators, part));
            }
            if is_here && is_logic(own.kind) {
                operators.push(node);
            }
            node = if is_open(own.kind) || is_logic(own.kind) {
                node + 1
            } else {
                self.layout.after(node)
            };
        }
        let part = Part {
            last_node: node,
            ..part
        };
        Ok((operators, part))
    }

    /// Runs the statement in `if x := f(); x > 1 {`. The answer is what comes behind it.
    fn run_first(&mut self, part: Part) -> Result<Option<Part>, Reason> {
        let end = self.layout.full_end(part.start);
        if end >= part.end || self.layout.operator(end) != Some(Operator::Semicolon) {
            return Ok(None);
        }
        let nodes = part.node..part.last_node;
        let inside = nodes.take_while(|&node| self.node(node).token < end);
        let middle = part.node + inside.count();
        self.run(Part {
            last_node: middle,
            end: end + 1,
            ..part
        })?;
        Ok(Some(Part {
            node: middle,
            start: end + 1,
            ..part
        }))
    }

    /// Asks whether `part` holds.
    pub(super) fn test(&mut self, part: Part, holds: u32, fails: u32) -> Result<(), Reason> {
        let part = self.trimmed(part);
        if let Some(rest) = self.run_first(part)? {
            return self.test(rest, holds, fails);
        }
        let goal = Goal::Test(holds, fails);
        let mut inner = part;
        let mut is_turned = false;
        loop {
            // A part of the group has run already, as `f()?` in `(f()? || a) && b`.
            let mut bracket = self.layout.around(inner.start);
            while let Some(close) = self.layout.closing(bracket).filter(|&own| own < inner.end) {
                if close + 1 == inner.end {
                    is_turned ^= bracket > 0 && self.is_not(bracket - 1);
                    inner.end = close;
                    break;
                }
                bracket = self.layout.around(bracket);
            }
            let (operators, own) = self.split(inner, bracket)?;
            let first = operators.first().map(|&node| self.node(node).token);
            if first.is_some_and(|first| self.is_plain_test(own, first)) {
                let goal = if is_turned {
                    Goal::Test(fails, holds)
                } else {
                    goal
                };
                return self.join(own, &operators, goal);
            }
            let is_not = self.is_not(inner.start);
            let open = inner.start + u32::from(is_not);
            let is_whole = self.layout.operator(open) == Some(Operator::ParenOpen)
                && self.layout.closing(open).map(|close| close + 1) == Some(inner.end);
            if first.is_some() || !is_whole {
                break;
            }
            is_turned ^= is_not;
            inner = Part {
                start: open + 1,
                end: inner.end - 1,
                ..inner
            };
        }
        self.run(part)?;
        self.write_until(part.end, WriteForm::Always);
        self.make.edge(holds, EdgeKind::True);
        self.make.edge(fails, EdgeKind::False);
        Ok(())
    }

    /// False when more than the operators decides: `x = a && b` writes in each case, `a, b && c`
    /// is a list, and `a ?? b` is no yes or no.
    fn is_plain_test(&self, part: Part, first: u32) -> bool {
        let is_level = self.layout.around(part.start) == self.layout.around(first);
        let sign = self.layout.next_sign(part.start).filter(|_| is_level);
        let is_rust = self.layout.language == SourceLanguage::Rust;
        let start = if is_level { part.start } else { first };
        self.layout.part_end(start) >= part.end
            && (is_rust || sign.is_none_or(|sign| sign > first))
            && self.layout.operator(first) != Some(Operator::Coalesce)
    }

    /// Without the signs that end a condition.
    fn trimmed(&self, part: Part) -> Part {
        let layout = self.layout;
        let is_end = |token: u32| {
            let is_sign = matches!(
                layout.operator(token),
                Some(
                    Operator::Colon
                        | Operator::FatArrow
                        | Operator::Semicolon
                        | Operator::BraceOpen
                )
            );
            let is_question =
                layout.is_script() && layout.operator(token) == Some(Operator::Question);
            is_sign || is_question || layout.keyword(token) == Some(Keyword::Else)
        };
        let mut end = part.end;
        while end > part.start + 1 && is_end(end - 1) {
            end -= 1;
        }
        Part { end, ..part }
    }

    /// Joins the values between `operators`, which stand in one bracket.
    fn join(&mut self, part: Part, operators: &[usize], goal: Goal) -> Result<(), Reason> {
        let layout = self.layout;
        // The one that binds least splits first.
        let kinds = [NodeKind::Coalesce, NodeKind::Or, NodeKind::And];
        let has = |kind: &NodeKind| {
            operators
                .iter()
                .any(|&node| layout.nodes[node].kind == *kind)
        };
        let Some(kind) = kinds.into_iter().find(has) else {
            return self.last_value(part, goal);
        };
        self.work.draw(operators.len() as u64)?;
        let (yes, no) = match goal {
            Goal::Value(after) => (after, after),
            Goal::Test(holds, fails) => (holds, fails),
        };
        let mut left = part;
        let mut waiting = operators;
        while let Some(at) = waiting
            .iter()
            .position(|&node| self.node(node).kind == kind)
        {
            let node = waiting[at];
            let token = self.node(node).token;
            let own = Part {
                last_node: node,
                end: token,
                ..left
            };
            let next = self.make.block();
            let inner = &waiting[..at];
            if kind == NodeKind::Coalesce {
                self.run(own)?;
                self.make.edge(yes, EdgeKind::True);
                self.make.edge(next, EdgeKind::False);
            } else {
                let (holds, fails) = if kind == NodeKind::Or {
                    (yes, next)
                } else {
                    (next, no)
                };
                if inner.is_empty() {
                    self.test(own, holds, fails)?;
                } else {
                    self.join(own, inner, Goal::Test(holds, fails))?;
                }
            }
            self.make.start(next);
            if kind == NodeKind::And {
                // In `if let a = b && c` the name is there for `c`.
                self.write_until(token, WriteForm::OnMatch);
            }
            self.make.step(node);
            left = Part {
                node: node + 1,
                start: token + 1,
                ..left
            };
            waiting = &waiting[at + 1..];
        }
        if waiting.is_empty() {
            self.last_value(left, goal)
        } else {
            self.join(left, waiting, goal)
        }
    }

    fn last_value(&mut self, part: Part, goal: Goal) -> Result<(), Reason> {
        match goal {
            Goal::Value(after) => {
                self.run(part)?;
                self.make.edge(after, EdgeKind::Next);
                Ok(())
            }
            Goal::Test(holds, fails) => self.test(part, holds, fails),
        }
    }
}

/// True for a node that only stands in a value. The nodes below it are parts of the same value.
fn is_open(kind: NodeKind) -> bool {
    matches!(
        kind,
        NodeKind::Define
            | NodeKind::Assign
            | NodeKind::Call
            | NodeKind::Await
            | NodeKind::ListLoop
            | NodeKind::ListFilter
    )
}
