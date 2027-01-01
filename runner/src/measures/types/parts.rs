//! Independent groups in a type and in a file, compared with every merge base.
mod groups;
use super::members::{self, Key, Record};
use crate::engine::answer::{BaseValue, Gap, PairKind, Place, Reason, Rests, Sides, Value};
use crate::engine::facts::{FileRecord, FunctionFlags, RowRef, SideSet, SourceLanguage};
use crate::engine::{Project, Work};
use crate::measures::changed::moves;
use crate::measures::shape::types::Scopes;
use crate::measures::{Answers, MeasureId, View};
use groups::Groups;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Arc;

pub(super) const ROW: MeasureId = MeasureId("lcom4-parts");

#[derive(PartialOrd, Ord, PartialEq, Eq)]
enum Subject {
    File(Arc<Path>),
    Type(Key),
}
struct Part {
    at: Place,
    count: Option<u64>,
}
type Side = BTreeMap<Subject, Part>;

fn constructor(lang: SourceLanguage, name: &str) -> bool {
    match lang {
        SourceLanguage::Python => matches!(name, "__init__" | "__new__"),
        SourceLanguage::Rust => name == "new",
        SourceLanguage::Go => false,
        SourceLanguage::TypeScript | SourceLanguage::JavaScript | SourceLanguage::Script => {
            name == "constructor"
        }
    }
}

fn methods(ty: &Record, project: &Project, work: &Work) -> Result<Option<u64>, Reason> {
    if ty.unclear {
        return Ok(None);
    }
    let mut groups = Groups::default();
    for method in &ty.methods {
        let file = project.record(method.item.file).ok_or(Reason::PartUnread)?;
        let item = &file.items[method.item.row as usize];
        if constructor(file.language, project.name(item.name)) {
            continue;
        }
        groups.add(method.item, item.lines);
        groups.user(method.function, method.item);
        for &name in &method.fields {
            if !ty.fields.contains_key(&name) {
                return Ok(None);
            }
            groups.field(name, method.item);
        }
    }
    groups.count(project, work)
}

fn file_groups(file: &FileRecord, project: &Project, work: &Work) -> Result<Option<u64>, Reason> {
    if !file.gaps.is_empty() {
        return Ok(None);
    }
    let mut groups = Groups::default();
    let at = |row| RowRef {
        file: file.file,
        row,
    };
    for (i, item) in (0_u32..).zip(&file.items) {
        if !item.is_local && item.owner.is_none() {
            groups.add(at(i), item.lines);
        }
    }
    for (i, f) in (0_u32..).zip(&file.functions) {
        if f.flags.has(FunctionFlags::TEST)
            || f.owner.is_some() && constructor(file.language, project.name(f.name))
        {
            continue;
        }
        let mut row = f.item;
        while let Some(owner) = file.items[row as usize].owner {
            work.draw(1)?;
            row = owner.row();
        }
        groups.user(at(i), at(row));
    }
    groups.count(project, work)
}

fn read<'a>(
    project: &'a Project,
    scopes: &Scopes<'a>,
    renames: &HashMap<&Path, &Arc<Path>>,
    work: &Work,
) -> Result<Side, Reason> {
    let mut side = Side::new();
    for (key, ty) in members::read(project, scopes, work)? {
        if ty.methods.is_empty() {
            continue;
        }
        let Some(at) = ty.place.clone() else { continue };
        let count = methods(&ty, project, work)?;
        side.insert(Subject::Type(key), Part { at, count });
    }
    for file in project.records() {
        let Some((_, source)) = members::source(project, scopes, file)? else {
            continue;
        };
        work.draw(1 + file.items.len() as u64)?;
        let Some(first) = file.items.iter().find(|i| i.owner.is_none() && !i.is_local) else {
            continue;
        };
        let path = &source.path;
        let key = if source.side.has(SideSet::HEAD) {
            path
        } else {
            renames.get(&**path).copied().unwrap_or(path)
        };
        let mut span = first.lines;
        for item in &file.items {
            span.last = span.last.max(item.lines.last);
        }
        let at = Place::lines(path, span).named("file");
        let count = file_groups(file, project, work)?;
        side.insert(Subject::File(Arc::clone(key)), Part { at, count });
    }
    Ok(side)
}

fn old(base: &Side, key: &Subject, at: &Place) -> BaseValue {
    let Some(part) = base.get(key) else {
        return BaseValue::Absent;
    };
    let Some(n) = part.count else {
        return BaseValue::Unknown(Reason::UnclearLink);
    };
    if part.at.path == at.path {
        return BaseValue::same(Value::count(n));
    }
    BaseValue::Known {
        value: Value::count(n),
        pair: PairKind::Moved,
        path: part.at.path.clone(),
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    view.remaining(|v|{
        let projects=v.bases()?;
        if projects.is_empty(){return Err(Reason::NoMergeBase);}
        let scopes=Scopes::new(v,projects.len());
        let renames=moves(v.sources()).collect();
        let head=read(v.head(),&scopes,&renames,v.work())?;
        let bases=projects.iter().map(|p|read(p,&scopes,&renames,v.work())).collect::<Result<Vec<_>,_>>()?;
        out.looked(ROW,head.len()as u64);
        for (key,part) in head{
            let Some(n)=part.count else{
                out.unresolved_item(ROW,part.at.gap(Reason::UnclearLink));
                continue;
            };
            let before=bases.iter().map(|b|old(b,&key,&part.at)).collect();
            let kind=match key{Subject::File(_)=>"top-level items",Subject::Type(_)=>"methods"};
            out.explain(ROW,&part.at,format!("{n} groups of {kind} cover at least 30 lines each. A callback can hide a connection."));
            out.value(ROW,part.at,Sides{head:Value::count(n),bases:before},Rests::OnPlace);
        }
        Ok(())
    }).map_err(Gap::whole)
}
