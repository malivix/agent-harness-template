//! Expressions: operands with operators between them.

use super::super::super::answer::Reason;
use super::super::super::facts::{Access, Keyword, Node, NodeKind, Operator};
use super::super::Moment;
use super::Script;
use super::common::Chain;
use super::item::{Colon, Context};
use super::operand::{Operand, Written};

/// What an operator does between two operands.
enum Role {
    Logical(NodeKind),
    /// `=`, or one that reads first. `&&=` and its like also decide.
    Assignment {
        access: Access,
        logical: Option<NodeKind>,
    },
    Question,
    Other,
}

impl Script<'_> {
    /// One expression, up to a comma, a closing bracket or whatever else cannot belong to it.
    pub(super) fn expression(&mut self, context: Context) -> Result<(), Reason> {
        let base = self.segments.len();
        self.operands(context)?;
        self.segments.truncate(base);
        Ok(())
    }

    /// The operand when the expression is a single one without operators. Its names then still
    /// wait in `segments`.
    pub(super) fn operands(&mut self, mut context: Context) -> Result<Option<Operand>, Reason> {
        self.reader.enter()?;
        let base = self.ifs.len();
        let mut start = self.reader.moment();
        let mut run = None;
        let mut operand = self.operand(context)?;
        let mut is_single = true;
        let named = context.naming;
        let mut chain = Chain::default();
        while !operand.is_end {
            self.watch_exports(operand.first);
            let Some(role) = self.role() else { break };
            is_single = false;
            context.naming = None;
            match role {
                Role::Logical(kind) => {
                    let is_first = run != Some(kind);
                    self.logical(kind, if is_first { Node::RUN_START } else { 0 })?;
                    run = Some(kind);
                    self.reader.step()?;
                }
                Role::Assignment { access, logical } => {
                    if access == Access::Write || logical.is_some() {
                        context.naming = self.assigned(&operand, &mut chain);
                    }
                    self.write(operand.written, access)?;
                    if let Some(kind) = logical {
                        self.logical(kind, Node::RUN_START)?;
                    }
                    self.reader.step()?;
                    (start, run) = (self.reader.moment(), None);
                }
                Role::Question => {
                    self.ternary(start, context)?;
                    (start, run) = (self.reader.moment(), None);
                }
                Role::Other => self.reader.step()?,
            }
            operand = self.operand(context)?;
        }
        self.close_all(base);
        if let Some(first) = chain.handed_out {
            self.hand_out(first, named)?;
        }
        self.reader.leave();
        Ok(is_single.then_some(operand))
    }

    /// Closes the nodes that were opened one inside the other since `base`.
    pub(super) fn close_all(&mut self, base: usize) {
        while self.ifs.len() > base {
            if let Some(node) = self.ifs.pop() {
                self.reader.close(node);
            }
        }
    }

    fn logical(&mut self, kind: NodeKind, flags: u8) -> Result<(), Reason> {
        let node = self.reader.leaf(kind)?;
        if let Some(node) = self.reader.node(node) {
            node.flags = flags;
        }
        Ok(())
    }

    /// From the `?` to behind the `:`. The last branch belongs to the loop of the caller, so a
    /// chain `a ? b : c ? d : e` stays flat. Its nodes wait in `ifs` for their end.
    fn ternary(&mut self, start: Moment, context: Context) -> Result<(), Reason> {
        let kinds = [NodeKind::Ternary, NodeKind::Condition];
        let [node, test] = self.reader.wrap_in(start, kinds)?;
        if let Some(condition) = self.reader.node(test) {
            condition.flags = Node::TESTED;
        }
        self.reader.close(test);
        self.ifs.push(node);
        self.reader.step()?;
        let branch = self.reader.open(NodeKind::Condition)?;
        self.expression(Context {
            colon: Colon::OfTernary,
            ..context
        })?;
        self.reader.close(branch);
        self.expect(Operator::Colon)?;
        let last = self.reader.open(NodeKind::Condition)?;
        self.ifs.push(last);
        Ok(())
    }

    /// Writes that an operand gets a value.
    pub(super) fn write(&mut self, written: Written, access: Access) -> Result<(), Reason> {
        match written {
            Written::Name(name) => self.assign(name, access)?,
            Written::Field(field) => {
                let field = self.reader.tree().field_uses.get_mut(field as usize);
                if let Some(field) = field {
                    field.access = access;
                }
            }
            Written::Other => {}
        }
        Ok(())
    }

    fn role(&self) -> Option<Role> {
        if self.reader.is_keyword(Keyword::In) || self.reader.is_keyword(Keyword::Instanceof) {
            return Some(Role::Other);
        }
        let assigned = |logical| Role::Assignment {
            access: Access::ReadWrite,
            logical,
        };
        Some(match self.reader.operator() {
            Some(Operator::And) => Role::Logical(NodeKind::And),
            Some(Operator::Or) => Role::Logical(NodeKind::Or),
            Some(Operator::Coalesce) => Role::Logical(NodeKind::Coalesce),
            Some(Operator::Question) => Role::Question,
            Some(Operator::Equal) => Role::Assignment {
                access: Access::Write,
                logical: None,
            },
            Some(Operator::AndEqual) => assigned(Some(NodeKind::And)),
            Some(Operator::OrEqual) => assigned(Some(NodeKind::Or)),
            Some(Operator::CoalesceEqual) => assigned(Some(NodeKind::Coalesce)),
            Some(
                Operator::PlusEqual
                | Operator::MinusEqual
                | Operator::StarEqual
                | Operator::SlashEqual
                | Operator::PercentEqual
                | Operator::PowerEqual
                | Operator::BitAndEqual
                | Operator::BitOrEqual
                | Operator::CaretEqual
                | Operator::ShiftLeftEqual
                | Operator::ShiftRightEqual
                | Operator::ShiftRightZeroEqual,
            ) => assigned(None),
            Some(
                Operator::Plus
                | Operator::Minus
                | Operator::Star
                | Operator::Slash
                | Operator::Percent
                | Operator::Power
                | Operator::BitAnd
                | Operator::BitOr
                | Operator::Caret
                | Operator::Less
                | Operator::Greater
                | Operator::Same
                | Operator::Different
                | Operator::SameStrict
                | Operator::DifferentStrict
                | Operator::LessOrEqual
                | Operator::GreaterOrEqual
                | Operator::ShiftLeft
                | Operator::ShiftRight
                | Operator::ShiftRightZero,
            ) => Role::Other,
            _ => return None,
        })
    }
}
