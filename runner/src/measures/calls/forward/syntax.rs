//! Save only calls that occupy the complete body and pass every parameter in order.
use super::{FileText, FunctionFlags, Notes, Reason};
use crate::engine::facts::{CallMark, FunctionMark, ParameterKind, TokenKind};
use crate::measures::marks::code::Code;

pub(super) const FORWARD: u16 = 60;
pub(super) const FIELD: u16 = 61;
pub(super) const TYPE: u16 = 62;

fn body(code: &Code<'_>, f: &FunctionMark, call: &CallMark) -> bool {
    let tree = code.file.tree;
    let path = call.callee.of(&tree.segments);
    let (Some(&first), Some(&last)) = (path.first(), path.last()) else {
        return false;
    };
    if call.is_partial
        || code.text(last + 1) != "("
        || f.flags.has(FunctionFlags::TEST)
        || f.flags.has(FunctionFlags::NO_BODY)
    {
        return false;
    }
    let start = tree.items[f.item as usize].signature.last + 1;
    let close = code.close(last + 1);
    if first < start || close > f.span.last || close <= last + 1 {
        return false;
    }
    if !(start..first).all(|i| {
        matches!(code.kind(i), TokenKind::LineEnd | TokenKind::Indent)
            || matches!(code.text(i), "{" | ":" | "=>" | "return" | "await")
    }) {
        return false;
    }
    if !(close + 1..=f.span.last).all(|i| {
        matches!(code.kind(i), TokenKind::LineEnd | TokenKind::Dedent)
            || matches!(code.text(i), ";" | "}")
    }) {
        return false;
    }
    let mut args = call.arguments.of(&tree.arguments).iter();
    for p in f.parameters.of(&tree.parameters) {
        if p.kind == ParameterKind::Receiver {
            continue;
        }
        let (Some(name), Some(arg)) = (p.name, args.next()) else {
            return false;
        };
        let at = arg.value.first;
        if p.kind != ParameterKind::Needed
            || at != arg.value.last
            || code.text(at) != code.text(name)
            || arg
                .name
                .is_some_and(|key| code.text(key) != code.text(name))
        {
            return false;
        }
    }
    args.next().is_none()
}

fn fields(code: &Code<'_>, f: &FunctionMark, notes: &mut Notes<'_>) -> Result<(), Reason> {
    let Some(owner) = f.owner else { return Ok(()) };
    if !matches!(code.text(f.name), "__init__" | "constructor") {
        return Ok(());
    }
    let mut types = std::collections::HashMap::new();
    for p in f.parameters.of(&code.file.tree.parameters) {
        let (Some(key), Some(span)) = (p.name, p.written) else {
            continue;
        };
        let ty = code.text(span.last);
        let name = code.text(key);
        types.insert(name, ty);
        if key > 0
            && matches!(
                code.text(key - 1),
                "private" | "readonly" | "protected" | "public"
            )
        {
            notes.add(FIELD, owner, Some(name), 0)?;
            notes.add(TYPE, owner, Some(ty), 0)?;
        }
    }
    for i in f.span.first..f.span.last {
        if !matches!(code.text(i), "self" | "this")
            || code.text(i + 1) != "."
            || code.text(i + 3) != "="
        {
            continue;
        }
        let rhs = i + 4 + u32::from(code.text(i + 4) == "new");
        let value = code.text(rhs);
        let ty = if code.text(rhs + 1) == "(" {
            Some(value)
        } else {
            types.get(value).copied()
        };
        if let Some(ty) = ty {
            notes.add(FIELD, owner, Some(code.text(i + 2)), 0)?;
            notes.add(TYPE, owner, Some(ty), 0)?;
        }
    }
    Ok(())
}

pub(in crate::measures::calls) fn note(
    file: &FileText<'_>,
    notes: &mut Notes<'_>,
) -> Result<(), Reason> {
    let code = Code::new(file);
    let functions = &file.tree.functions;
    let mut single = vec![None; functions.len()];
    for (row, call) in (0u32..).zip(&file.tree.calls) {
        let Some(id) = call.function else { continue };
        let slot = &mut single[id as usize];
        *slot = Some(if slot.is_some() { u32::MAX } else { row });
    }
    for (f, row) in functions.iter().zip(single) {
        fields(&code, f, notes)?;
        if let Some(at) = row
            && at != u32::MAX
            && body(&code, f, &file.tree.calls[at as usize])
        {
            notes.add(FORWARD, at, None, 0)?;
        }
    }
    Ok(())
}
