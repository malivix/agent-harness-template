//! Looks ahead that tell a function from what looks like one at its start.

use super::super::super::answer::Reason;
use super::super::super::facts::{Keyword, Operator, TokenKind, Tokens};
use super::item::Colon;
use super::{Script, keyword_of, operator_of, operator_token};

/// One look for the `:` behind arrow functions between `?` and `:`. It answers for all of them, so
/// a chain of many costs no more than one.
#[derive(Debug)]
pub(super) struct ColonLook {
    end: u32,
    /// The first token behind each `=>`, in order, and whether a `:` ends its branch.
    arrows: Vec<(u32, bool)>,
}

impl ColonLook {
    fn set(&mut self, row: usize) {
        if let Some(arrow) = self.arrows.get_mut(row) {
            arrow.1 = true;
        }
    }

    fn answer(&self, token: u32) -> Option<bool> {
        let row = self.arrows.binary_search_by_key(&token, |arrow| arrow.0);
        row.ok()
            .and_then(|row| self.arrows.get(row))
            .map(|arrow| arrow.1)
    }
}

impl Script<'_> {
    /// The closing partner of the bracket at `token`.
    pub(super) fn mate_of(&self, token: u32) -> Option<u32> {
        let mate = *self.reader.tokens().mate.get(token as usize)?;
        (mate != Tokens::NONE && mate > token).then_some(mate)
    }

    pub(super) fn is_at(&self, token: u32, operator: Operator) -> bool {
        self.token(token) == operator_token(operator)
    }

    /// True when the parameters of an arrow function start at `token`: `(a) =>`, `(a): T =>`
    /// or `<T>(a) =>`.
    pub(super) fn is_arrow(&mut self, token: u32, colon: Colon) -> Result<bool, Reason> {
        let mut open = token;
        if self.is_at(token, Operator::Less) {
            match self.arguments_end(token)? {
                Some(end) => open = end,
                None => return Ok(false),
            }
        }
        if !self.is_at(open, Operator::ParenOpen) {
            return Ok(false);
        }
        let Some(mate) = self.mate_of(open) else {
            return Ok(false);
        };
        if self.is_at(mate + 1, Operator::FatArrow) {
            return Ok(true);
        }
        if !self.is_at(mate + 1, Operator::Colon) {
            return Ok(false);
        }
        let Some(end) = self.type_end(mate + 2)? else {
            return Ok(false);
        };
        let body = self.arrow_end(end);
        if body == end {
            return Ok(false);
        }
        // In `a ? (b) : c => d` the colon belongs to the `?`, but in `a ? (b): c => d : e` it
        // belongs to the function. The compiler decides by the second colon as well.
        Ok(colon == Colon::Free || self.has_colon_after(body)?)
    }

    /// True when a `:` follows the expression at `token`, which stands behind an `=>`.
    fn has_colon_after(&mut self, token: u32) -> Result<bool, Reason> {
        if self.is_at(token, Operator::BraceOpen) {
            let mate = self.mate_of(token);
            return Ok(mate.is_some_and(|mate| self.is_at(mate + 1, Operator::Colon)));
        }
        while self.colons.last().is_some_and(|look| look.end < token) {
            self.colons.pop();
        }
        if let Some(answer) = self.colons.last().and_then(|look| look.answer(token)) {
            return Ok(answer);
        }
        let look = self.look_for_colons(token)?;
        let answer = look.answer(token).unwrap_or(false);
        self.colons.push(look);
        Ok(answer)
    }

    /// Goes to the `:` that ends the branch at `token`, and answers for each arrow on the way.
    fn look_for_colons(&mut self, token: u32) -> Result<ColonLook, Reason> {
        let mut look = ColonLook {
            end: token,
            arrows: vec![(token, false)],
        };
        // The arrows that have no answer yet, each with the number of `?` open around it. A
        // later one never has fewer, because a colon that closes a `?` also answers.
        let mut waiting = vec![(0, 0_u32)];
        let mut questions = 0_u32;
        while !waiting.is_empty() {
            self.reader.fuel().draw(1)?;
            let pair = self.token(look.end);
            if matches!(pair.0, TokenKind::End | TokenKind::TemplateEnd)
                || self.starts_label(look.end)
            {
                break;
            }
            match operator_of(pair) {
                Some(Operator::Question) => questions += 1,
                Some(Operator::Colon) => {
                    let first = waiting.partition_point(|&(_, around)| around < questions);
                    waiting.drain(first..).for_each(|(row, _)| look.set(row));
                    questions = questions.saturating_sub(1);
                }
                Some(Operator::FatArrow) => {
                    waiting.push((look.arrows.len(), questions));
                    look.arrows.push((look.end + 1, false));
                }
                Some(Operator::Comma | Operator::Semicolon) => break,
                Some(operator) if operator.is_closing() => break,
                _ => {}
            }
            look.end = self.mate_of(look.end).unwrap_or(look.end) + 1;
        }
        Ok(look)
    }

    /// A statement with a label starts at `token`: `a: for (;;) {}` on a new line, behind a value.
    fn starts_label(&self, token: u32) -> bool {
        self.token(token).0 == TokenKind::Name
            && self.is_at(token + 1, Operator::Colon)
            && self.is_broken(token)
            && token.checked_sub(1).is_some_and(|before| {
                let before = self.token(before);
                before.0 != TokenKind::Operator
                    || operator_of(before).is_some_and(Operator::is_closing)
            })
    }

    /// True when the `function` or `class` here is the whole value: nothing after its body goes
    /// on with the expression, as `.bind(x)` or `as T` would.
    pub(super) fn is_whole(&mut self) -> Result<bool, Reason> {
        let Some(body) = self.body_ahead()? else {
            return Ok(false);
        };
        let Some(mate) = self.mate_of(body) else {
            return Ok(false);
        };
        let next = self.token(mate + 1);
        let is_after_break = self.is_broken(mate + 1);
        if let Some(operator) = operator_of(next) {
            let starts_statement = matches!(
                operator,
                Operator::At
                    | Operator::BraceOpen
                    | Operator::Not
                    | Operator::Tilde
                    | Operator::Increment
                    | Operator::Decrement
            );
            return Ok(operator.is_closing()
                || matches!(operator, Operator::Comma | Operator::Semicolon)
                || (is_after_break && starts_statement));
        }
        let goes_on = matches!(keyword_of(next), Some(Keyword::In | Keyword::Instanceof))
            || next.0 == TokenKind::TemplateStart;
        let is_end = matches!(next.0, TokenKind::End | TokenKind::TemplateEnd);
        Ok(is_end || (is_after_break && !goes_on))
    }

    /// The `{` of the body of the `function` or `class` here.
    fn body_ahead(&mut self) -> Result<Option<u32>, Reason> {
        let mut place = self.reader.place();
        loop {
            self.reader.fuel().draw(1)?;
            let pair = self.token(place);
            if pair.0 == TokenKind::End {
                return Ok(None);
            }
            place = match operator_of(pair) {
                Some(Operator::BraceOpen) => return Ok(Some(place)),
                Some(Operator::Semicolon) => return Ok(None),
                Some(Operator::Less) => match self.arguments_end(place)? {
                    Some(end) => end,
                    None => place + 1,
                },
                // The type that a function returns can hold a `{` of its own.
                Some(Operator::Colon) => match self.type_end(place + 1)? {
                    Some(end) => end,
                    None => return Ok(None),
                },
                Some(operator) if operator.is_closing() => return Ok(None),
                _ => self.mate_of(place).unwrap_or(place) + 1,
            };
        }
    }
}
