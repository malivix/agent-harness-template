//! Gives the names of a record other numbers.

use super::super::facts::{FileRecord, KeptFunction, NameId, NameUse, TokenKind};

/// Calls `new` for every name of `record`, in an order that depends only on the record, and puts
/// the result in its place. `name_uses` and `text_uses` must be sorted again afterwards.
pub(in crate::engine) fn change_names(
    record: &mut FileRecord,
    mut new: impl FnMut(NameId) -> NameId,
) {
    let mut change = |name: &mut NameId| *name = new(*name);
    for function in &mut record.functions {
        change(&mut function.name);
        function.result.as_mut().map(&mut change);
    }
    for parameter in &mut record.parameters {
        parameter.name.as_mut().map(&mut change);
        parameter.written.as_mut().map(&mut change);
    }
    for item in &mut record.items {
        change(&mut item.name);
        change(&mut item.signature);
    }
    for member in &mut record.members {
        change(&mut member.name);
        member.written.as_mut().map(&mut change);
    }
    record.bases.iter_mut().for_each(&mut change);
    for field in &mut record.field_uses {
        change(&mut field.receiver);
        change(&mut field.field);
    }
    for import in &mut record.imports {
        change(&mut import.path);
        import.here.as_mut().map(&mut change);
        import.file.as_mut().map(&mut change);
    }
    for name in record.import_names.iter_mut().chain(&mut record.exports) {
        change(&mut name.name);
        change(&mut name.here);
    }
    for load in &mut record.loads {
        load.path.as_mut().map(&mut change);
    }
    record.callee_names.iter_mut().for_each(&mut change);
    for argument in &mut record.arguments {
        argument.name.as_mut().map(&mut change);
        argument.value.as_mut().map(&mut change);
    }
    for literal in &mut record.literals {
        change(&mut literal.text);
    }
    for note in &mut record.notes {
        note.name.as_mut().map(&mut change);
    }
    for own in record.name_uses.iter_mut().chain(&mut record.text_uses) {
        *own = NameUse::new(own.function(), new(own.name()), own.flags());
    }
}

/// The same for a function that was kept.
pub(in crate::engine) fn change_kept_names(
    kept: &mut KeptFunction,
    mut new: impl FnMut(NameId) -> NameId,
) {
    for name in &mut kept.parameters {
        *name = new(*name);
    }
    for (kind, value) in kept.tokens.kind.iter().zip(&mut kept.tokens.value) {
        if matches!(kind, TokenKind::Name | TokenKind::Lifetime) {
            *value = new(NameId::new(*value)).number();
        }
    }
    for text in &mut kept.tokens.text_names {
        text.name = new(NameId::new(text.name)).number();
    }
}
