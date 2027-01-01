//! Keep the class and method distinctions that are visible only in the tree.
use crate::engine::Notes;
use crate::engine::answer::Reason;
use crate::engine::facts::{
    FunctionFlags, FunctionMark, ItemKind, NodeKind, SourceLanguage, TokenKind, TypeForm,
};
use crate::measures::marks::code::Code;

pub(super) const EXTENDS: u16 = 2;
pub(super) const STUB: u16 = 3;
pub(super) const ABSTRACT: u16 = 4;
pub(super) const STATIC: u16 = 5;

pub(super) fn supported(language: SourceLanguage) -> bool {
    matches!(
        language,
        SourceLanguage::Python
            | SourceLanguage::TypeScript
            | SourceLanguage::Script
            | SourceLanguage::JavaScript
    )
}

fn stub(code: &Code<'_>, f: &FunctionMark) -> bool {
    let nodes = &code.file.tree.nodes;
    let at = f.node.index() + 1;
    let Some(block) = nodes.get(at).filter(|n| n.kind == NodeKind::Block) else {
        return false;
    };
    let end = at + 1 + block.size as usize;
    let mut i = at + 1;
    if code.file.language == SourceLanguage::Python
        && i < end
        && nodes[i].kind == NodeKind::Statement
        && code.kind(nodes[i].token) == TokenKind::Text
    {
        // A docstring alone does not implement a method.
        i += 1 + nodes[i].size as usize;
    }
    if i >= end {
        return true;
    }
    let first = nodes[i];
    if i + 1 + first.size as usize != end {
        return false;
    }
    first.kind == NodeKind::Throw
        || first.kind == NodeKind::Statement
            && matches!(code.text(first.token), "pass" | "..." | ";")
}

fn abstract_method(code: &Code<'_>, f: &FunctionMark) -> bool {
    if f.flags.has(FunctionFlags::NO_BODY) {
        return true;
    }
    if code.file.language != SourceLanguage::Python {
        return false;
    }
    let mut prev = f.span.first;
    while prev > 0 && matches!(code.kind(prev - 1), TokenKind::LineEnd | TokenKind::Indent) {
        prev -= 1;
    }
    prev > 0 && code.text(prev - 1) == "abstractmethod"
}

pub(in crate::measures::types) fn notes(
    code: &Code<'_>,
    notes: &mut Notes<'_>,
) -> Result<(), Reason> {
    let file = code.file;
    if !supported(file.language) {
        return Ok(());
    }
    if file.language != SourceLanguage::Python {
        for ty in file
            .tree
            .types
            .iter()
            .filter(|ty| ty.form == TypeForm::Record)
        {
            if let Some(base) = ty.bases.of(&file.tree.bases).first()
                && base.first > 0
                && code.text(base.first - 1) == "extends"
            {
                notes.add(EXTENDS, ty.item, None, 0)?;
            }
        }
    }
    for f in &file.tree.functions {
        let Some(owner) = f.owner.and_then(|id| file.tree.items.get(id as usize)) else {
            continue;
        };
        if owner.kind != ItemKind::Type {
            continue;
        }
        if abstract_method(code, f) {
            notes.add(ABSTRACT, f.item, None, 0)?;
        } else if stub(code, f) {
            notes.add(STUB, f.item, None, 0)?;
        }
        let is_static = if file.language == SourceLanguage::Python {
            f.flags.has(FunctionFlags::STATIC_METHOD)
        } else {
            (f.name.saturating_sub(4)..f.name)
                .rev()
                .take_while(|&n| !matches!(code.text(n), ";" | "{" | "}"))
                .any(|n| code.text(n) == "static")
        };
        if is_static {
            notes.add(STATIC, f.item, None, 0)?;
        }
    }
    Ok(())
}
