//! Share of all ordered item pairs that file-level visibility permits.
use super::side::Side;
use crate::engine::answer::{Amount, BaseValue, Gap, Place, Reason, Rests, Sides, Value};
use crate::engine::facts::{FileRecord, SourceLanguage, TokenKind, Tokens, TypeForm, Visibility};
use crate::engine::{Fuel, Project, tokens};
use crate::measures::{Answers, MeasureId, View};
use std::collections::HashSet;

pub(super) const ROW: MeasureId = MeasureId("potential-links");

/// A literal list or tuple of Python names. Computed or mutated lists do not
/// tell us which names the author meant to make visible.
fn exports(
    record: &FileRecord,
    project: &Project,
    view: &View<'_>,
) -> Result<Option<HashSet<String>>, Reason> {
    if record.language != SourceLanguage::Python {
        return Ok(None);
    }
    view.work().draw(record.name_uses.len() as u64)?;
    if !record
        .items
        .iter()
        .any(|i| project.name(i.name) == "__all__")
        && !record
            .name_uses
            .iter()
            .any(|n| project.name(n.name()) == "__all__")
    {
        return Ok(None);
    }
    let file = project
        .sources()
        .file(record.file)
        .ok_or(Reason::PartUnread)?;
    let source = view.read_text(file)?;
    let mut list = Tokens::default();
    let mut fuel = Fuel::for_text(source.len());
    tokens(record.language, source.as_bytes(), &mut fuel, &mut list)?;
    view.work().draw(fuel.spent() + list.len() as u64)?;
    if !list.gaps.is_empty() {
        return Err(Reason::PartUnread);
    }
    let text = |i: usize| list.text(u32::try_from(i).unwrap_or(u32::MAX), source.as_bytes());
    let mut names = (0..list.len()).filter(|&i| text(i) == b"__all__");
    let i = names.next().ok_or(Reason::UnknownForm)?;
    if names.next().is_some() || text(i + 1) != b"=" || !matches!(text(i + 2), b"[" | b"(") {
        return Err(Reason::UnknownForm);
    }
    let end = *list.mate.get(i + 2).ok_or(Reason::UnknownForm)? as usize;
    if end <= i + 2
        || !matches!(
            list.kind.get(end + 1),
            Some(TokenKind::LineEnd | TokenKind::End)
        )
    {
        return Err(Reason::UnknownForm);
    }
    let mut result = HashSet::new();
    for j in i + 3..end {
        let raw = text(j);
        if (j - i - 3) % 2 == 1 {
            if raw != b"," {
                return Err(Reason::UnknownForm);
            }
            continue;
        }
        if raw.len() < 3 || !matches!(raw[0], b'\'' | b'"') || raw.last() != raw.first() {
            return Err(Reason::UnknownForm);
        }
        let name =
            std::str::from_utf8(&raw[1..raw.len() - 1]).map_err(|_encoding| Reason::NotText)?;
        if !name.chars().all(|c| c == '_' || c.is_alphanumeric()) {
            return Err(Reason::UnknownForm);
        }
        result.insert(name.to_owned());
    }
    if text(i + 2) == b"(" && end == i + 4 {
        return Err(Reason::UnknownForm);
    }
    Ok(Some(result))
}

#[derive(Default, Clone, Copy)]
struct Items {
    all: u64,
    public: u64,
}

fn count(
    record: &FileRecord,
    project: &Project,
    view: &View<'_>,
    group: &mut Items,
) -> Result<(), Reason> {
    view.work()
        .draw(1 + (record.items.len() + record.types.len() + record.exports.len()) as u64)?;
    let explicit = exports(record, project, view)?;
    let exported: HashSet<_> = record.exports.iter().map(|name| name.name).collect();
    let extensions: HashSet<_> = record
        .types
        .iter()
        .filter(|ty| ty.form == TypeForm::Extension)
        .map(|ty| ty.item)
        .collect();
    let mut access = Vec::with_capacity(record.items.len());
    for (row, item) in (0u32..).zip(&record.items) {
        let name = project.name(item.name);
        let extension = extensions.contains(&row);
        let visible = item.visibility == Visibility::Public;
        let public = match item.owner {
            Some(owner) => visible && *access.get(owner.index()).ok_or(Reason::UnclearLink)?,
            None => explicit.as_ref().map_or_else(
                || visible || exported.contains(&item.name),
                |all| all.contains(name),
            ),
        };
        access.push((public || extension) && !item.is_local);
        let export_list = record.language == SourceLanguage::Python && name == "__all__";
        if item.is_local || extension || export_list {
            continue;
        }
        group.all += 1;
        group.public += u64::from(public);
    }
    Ok(())
}

fn share(project: &Project, view: &View<'_>) -> Result<Value, Reason> {
    let side = Side::resolved(project, view.work())?;
    view.work().draw(1 + u64::from(side.count()) * 3)?;
    let mut groups = vec![Items::default(); side.count() as usize];
    for file in project.records() {
        if let Some(module) = side.module(file.file) {
            count(file, project, view, &mut groups[module as usize])?;
        }
    }
    let n = groups.iter().map(|g| g.all).sum::<u64>();
    if n < 2 {
        return Err(Reason::Undefined);
    }
    let whole = n.checked_mul(n - 1).ok_or(Reason::TooLarge)?;
    let public = groups.iter().map(|g| g.public).sum::<u64>();
    // The total cannot exceed n(n-1), already checked above.
    let part = groups
        .iter()
        .filter(|g| g.all > 0)
        .map(|g| g.all * (g.all - 1 + (public - g.public)))
        .sum();
    Ok(Value::exact(Amount::Share { part, whole }))
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    view.remaining(|view| {
        let old = view.bases()?;
        if old.is_empty() {
            return Err(Reason::NoMergeBase);
        }
        let head = share(view.head(), view)?;
        let bases = old
            .iter()
            .map(|base| share(base, view).map(BaseValue::same))
            .collect::<Result<_, _>>()?;
        out.looked(ROW, 1);
        out.value(ROW, Place::project(), Sides { head, bases }, Rests::OnScope);
        Ok(())
    })
    .map_err(Gap::whole)
}
