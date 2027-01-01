//! Writes inside a value that may not run, where the tree has no node for the choice.
//!
//! `a?.b(x = 1)`, `const { b = (x = 1) } = a`, and in Python `a < b < (x := c)`, `[(x := b) for b in
//! a]` and `assert a, (x := b)`.

use super::super::facts::{Keyword, Operator, SourceLanguage, TokenKind, Tokens};
use super::Layout;

/// How many tokens are looked at for one write. With more it counts as one that may not run.
const MOST: u32 = 256;

/// True when the statement that starts at `first` can run without the write at `token`.
pub(super) fn can_be_left_out(layout: &Layout<'_>, token: u32, first: u32) -> bool {
    let mut look = Look { layout, left: MOST };
    let found = match layout.language {
        // `&&`, `||`, `if` and `match` are the only choices, and the tree has them.
        SourceLanguage::Rust | SourceLanguage::Go => Some(false),
        SourceLanguage::Python => look.around(token, first, Look::in_python),
        SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
            look.around(token, first, Look::in_script)
        }
    };
    found.unwrap_or(true)
}

impl Layout<'_> {
    /// A step can run without evaluating every operand in it.
    pub(in crate::engine) fn skips_read(&self, token: u32, first: u32) -> bool {
        self.keyword(first) == Some(Keyword::Assert) || can_be_left_out(self, token, first)
    }
}

/// Each answer is `None` when it takes too many tokens.
struct Look<'a> {
    layout: &'a Layout<'a>,
    left: u32,
}

impl Look<'_> {
    /// Asks at `token` and at each bracket around it that belongs to the statement.
    fn around(
        &mut self,
        token: u32,
        first: u32,
        is_choice: fn(&mut Self, u32, u32) -> Option<bool>,
    ) -> Option<bool> {
        let mut own = token;
        loop {
            if is_choice(self, own, first)? {
                return Some(true);
            }
            let bracket = self.layout.around(own);
            if bracket == Tokens::NONE || bracket < first {
                return Some(false);
            }
            own = bracket;
        }
    }

    /// The token before `token`, or the bracket that opens what ends there.
    fn before(&mut self, token: u32) -> Option<u32> {
        self.left = self.left.checked_sub(1)?;
        let before = token.saturating_sub(1);
        Some(self.layout.opening(before).unwrap_or(before))
    }

    fn in_python(&mut self, own: u32, first: u32) -> Option<bool> {
        let layout = self.layout;
        let start = match layout.around(own) {
            bracket if bracket == Tokens::NONE || bracket < first => first,
            bracket => bracket + 1,
        };
        let mut compared = 0;
        let mut token = own;
        while token > start {
            token = self.before(token)?;
            match (layout.operator(token), layout.keyword(token)) {
                (Some(Operator::Comma), _) => {
                    // The message of an `assert`.
                    if start == first && layout.keyword(first) == Some(Keyword::Assert) {
                        return Some(true);
                    }
                    break;
                }
                (Some(Operator::Colon | Operator::Define), _) => break,
                (Some(sign), _) if super::layout::assigns(sign) => break,
                (
                    Some(
                        Operator::Less
                        | Operator::Greater
                        | Operator::LessOrEqual
                        | Operator::GreaterOrEqual
                        | Operator::Same
                        | Operator::Different,
                    ),
                    _,
                )
                | (_, Some(Keyword::Is | Keyword::In)) => compared += 1,
                (_, Some(Keyword::And | Keyword::Or | Keyword::If | Keyword::Else)) => break,
                _ => {}
            }
        }
        // `a < b < c` ends when the first part does not hold.
        if compared > 1 {
            return Some(true);
        }
        if start == first {
            return Some(false);
        }
        self.has_loop(start)
    }

    /// True for the bracket of a comprehension, whose first token is `start`.
    fn has_loop(&mut self, start: u32) -> Option<bool> {
        let mut token = start;
        while token < self.layout.full_end(start) {
            self.left = self.left.checked_sub(1)?;
            if self.layout.keyword(token) == Some(Keyword::For) {
                return Some(true);
            }
            token = self.layout.closing(token).unwrap_or(token) + 1;
        }
        Some(false)
    }

    fn in_script(&mut self, own: u32, first: u32) -> Option<bool> {
        let is_called = self.layout.closing(own).is_some();
        Some((is_called && self.is_behind_question(own, first)?) || self.is_default(own, first)?)
    }

    /// True for the bracket in `a?.b(…)`, `a?.[…]` and `a?.b.c[0](…)`.
    fn is_behind_question(&mut self, bracket: u32, first: u32) -> Option<bool> {
        let layout = self.layout;
        // `a?.b<T>(…)`. It can be a comparison too.
        if layout.operator_before(bracket) == Some(Operator::Greater) {
            return Some(true);
        }
        let mut token = bracket;
        let mut was_name = false;
        while token > first {
            token = self.before(token)?;
            let is_name = layout.kind(token) == TokenKind::Name;
            match layout.operator(token) {
                Some(Operator::OptionalDot) => return Some(true),
                Some(Operator::Dot | Operator::Not) => {}
                Some(_) if layout.closing(token).is_some() => {}
                // Two names side by side stand in two statements.
                None if is_name && !was_name => {}
                _ => return Some(false),
            }
            was_name = is_name;
        }
        Some(false)
    }

    /// True in the value behind `=` in a pattern or in the list of parameters, with which the body
    /// starts. No other bracket inside of a statement holds that sign but `(b = c)`.
    fn is_default(&mut self, own: u32, first: u32) -> Option<bool> {
        let layout = self.layout;
        let bracket = layout.around(own);
        let is_group = layout.operator(bracket) == Some(Operator::ParenOpen)
            && layout.nodes.get(1).is_none_or(|body| body.token != bracket);
        let is_pattern = bracket != Tokens::NONE && bracket >= first && !is_group;
        let mut token = own;
        while is_pattern && token > bracket + 1 {
            token = self.before(token)?;
            match layout.operator(token) {
                Some(Operator::Equal) => return Some(true),
                Some(Operator::Comma) => break,
                _ => {}
            }
        }
        Some(false)
    }
}
