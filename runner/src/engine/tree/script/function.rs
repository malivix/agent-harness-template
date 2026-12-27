//! Functions of every form, from their parameters to the end of their body.

use super::super::super::answer::Reason;
use super::super::super::facts::{
    ClosureMark, FunctionFlags, FunctionMark, ItemKind, Keyword, LiteralUse, MemberKind,
    MemberMark, NameReach, NodeIndex, NodeKind, Operator, ParameterKind, ParameterMark, Rows,
    TokenKind, TokenSpan, Visibility,
};
use super::item::{Colon, Context, Naming};
use super::pattern::Target;
use super::scope::{Place, Scope};
use super::word::Word;
use super::{Script, row, settle};

/// Where a function begins and what the words before its parameters said.
#[derive(Clone, Copy, Debug)]
pub(super) struct Start {
    /// Its first token, without words such as `export` and `static`.
    pub(super) first: u32,
    /// `None` for a closure.
    pub(super) naming: Option<Naming>,
    pub(super) flags: FunctionFlags,
    pub(super) colon: Colon,
}

/// A function that is being read.
#[derive(Debug)]
struct Open {
    node: NodeIndex,
    /// Its row in `Tree::functions` or `Tree::closures`.
    row: u32,
    item: Option<u32>,
    outer: Scope,
}

/// What says which names the parameters make.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Names {
    /// The rows of a function.
    Rows,
    /// Nodes in the body of a closure, which has no rows.
    Nodes,
}

/// The nodes of a body that opened before the parameters.
#[derive(Debug)]
struct Early {
    body: NodeIndex,
    first: NodeIndex,
}

impl Script<'_> {
    /// Reads a function from its type parameters or parameters on. False when it has no body.
    pub(super) fn function(&mut self, mut start: Start) -> Result<bool, Reason> {
        let naming = start.naming.filter(|naming| naming.is_member);
        if naming.is_some_and(|naming| naming.visibility == Visibility::Public) {
            // A function around it does not hide an export.
            start.flags = start.flags.with(FunctionFlags::PUBLIC);
        }
        let open = self.open_function(start)?;
        let early = self.open_early()?;
        let base = self.parameters.len();
        let names = match start.naming {
            Some(_) => Names::Rows,
            None => Names::Nodes,
        };
        let mut result = None;
        if self.reader.kind() == TokenKind::Name {
            // `x => ...`.
            let name = Some(self.reader.place());
            if names == Names::Nodes {
                self.reader.leaf(NodeKind::Define)?;
            }
            self.parameters.push(ParameterMark {
                name,
                written: None,
                kind: ParameterKind::Needed,
            });
            self.reader.step()?;
        } else {
            self.type_parameters(NameReach::Function)?;
            self.parameters(names)?;
            if self.reader.eat_operator(Operator::Colon)? {
                result = self.type_span()?;
            }
        }
        let count = self.parameters.len() - base;
        if names == Names::Nodes {
            // Its body has made the names, and nothing else asks for them.
            self.parameters.truncate(base);
        }
        let rows = settle(
            &mut self.parameters,
            base,
            &mut self.reader.tree().parameters,
        );
        if let Some(item) = open.item {
            self.end_signature(item);
        }
        let has_body = self.body(&early, start.colon)?;
        let flags = if has_body {
            start.flags
        } else {
            start.flags.with(FunctionFlags::NO_BODY)
        };
        if let Some(node) = self.reader.node(open.node) {
            node.count = u16::try_from(count).unwrap_or(u16::MAX);
        }
        self.close_function(&open, rows, result, flags);
        Ok(has_body)
    }

    fn open_function(&mut self, start: Start) -> Result<Open, Reason> {
        let kind = match start.naming {
            Some(_) => NodeKind::Function,
            None => NodeKind::Closure,
        };
        let node = self.reader.open(kind)?;
        let outer = self.scope;
        let span = TokenSpan {
            first: start.first,
            last: start.first,
        };
        self.scope = Scope {
            place: Place::Function,
            has_break: false,
            ..outer
        };
        let Some(naming) = start.naming else {
            if let Some(node) = self.reader.node(node) {
                node.token = start.first;
            }
            let closures = &mut self.reader.tree().closures;
            closures.push(ClosureMark {
                node,
                span,
                function: outer.function,
            });
            return Ok(Open {
                node,
                row: row(closures.len() - 1),
                item: None,
                outer,
            });
        };
        if let Some(node) = self.reader.node(node) {
            node.token = naming.token;
        }
        self.scope.place = outer.place;
        let item = self.named_item(naming, ItemKind::Function);
        let functions = &mut self.reader.tree().functions;
        functions.push(FunctionMark {
            node,
            name: naming.token,
            span,
            owner: outer.owner,
            item,
            parameters: Rows::default(),
            result: None,
            flags: start.flags,
        });
        let row = row(functions.len() - 1);
        self.scope = Scope {
            function: Some(row),
            owner: Some(item),
            place: Place::Function,
            loops: 0,
            ..self.scope
        };
        Ok(Open {
            node,
            row,
            item: Some(item),
            outer,
        })
    }

    /// The item of a function or class with this name. That of a variable changes its kind.
    pub(super) fn named_item(&mut self, naming: Naming, kind: ItemKind) -> u32 {
        let Some(number) = naming.item else {
            let number = self.item(naming.token, kind, naming.visibility);
            if let Some(item) = self.reader.tree().items.get_mut(number as usize) {
                item.is_local &= !naming.is_member;
            }
            return number;
        };
        if let Some(item) = self.reader.tree().items.get_mut(number as usize) {
            item.kind = kind;
        }
        number
    }

    fn close_function(
        &mut self,
        open: &Open,
        parameters: Rows,
        result: Option<TokenSpan>,
        flags: FunctionFlags,
    ) {
        self.reader.close(open.node);
        self.scope = open.outer;
        let last = self.reader.last();
        let Some(item) = open.item else {
            if let Some(mark) = self.reader.tree().closures.get_mut(open.row as usize) {
                mark.span.last = last.max(mark.span.first);
            }
            return;
        };
        self.end_item(item);
        if let Some(mark) = self.reader.tree().functions.get_mut(open.row as usize) {
            mark.span.last = last.max(mark.span.first);
            mark.parameters = parameters;
            mark.result = result;
            mark.flags = flags;
        }
    }

    /// Opens the body before the parameters. Their defaults and patterns run first in it, so their
    /// nodes stand there as its first statement, and a function keeps its one child.
    fn open_early(&mut self) -> Result<Early, Reason> {
        Ok(Early {
            body: self.reader.open(NodeKind::Block)?,
            first: self.reader.open(NodeKind::Statement)?,
        })
    }

    /// The body, if there is one.
    fn body(&mut self, early: &Early, colon: Colon) -> Result<bool, Reason> {
        let is_arrow = self.eat_arrow()?;
        let is_block = self.reader.is_operator(Operator::BraceOpen);
        let has_body = is_arrow || is_block;
        let kind = if is_block {
            NodeKind::Block
        } else {
            NodeKind::Condition
        };
        self.reader.close(early.first);
        let nodes = &mut self.reader.tree().nodes;
        let is_empty = nodes.len() == early.first.index() + 1;
        if is_empty {
            nodes.truncate(early.body.index());
        }
        let body = if is_empty && has_body {
            self.reader.open(kind)?
        } else {
            early.body
        };
        if is_empty && !has_body {
            return Ok(false);
        }
        if let Some(node) = self.reader.node(body) {
            node.kind = if has_body { kind } else { NodeKind::Statement };
        }
        if is_block {
            self.block_inside()?;
        } else if is_arrow {
            self.expression(Context {
                colon,
                ..Context::PLAIN
            })?;
        }
        self.reader.close(body);
        Ok(has_body)
    }

    fn parameters(&mut self, names: Names) -> Result<(), Reason> {
        if !self.reader.is_operator(Operator::ParenOpen) {
            self.unknown_here();
            return Ok(());
        }
        let Some(mate) = self.enter_group()? else {
            return Ok(());
        };
        while self.reader.place() < mate {
            let since = self.reader.place();
            self.parameter(names)?;
            if self.reader.place() < mate {
                self.expect(Operator::Comma)?;
            }
            self.reader.moved(since)?;
        }
        self.leave_group(mate)
    }

    fn parameter(&mut self, names: Names) -> Result<(), Reason> {
        self.decorators()?;
        let mut is_field = false;
        while self.is_field_word() && self.can_follow_modifier(1) {
            is_field = true;
            self.reader.step()?;
        }
        let mut kind = ParameterKind::Needed;
        if self.reader.eat_operator(Operator::Ellipsis)? {
            kind = ParameterKind::Rest;
        }
        let place = self.reader.place();
        let mut name = None;
        if self.reader.kind() == TokenKind::Name {
            name = Some(place);
            if names == Names::Nodes {
                self.reader.leaf(NodeKind::Define)?;
            }
            self.reader.step()?;
        } else if self.reader.eat_keyword(Keyword::This)? {
            name = Some(place);
            kind = ParameterKind::Receiver;
        } else {
            self.target(Target::LOCAL)?;
        }
        let is_optional = self.reader.eat_operator(Operator::Question)?;
        let written = self.annotation()?;
        let has_default = self.eat_equal()?;
        if has_default {
            self.expression(Context::used(LiteralUse::Built))?;
        }
        if (is_optional || has_default) && kind == ParameterKind::Needed {
            kind = ParameterKind::Optional;
        }
        self.parameters.push(ParameterMark {
            name,
            written,
            kind,
        });
        if let (true, Some(name)) = (is_field, name) {
            // `constructor(private a: number)` also declares a field.
            self.members.push(MemberMark {
                name,
                written,
                kind: MemberKind::Field,
            });
        }
        Ok(())
    }

    fn is_field_word(&self) -> bool {
        matches!(
            self.word_ahead(0),
            Some(Word::Public | Word::Private | Word::Protected | Word::Readonly | Word::Override)
        )
    }
}
