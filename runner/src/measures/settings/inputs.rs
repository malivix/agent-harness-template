//! Shared inputs for settings and public contracts.
use super::{Project, Reason, View};
use crate::engine::facts::{FileRecord, PathClass, SourceFile, TokenKind};
use crate::formats::{FormatFile, Formats, YamlNode};
use crate::measures::marks::code::Code;

pub(super) fn each_product(
    view: &View<'_>,
    project: &Project,
    mut visit: impl FnMut(&FileRecord, &SourceFile) -> Result<(), Reason>,
) -> Result<(), Reason> {
    for record in project.records() {
        view.work().draw(1 + record.notes.len() as u64)?;
        let file = project
            .sources()
            .file(record.file)
            .ok_or(Reason::PartUnread)?;
        if file.class == PathClass::Product {
            visit(record, file)?;
        }
    }
    Ok(())
}

pub(super) fn parse(view: &View<'_>, file: &SourceFile, text: &str) -> Result<Formats, Reason> {
    let mut parsed = Formats::default();
    parsed.read(
        &FormatFile {
            path: &file.path,
            text,
        },
        view.work(),
    );
    if let Some(gap) = parsed.gaps.first() {
        return Err(gap.reason);
    }
    Ok(parsed)
}

pub(super) fn in_env(nodes: &[YamlNode], node: &YamlNode) -> bool {
    node.key.as_deref() == Some("name")
        && node
            .parent
            .and_then(|id| nodes.get(id as usize))
            .and_then(|p| p.parent)
            .and_then(|i| nodes.get(i as usize))
            .and_then(|n| n.key.as_deref())
            == Some("env")
}

pub(super) fn argument<'a>(code: &Code<'a>, at: u32) -> Option<&'a str> {
    if code.kind(at) != TokenKind::Text || !matches!(code.text(at + 1), "," | ")" | "]") {
        return None;
    }
    let text = code.text(at);
    let quote = text.chars().next()?;
    if !matches!(quote, '\'' | '"' | '`') {
        return None;
    }
    text.strip_prefix(quote)?.strip_suffix(quote)
}
