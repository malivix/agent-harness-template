//! Calls and declarations of macros. Only the literals inside are written down.

use super::super::super::facts::{
    CallMark, Keyword, LiteralUse, Node, NodeKind, Operator, Rows, TokenKind,
};
use super::{Done, Reader, position, rows, words};

/// What a macro does with its literals, by its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MacroForm {
    /// `assert!`.
    Condition,
    /// `assert_eq!`: the first two arguments are compared.
    Comparison,
    /// `vec!`.
    List,
    Unknown,
}

impl Reader<'_> {
    /// A macro between items: `name! {}`, `name!();` or `path::name![];`. False when none is
    /// here.
    pub(super) fn item_macro(&mut self) -> Done<bool> {
        if !self.is_path_name() && !self.on.is_operator(Operator::PathSeparator) {
            return Ok(false);
        }
        let first = self.on.place();
        let before = self.names.len();
        self.on.eat_operator(Operator::PathSeparator)?;
        while self.is_path_name() {
            self.names.push(self.on.place());
            self.on.step()?;
            if !self.on.eat_operator(Operator::PathSeparator)? {
                break;
            }
        }
        if self.is_macro_here() {
            let statement = self.open_at(NodeKind::Statement, first)?;
            self.call_macro(before)?;
            self.on.close(statement);
            self.on.eat_operator(Operator::Semicolon)?;
        } else {
            self.gap_since(first);
        }
        self.names.truncate(before);
        Ok(true)
    }

    /// Reads from the `!` on. The names of the path stand in `names` from `before` on.
    pub(super) fn call_macro(&mut self, before: usize) -> Done {
        let name = self.on.last();
        let node = self.open_at(NodeKind::Call, name)?;
        self.change(node, |node| node.flags = Node::MACRO);
        let (function, loop_depth) = (self.scope.function, self.scope.loops);
        let tree = self.on.tree();
        let start = tree.segments.len();
        tree.segments.extend_from_slice(&self.names[before..]);
        let callee = rows(start, tree.segments.len());
        let arguments = position(tree.arguments.len());
        tree.calls.push(CallMark {
            node,
            function,
            callee,
            is_partial: false,
            arguments: Rows {
                start: arguments,
                end: arguments,
            },
            loop_depth,
            is_awaited: false,
        });
        let form = match self.token(name) {
            (TokenKind::Name, words::VEC) => MacroForm::List,
            (TokenKind::Name, words::ASSERT_EQ..=words::LAST_ASSERT) => MacroForm::Comparison,
            (TokenKind::Name, words::ASSERT..words::ASSERT_EQ) => MacroForm::Condition,
            _ => MacroForm::Unknown,
        };
        self.on.step()?;
        self.macro_literals(form)
    }

    /// Reads the bracket here and everything in it.
    fn macro_literals(&mut self, form: MacroForm) -> Done {
        let Some(end) = self.open_group()? else {
            return Ok(());
        };
        let mut argument = 0_u32;
        // The end of the last bracket inside: what stands before it is no argument itself.
        let mut inner = 0;
        while self.on.place() < end {
            let place = self.on.place();
            let is_top = place >= inner;
            if matches!(self.on.kind(), TokenKind::Number | TokenKind::Text) {
                let usage = if is_top {
                    self.macro_usage(form, argument, end)
                } else {
                    LiteralUse::Other
                };
                self.literal(usage)?;
                continue;
            }
            if is_top && self.on.is_operator(Operator::Comma) {
                argument = argument.saturating_add(1);
            } else if is_top && let Some(mate) = self.on.mate() {
                inner = mate;
            }
            self.on.step()?;
        }
        self.close_group(end)
    }

    fn macro_usage(&self, form: MacroForm, argument: u32, end: u32) -> LiteralUse {
        let place = self.on.place();
        let before = self.token(place - 1);
        let compares = |(kind, code): (TokenKind, u32)| {
            kind == TokenKind::Operator
                && matches!(
                    Operator::from_code(code),
                    Some(Operator::Same | Operator::Different)
                )
        };
        let comma = (TokenKind::Operator, Operator::Comma.code());
        let opens = self.on.tokens().mate.get(place as usize - 1) == Some(&end);
        let is_whole =
            (before == comma || opens) && (place + 1 == end || self.on.ahead(1) == comma);
        if form == MacroForm::Condition && (compares(before) || compares(self.on.ahead(1)))
            || form == MacroForm::Comparison && is_whole && argument < 2
        {
            return LiteralUse::Expected;
        }
        match (is_whole, form == MacroForm::List) {
            (true, true) => LiteralUse::Built,
            (true, false) => LiteralUse::Passed,
            (false, _) => LiteralUse::Other,
        }
    }

    /// `macro_rules! name { ... }`. No kind of item fits a macro, so it has no row.
    pub(super) fn macro_rules(&mut self) -> Done {
        for _ in 0..3 {
            self.on.step()?;
        }
        self.macro_literals(MacroForm::Unknown)?;
        self.on.eat_operator(Operator::Semicolon)?;
        Ok(())
    }

    /// `macro name(...) { ... }` or `macro name { ... }`.
    pub(super) fn macro_item(&mut self) -> Done {
        self.on.step()?;
        self.on.step()?;
        if self.on.is_operator(Operator::ParenOpen) {
            self.macro_literals(MacroForm::Unknown)?;
        }
        if self.on.is_operator(Operator::BraceOpen) {
            return self.macro_literals(MacroForm::Unknown);
        }
        self.unexpected();
        Ok(())
    }

    /// True for a macro whose bracket is `{}`, just after it was read.
    pub(super) fn ends_with_brace(&self) -> bool {
        self.token_is(self.on.last(), Operator::BraceClose)
    }

    /// True at `yield`, `become` and the like, when a value follows.
    pub(super) fn is_return_word(&self) -> bool {
        self.is_word(words::YIELD)
            && match self.on.ahead(1) {
                (TokenKind::Name | TokenKind::Number | TokenKind::Text, _) => true,
                (TokenKind::Keyword, code) => Keyword::from_code(code) != Some(Keyword::As),
                (TokenKind::Operator, code) => matches!(
                    Operator::from_code(code),
                    Some(Operator::Semicolon | Operator::BraceClose | Operator::ParenClose)
                ),
                _ => false,
            }
    }
}
