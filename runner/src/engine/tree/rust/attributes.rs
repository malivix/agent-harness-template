//! What stands before an item: attributes and `pub`.

use super::super::super::facts::{Keyword, Operator, TokenKind, Visibility};
use super::{Done, Reader, words};

impl Reader<'_> {
    /// Reads all attributes here. True when one of them marks a test, or something that is
    /// built only for tests.
    pub(super) fn attributes(&mut self) -> Done<bool> {
        let mut is_test = false;
        while self.on.is_operator(Operator::Hash) {
            let is_inner = self.operator_ahead(1) == Some(Operator::Not);
            if self.operator_ahead(1 + u32::from(is_inner)) != Some(Operator::BracketOpen) {
                break;
            }
            self.on.step()?;
            if is_inner {
                self.on.step()?;
            }
            let Some(end) = self.open_group()? else {
                break;
            };
            if self.is_word(words::PATH)
                && self.operator_ahead(1) == Some(Operator::Equal)
                && self.on.ahead(2).0 == TokenKind::Text
            {
                self.scope.file = Some(self.on.place() + 2);
            }
            let is_test_mark = self.is_test_mark(end)?;
            self.skip_until(end)?;
            self.on.step()?;
            if is_inner {
                self.scope.is_test |= is_test_mark;
            } else {
                is_test |= is_test_mark;
            }
        }
        Ok(is_test)
    }

    /// `test`, `any::path::test`, `cfg(test)` and `cfg(all(test, ...))`.
    fn is_test_mark(&mut self, end: u32) -> Done<bool> {
        while self.on.kind() == TokenKind::Name
            && self.operator_ahead(1) == Some(Operator::PathSeparator)
        {
            self.on.step()?;
            self.on.step()?;
        }
        let (kind, word) = self.on.ahead(0);
        if kind != TokenKind::Name || word != words::CFG {
            let is_mark = (words::TEST..=words::LAST_TEST).contains(&word);
            return Ok(kind == TokenKind::Name && is_mark);
        }
        self.on.step()?;
        if self.on.ahead(1) == (TokenKind::Name, words::CFG_ALL) {
            self.on.step()?;
            self.on.step()?;
        }
        if !self.on.is_operator(Operator::ParenOpen) {
            return Ok(false);
        }
        self.on.step()?;
        while self.on.place() < end {
            let is_whole = !matches!(
                self.operator_ahead(1),
                Some(Operator::ParenOpen | Operator::Equal)
            );
            if self.is_word(words::TEST) && is_whole {
                return Ok(true);
            }
            self.on.skip_group()?;
        }
        Ok(false)
    }

    pub(super) fn visibility(&mut self) -> Done<Visibility> {
        if !self.on.eat_keyword(Keyword::Pub)? {
            return Ok(Visibility::Private);
        }
        // `pub (crate::A, B)` is a field of a tuple.
        let closes = self.operator_ahead(2) == Some(Operator::ParenClose);
        let is_part = self.on.is_operator(Operator::ParenOpen)
            && match self.keyword_ahead(1) {
                Some(Keyword::In) => true,
                Some(Keyword::Crate | Keyword::SelfValue | Keyword::Super) => closes,
                _ => false,
            };
        if !is_part {
            return Ok(Visibility::Public);
        }
        let is_own = self.keyword_ahead(1) == Some(Keyword::SelfValue);
        self.on.skip_group()?;
        Ok(if is_own {
            Visibility::Private
        } else {
            Visibility::Package
        })
    }
}
