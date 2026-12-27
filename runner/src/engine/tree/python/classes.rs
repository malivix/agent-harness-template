//! Classes.

use super::super::super::answer::Reason;
use super::super::super::facts::{
    ItemKind, LiteralUse, MemberKind, NameReach, NodeKind, Operator, Rows, TokenKind, TokenSpan,
    TypeForm, TypeMark, Visibility,
};
use super::context::{Context, Scope};
use super::{Python, row, rows};

impl Python<'_> {
    /// `class Name[T](Base, key=value):` with its body.
    pub(super) fn class(&mut self) -> Result<(), Reason> {
        let first = self.reader.place();
        let head = self.reader.open(NodeKind::Statement)?;
        self.reader.step()?;
        if self.reader.kind() != TokenKind::Name {
            self.reader.close(head);
            self.unknown();
            return self.end_line();
        }
        let item = self.add_item(first, ItemKind::Type);
        let is_public = self.visibility(self.reader.place()) == Visibility::Public;
        self.reader.step()?;
        let types = &mut self.reader.tree().types;
        types.push(TypeMark {
            item,
            form: TypeForm::Record,
            members: Rows::default(),
            bases: Rows::default(),
        });
        let own = row(types.len()) - 1;
        let outer = self.context;
        self.context = Context {
            scope: Scope::Class,
            owner: Some(item),
            receiver: None,
            is_public,
            ..outer
        };
        let names = self.names.enter();
        let fields = self.fields.enter();
        let type_names = self.reader.tree().names.len();
        self.type_parameters(Some(NameReach::Until(0)))?;
        let bases = self.bases()?;
        self.reader.close(head);
        let signature = TokenSpan {
            first,
            last: self.reader.last(),
        };
        let before = self.members.len();
        self.block(0)?;
        self.fields.leave(&fields);
        self.names.leave(&names);
        self.context = outer;
        self.reader.tree().end_names(type_names, self.end);
        let form = self.form(bases);
        let members = self.take_members(before, form);
        let span = TokenSpan {
            first,
            last: self.end,
        };
        let tree = self.reader.tree();
        if let Some(own) = tree.types.get_mut(own as usize) {
            own.form = form;
            own.members = members;
            own.bases = bases;
        }
        if let Some(item) = tree.items.get_mut(item as usize) {
            item.signature = signature;
            item.span = span;
        }
        Ok(())
    }

    /// The bases in their brackets. `metaclass=M` is none.
    fn bases(&mut self) -> Result<Rows, Reason> {
        let start = self.reader.tree().bases.len();
        if let Some(end) = self.reader.mate()
            && self.is(Operator::ParenOpen)
        {
            self.reader.step()?;
            let before = self.arguments.len();
            self.using(LiteralUse::Passed, |own| own.call_arguments(end))?;
            self.leave_group(end)?;
            let bases = self.arguments.drain(before..);
            let bases = bases.filter(|base| base.name.is_none());
            let bases = bases.map(|base| base.value);
            self.reader.tree().bases.extend(bases);
        }
        Ok(rows(start, self.reader.tree().bases.len()))
    }

    /// What the names of the bases say about the class.
    fn form(&mut self, bases: Rows) -> TypeForm {
        for index in bases.numbers() {
            let base = self.reader.tree().bases.get(index as usize).copied();
            let name = base.map_or(&[][..], |base| self.reader.text(self.base_name(base)));
            match name {
                b"Enum" | b"IntEnum" | b"StrEnum" | b"Flag" | b"IntFlag" => {
                    return TypeForm::Choice;
                }
                b"Protocol" => return TypeForm::Interface,
                _ => {}
            }
        }
        TypeForm::Record
    }

    /// The last name of a base, without the types in square brackets behind it.
    fn base_name(&self, base: TokenSpan) -> u32 {
        let mate = self.mate_of(base.last);
        if mate > base.first && mate < base.last {
            mate - 1
        } else {
            base.last
        }
    }

    /// Moves the members since `before` into the tree.
    fn take_members(&mut self, before: usize, form: TypeForm) -> Rows {
        let tree = self.reader.tree();
        let start = tree.members.len();
        tree.members
            .extend(self.members.drain(before..).map(|mut member| {
                // The names of an enum are its variants; what has a type is a field of each.
                if form == TypeForm::Choice && member.written.is_none() {
                    member.kind = MemberKind::Variant;
                }
                member
            }));
        rows(start, tree.members.len())
    }
}
