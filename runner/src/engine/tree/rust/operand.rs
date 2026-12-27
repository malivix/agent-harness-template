//! The `Operand` type.

/// What an operand is, as far as the rules around it ask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Form {
    /// Nothing stands here.
    Absent,
    /// One name.
    Name,
    /// Names with `::` or dots.
    Chain,
    /// A chain whose last part is a field.
    Field,
    /// A number or a text, by its row in `Tree::literals`.
    Literal(usize),
    /// Something between `()` or `[]`.
    Group,
    /// `if`, `match`, a loop, a block or `name! {}`: at the start of a statement it is a whole
    /// one.
    Block,
    /// Anything else.
    Other,
}

/// A part of an expression between two operators.
#[derive(Clone, Copy, Debug)]
pub(super) struct Operand {
    /// Its first token, without signs such as `&`.
    pub(super) first: u32,
    pub(super) form: Form,
    /// A part of its chain is no name.
    pub(super) is_partial: bool,
    /// A sign such as `*` or `&` stands before it.
    pub(super) has_sign: bool,
}

impl Operand {
    pub(super) fn new(first: u32, form: Form) -> Self {
        let is_named = matches!(form, Form::Name | Form::Chain | Form::Field);
        Self {
            first,
            form,
            is_partial: !is_named,
            has_sign: false,
        }
    }
}
