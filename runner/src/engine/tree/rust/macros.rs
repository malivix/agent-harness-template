//! Calls and declarations of macros.
//!
//! What a macro does with its text is known only to the macro. Two things are read all the same:
//!
//! - The items inside of a call that stands between items, as in `cfg_rt! { mod a; }`. The macro
//!   gives them out, or nobody would write them so.
//! - The literals, because assertions are macros.
//!
//! A function gets [`FunctionFlags::UNREAD_PART`] when a macro in it holds a word that would
//! count, such as `if`. The calls in a macro have no row anywhere: who asks whether something is
//! used must ask the names.

use super::super::super::facts::{
    CallMark, FunctionFlags, Keyword, LiteralUse, Node, NodeKind, Operator, Rows, TokenKind,
};
use super::super::usage::{Side, usage_between};
use super::expressions::side;
use super::items::Stands;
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
            let form = self.start_macro(before)?;
            self.on.close(statement);
            self.macro_body(form, Stands::BetweenItems)?;
            self.on.eat_operator(Operator::Semicolon)?;
        } else {
            self.gap_since(first);
        }
        self.names.truncate(before);
        Ok(true)
    }

    /// Reads from the `!` on. The names of the path stand in `names` from `before` on.
    pub(super) fn call_macro(&mut self, before: usize) -> Done {
        let form = self.start_macro(before)?;
        self.macro_body(form, Stands::InCode)
    }

    /// The same up to the bracket.
    fn start_macro(&mut self, before: usize) -> Done<MacroForm> {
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
        Ok(form)
    }

    /// Reads the bracket here and everything in it. `stands` says where the call does.
    fn macro_body(&mut self, form: MacroForm, stands: Stands) -> Done {
        let Some(end) = self.open_group()? else {
            return Ok(());
        };
        if stands == Stands::BetweenItems && self.holds_item(end)? {
            return self.macro_items(end);
        }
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
            } else if let Some(mate) = self.on.mate() {
                if is_top {
                    inner = mate;
                }
                self.on.step()?;
                // `if #[cfg(a)] { mod b; } else { mod c; }`.
                if stands == Stands::BetweenItems && self.holds_item(mate)? {
                    self.macro_items(mate)?;
                }
                continue;
            } else if self.would_count() {
                self.part_unread();
            }
            self.on.step()?;
        }
        self.close_group(end)
    }

    /// Reads the items up to `end`, where the bracket around them closes. The last one can stand
    /// without its `;`.
    fn macro_items(&mut self, end: u32) -> Done {
        self.on.enter()?;
        let outer = self.scope.macro_end.replace(end);
        self.items(end)?;
        self.scope.macro_end = outer;
        self.on.leave();
        self.close_group(end)
    }

    /// An item stands between here and `end`, and not only in a bracket there.
    fn holds_item(&mut self, end: u32) -> Done<bool> {
        let mut place = self.on.place();
        while place < end {
            self.on.fuel().draw(1)?;
            if let (TokenKind::Keyword, code) = self.token(place)
                && let Some(keyword) = Keyword::from_code(code)
            {
                let next = self.token(place + 1);
                let has_name = matches!(
                    keyword,
                    Keyword::Fn
                        | Keyword::Struct
                        | Keyword::Enum
                        | Keyword::Mod
                        | Keyword::Trait
                        | Keyword::Type
                        | Keyword::Const
                        | Keyword::Static
                );
                let is_item = matches!(keyword, Keyword::Use | Keyword::Impl | Keyword::Extern)
                    || (has_name && next.0 == TokenKind::Name)
                    || (keyword == Keyword::Static
                        && next == (TokenKind::Keyword, Keyword::Ref.code()));
                if is_item {
                    return Ok(true);
                }
            }
            place = self.next_beside(place).unwrap_or(place + 1);
        }
        Ok(false)
    }

    /// The token here would be a branch, a jump, a wait or a function in a text that is read.
    fn would_count(&self) -> bool {
        if let Some(keyword) = self.on.keyword() {
            return matches!(
                keyword,
                Keyword::If
                    | Keyword::Match
                    | Keyword::For
                    | Keyword::While
                    | Keyword::Loop
                    | Keyword::Return
                    | Keyword::Break
                    | Keyword::Continue
                    | Keyword::Await
                    | Keyword::Fn
                    | Keyword::Mod
            );
        }
        match self.on.operator() {
            // The arms of `select!`.
            Some(Operator::FatArrow) => true,
            // `a && b` and `a?`, but not `&&a`, `|| a` or `?a`.
            Some(Operator::And | Operator::Or | Operator::Question) => {
                let before = self.token(self.on.last());
                match before {
                    (TokenKind::Name | TokenKind::Number | TokenKind::Text, _) => true,
                    (TokenKind::Keyword, code) => matches!(
                        Keyword::from_code(code),
                        Some(Keyword::True | Keyword::False | Keyword::SelfValue)
                    ),
                    (TokenKind::Operator, code) => matches!(
                        Operator::from_code(code),
                        Some(
                            Operator::ParenClose
                                | Operator::BracketClose
                                | Operator::BraceClose
                                | Operator::Question
                        )
                    ),
                    _ => false,
                }
            }
            _ => false,
        }
    }

    /// The counts of the function around are lower bounds.
    fn part_unread(&mut self) {
        let Some(own) = self.scope.function else {
            return;
        };
        if let Some(mark) = self.on.tree().functions.get_mut(own as usize) {
            mark.flags = mark.flags.with(FunctionFlags::UNREAD_PART);
        }
    }

    fn macro_usage(&self, form: MacroForm, argument: u32, end: u32) -> LiteralUse {
        let place = self.on.place();
        // A comma, the bracket around it and its end leave the literal alone.
        let starts = |token: u32| {
            self.token_is(token, Operator::Comma)
                || self.on.tokens().mate.get(token as usize) == Some(&end)
        };
        let side = |token: u32| side(self.operator_at(token)).unwrap_or(Side::Joins);
        let mut before = place - 1;
        if self.token_is(before, Operator::Minus)
            && (starts(before - 1) || side(before - 1) != Side::Joins)
        {
            before -= 1;
        }
        let after = place + 1;
        let before = (!starts(before)).then(|| side(before));
        let is_end = after == end || self.token_is(after, Operator::Comma);
        let alone = match form {
            MacroForm::Comparison if argument < 2 => LiteralUse::Expected,
            MacroForm::List => LiteralUse::Built,
            MacroForm::Comparison | MacroForm::Condition | MacroForm::Unknown => LiteralUse::Passed,
        };
        let usage = usage_between(before, (!is_end).then(|| side(after)), alone);
        if usage != LiteralUse::Compared {
            return usage;
        }
        if form == MacroForm::Condition {
            LiteralUse::Expected
        } else {
            LiteralUse::Other
        }
    }

    /// `macro_rules! name { ... }`. No kind of item fits a macro, so it has no row.
    pub(super) fn macro_rules(&mut self) -> Done {
        for _ in 0..3 {
            self.on.step()?;
        }
        self.macro_body(MacroForm::Unknown, Stands::InCode)?;
        self.on.eat_operator(Operator::Semicolon)?;
        Ok(())
    }

    /// `macro name(...) { ... }` or `macro name { ... }`.
    pub(super) fn macro_item(&mut self) -> Done {
        self.on.step()?;
        self.on.step()?;
        if self.on.is_operator(Operator::ParenOpen) {
            self.macro_body(MacroForm::Unknown, Stands::InCode)?;
        }
        if self.on.is_operator(Operator::BraceOpen) {
            return self.macro_body(MacroForm::Unknown, Stands::InCode);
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
