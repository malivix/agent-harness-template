//! Templates and markup. The lexer writes both in one form: a start, holes in curly brackets with
//! text between them, and an end.

use super::super::super::answer::Reason;
use super::super::super::facts::{LiteralUse, Operator, TokenKind};
use super::Script;
use super::item::Context;

impl Script<'_> {
    /// Moves over a template or a tag with all that is inside.
    pub(super) fn template(&mut self) -> Result<(), Reason> {
        self.reader.enter()?;
        // A text in `<a>{'b'}</a>` is given to the tag, and one in a template is only a part.
        let mut usage = LiteralUse::Passed;
        if self.is_template() {
            usage = LiteralUse::Other;
            self.mark_literal(usage);
        }
        if let Some(end) = self.enter_group()? {
            while self.reader.place() < end {
                let since = self.reader.place();
                self.template_part(usage)?;
                self.reader.moved(since)?;
            }
            self.leave_group(end)?;
        }
        self.reader.leave();
        Ok(())
    }

    fn template_part(&mut self, usage: LiteralUse) -> Result<(), Reason> {
        if self.reader.is_operator(Operator::BraceOpen) {
            return self.hole(usage);
        }
        if self.reader.is_operator(Operator::Less) {
            // `<Table<Row> rows={a}>`.
            return self.type_parameters();
        }
        if self.reader.kind() == TokenKind::TemplateStart {
            return self.template();
        }
        if self.is_attribute() {
            self.mark_literal(usage);
        }
        self.reader.step()
    }

    /// The text here is the value of an attribute: all others stand behind a hole.
    fn is_attribute(&self) -> bool {
        let before = self.reader.place().checked_sub(1);
        self.reader.kind() == TokenKind::Text
            && before.is_some_and(|before| self.is_at(before, Operator::Equal))
    }

    fn hole(&mut self, usage: LiteralUse) -> Result<(), Reason> {
        let Some(mate) = self.enter_group()? else {
            return Ok(());
        };
        // `{/* only a comment */}` is empty.
        if self.reader.place() < mate {
            self.expression(Context::used(usage))?;
            while self.reader.eat_operator(Operator::Comma)? {
                self.expression(Context::PLAIN)?;
            }
        }
        self.leave_group(mate)
    }
}
