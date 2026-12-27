//! Paths in expressions and patterns.

use super::super::super::facts::Operator;
use super::operand::Form;
use super::{Done, Reader};

impl Reader<'_> {
    /// Reads `a::b::<T>::c` or `<T as A>::b` and adds its names to `names`. After
    /// `<T as A>` the path is partial, which the second part of the result says.
    pub(super) fn value_path(&mut self) -> Done<(Form, bool)> {
        let mut has_type = false;
        let mut count = 0_u32;
        if self.on.is_operator(Operator::Less) || self.on.is_operator(Operator::ShiftLeft) {
            self.generics()?;
            has_type = true;
        }
        let mut is_open = self.on.eat_operator(Operator::PathSeparator)? || !has_type;
        while is_open {
            if self.on.is_operator(Operator::Less) || self.on.is_operator(Operator::ShiftLeft) {
                self.generics()?;
            } else if self.is_path_name() || self.is_word(super::words::UNDERSCORE) {
                self.names.push(self.on.place());
                count = count.saturating_add(1);
                self.on.step()?;
            } else {
                self.unexpected();
                break;
            }
            is_open = self.on.eat_operator(Operator::PathSeparator)?;
        }
        let form = match count {
            1 if !has_type => Form::Name,
            _ => Form::Chain,
        };
        Ok((form, has_type))
    }

    /// True at the `!` of `name!(...)`, after the name.
    pub(super) fn is_macro_here(&self) -> bool {
        self.on.is_operator(Operator::Not)
            && matches!(
                self.operator_ahead(1),
                Some(Operator::ParenOpen | Operator::BracketOpen | Operator::BraceOpen)
            )
    }
}
