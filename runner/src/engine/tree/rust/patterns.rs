//! Patterns. Each name that one makes leaves a `Define`.

use super::super::super::facts::{
    Keyword, LiteralUse, NameMark, NameReach, NodeKind, Operator, TokenKind,
};
use super::{Done, Reader, words};

impl Reader<'_> {
    /// A pattern without choices at its top, for a parameter.
    pub(super) fn parameter_pattern(&mut self) -> Done {
        self.on.enter()?;
        self.sure(Self::one_pattern)?;
        self.on.leave();
        Ok(())
    }

    /// Reads a pattern that fits always: of a parameter, a loop or a `let`. There a large letter
    /// starts a new name, or the name of the only value of a type.
    pub(super) fn sure<T>(&mut self, read: impl FnOnce(&mut Self) -> Done<T>) -> Done<T> {
        let before = std::mem::replace(&mut self.is_sure, true);
        let done = read(self)?;
        self.is_sure = before;
        Ok(done)
    }

    /// `A | B | C`. The result is how many there are.
    pub(super) fn patterns(&mut self) -> Done<u16> {
        self.on.enter()?;
        self.on.eat_operator(Operator::BitOr)?;
        let mut count = 1_u16;
        self.one_pattern()?;
        while self.on.eat_operator(Operator::BitOr)? {
            self.one_pattern()?;
            count = count.saturating_add(1);
        }
        self.on.leave();
        Ok(count)
    }

    fn one_pattern(&mut self) -> Done {
        let since = self.on.place();
        loop {
            self.pattern_part()?;
            // `1..=5`, `..=5`, `5..` and `name @ pattern`.
            let goes_on = self.on.eat_operator(Operator::At)?
                || self.on.eat_operator(Operator::Range)?
                || self.on.eat_operator(Operator::RangeInclusive)?
                || self.on.eat_operator(Operator::Ellipsis)?;
            if !goes_on || self.ends_pattern() {
                break;
            }
        }
        if self.on.place() == since {
            self.unexpected();
        }
        Ok(())
    }

    fn ends_pattern(&self) -> bool {
        match self.on.ahead(0) {
            (TokenKind::Operator, code) => matches!(
                Operator::from_code(code),
                Some(
                    Operator::ParenClose
                        | Operator::BracketClose
                        | Operator::BraceClose
                        | Operator::Comma
                        | Operator::Colon
                        | Operator::Equal
                        | Operator::FatArrow
                        | Operator::BitOr
                )
            ),
            (TokenKind::Keyword, code) => {
                matches!(Keyword::from_code(code), Some(Keyword::If | Keyword::In))
            }
            _ => false,
        }
    }

    fn pattern_part(&mut self) -> Done {
        self.pattern_prefix()?;
        match self.on.ahead(0) {
            (TokenKind::Name, words::UNDERSCORE) => self.on.step(),
            (TokenKind::Name, _) => self.pattern_path(),
            (TokenKind::Number | TokenKind::Text, _) => self.literal(LiteralUse::Pattern),
            (TokenKind::Keyword, code) => match Keyword::from_code(code) {
                Some(Keyword::True | Keyword::False) => self.on.step(),
                Some(Keyword::Const) if self.operator_ahead(1) == Some(Operator::BraceOpen) => {
                    self.on.step()?;
                    self.block(None)
                }
                Some(Keyword::SelfValue | Keyword::SelfType | Keyword::Super | Keyword::Crate) => {
                    self.pattern_path()
                }
                _ => Ok(()),
            },
            (TokenKind::Operator, code) => match Operator::from_code(code) {
                Some(Operator::ParenOpen | Operator::BracketOpen) => self.pattern_list(),
                Some(Operator::PathSeparator | Operator::Less | Operator::ShiftLeft) => {
                    self.pattern_path()
                }
                _ => Ok(()),
            },
            _ => Ok(()),
        }
    }

    fn pattern_prefix(&mut self) -> Done {
        loop {
            let is_prefix = match self.on.ahead(0) {
                (TokenKind::Operator, code) => matches!(
                    Operator::from_code(code),
                    Some(Operator::BitAnd | Operator::And | Operator::Minus)
                ),
                (TokenKind::Keyword, code) => {
                    matches!(Keyword::from_code(code), Some(Keyword::Mut | Keyword::Ref))
                }
                (TokenKind::Name, words::BOX) => {
                    self.on.ahead(1).0 == TokenKind::Name
                        || self.operator_ahead(1) == Some(Operator::BitAnd)
                        || matches!(self.keyword_ahead(1), Some(Keyword::Mut | Keyword::Ref))
                }
                _ => false,
            };
            if !is_prefix {
                return Ok(());
            }
            self.on.step()?;
        }
    }

    /// A new name, a constant, or a form with a path such as `Some(x)` and `Point { x, .. }`.
    fn pattern_path(&mut self) -> Done {
        let before = self.names.len();
        let is_new = self.on.kind() == TokenKind::Name && self.makes_name();
        if is_new {
            self.on.leaf(NodeKind::Define)?;
            return self.on.step();
        }
        self.value_path()?;
        if self.is_macro_here() {
            self.call_macro(before)?;
        } else if self.on.is_operator(Operator::ParenOpen) {
            self.pattern_list()?;
        } else if self.on.is_operator(Operator::BraceOpen) {
            self.pattern_fields()?;
        }
        self.names.truncate(before);
        Ok(())
    }

    /// True when the name here is a new one. The text does not tell a constant from it, but by
    /// custom only constants and variants start with a large letter. `TokenMarks` keeps the doubt
    /// about a large one that is made.
    fn makes_name(&self) -> bool {
        let is_path = matches!(
            self.operator_ahead(1),
            Some(
                Operator::PathSeparator | Operator::ParenOpen | Operator::BraceOpen | Operator::Not
            )
        );
        let first = self.on.text(self.on.place()).first();
        !is_path && (self.is_sure || !first.is_some_and(u8::is_ascii_uppercase))
    }

    /// Notes that the name at `token` stands for a field too.
    pub(super) fn mark_field(&mut self, token: u32) {
        if self.token(token).0 == TokenKind::Name {
            let reach = NameReach::Field;
            self.on.tree().names.push(NameMark { token, reach });
        }
    }

    /// Patterns between `()` or `[]`.
    fn pattern_list(&mut self) -> Done {
        let Some(end) = self.open_group()? else {
            return Ok(());
        };
        while self.on.place() < end {
            self.attributes()?;
            if self.on.place() < end {
                self.patterns()?;
                self.next_in_list(end)?;
            }
        }
        self.close_group(end)
    }

    /// `{ x, y: pattern, .. }`.
    fn pattern_fields(&mut self) -> Done {
        let Some(end) = self.open_group()? else {
            return Ok(());
        };
        while self.on.place() < end {
            self.attributes()?;
            if self.on.place() >= end {
                break;
            }
            let is_short = self.operator_ahead(1) != Some(Operator::Colon);
            if !is_short {
                self.on.step()?;
                self.on.step()?;
            }
            self.patterns()?;
            if is_short {
                self.mark_field(self.on.last());
            }
            self.next_in_list(end)?;
        }
        self.close_group(end)
    }
}
