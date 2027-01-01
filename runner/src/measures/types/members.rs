//! Type identity and direct use of fields. A Go type can have methods in another file.
use super::NAME;
use crate::engine::answer::{Place, Reason};
use crate::engine::facts::{
    FileRecord, FunctionFlags, ItemKind, MemberKind, NameId, ParameterKind, RowRef, SourceLanguage,
    TypeForm, Visibility,
};
use crate::engine::{Notes, Project, Work};
use crate::measures::marks::code::Code;
use crate::measures::shape::types::Scopes;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

pub(super) const PRIVATE: u16 = 1;
pub(super) const PROTECTED: u16 = 6;

/// Keep the declaration tokens while the reader still knows the difference
/// between a private field and one that clients are free to read.
pub(super) fn visibility(code: &Code<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    let file = code.file;
    for ty in &file.tree.types {
        for field in ty.members.of(&file.tree.members) {
            if field.kind != MemberKind::Field {
                continue;
            }
            let n = field.name;
            let name = code.text(n);
            let before = |by| n.checked_sub(by).map_or("", |i| code.text(i));
            let private = match file.language {
                SourceLanguage::Go => name.starts_with(char::is_lowercase),
                SourceLanguage::Python => name.starts_with('_') && !name.ends_with("__"),
                SourceLanguage::Rust => matches!(before(1), "{" | ","),
                SourceLanguage::TypeScript
                | SourceLanguage::Script
                | SourceLanguage::JavaScript => {
                    let mut modifier = 1;
                    while matches!(
                        before(modifier),
                        "static" | "readonly" | "declare" | "override" | "abstract"
                    ) {
                        modifier += 1;
                    }
                    if before(modifier) == "protected" {
                        notes.add(PROTECTED, ty.item, Some(name), 0)?;
                    }
                    name.starts_with('#') || matches!(before(modifier), "private" | "#")
                }
            };
            if private {
                notes.add(PRIVATE, ty.item, Some(name), 0)?;
            }
        }
    }
    Ok(())
}

pub(super) type Key = (u32, Option<NameId>, NameId);
pub(super) type Types = BTreeMap<Key, Record>;

pub(super) struct Method {
    pub item: RowRef,
    pub function: RowRef,
    pub visible: bool,
    pub fields: BTreeSet<NameId>,
}

#[derive(Default)]
pub(super) struct Record {
    pub place: Option<Place>,
    pub fields: BTreeMap<NameId, bool>,
    pub methods: Vec<Method>,
    pub unclear: bool,
    pub fields_unclear: bool,
}

pub(super) fn key(record: &FileRecord, scope: u32, at: u32) -> Option<Key> {
    let own = record.items.get(at as usize)?;
    if own.kind != ItemKind::Type || own.is_local {
        return None;
    }
    let outer = own.owner.and_then(|id| record.items.get(id.index()));
    Some((scope, outer.map(|p| p.name), own.name))
}

fn methods(project: &Project, record: &FileRecord, scope: u32, types: &mut Types) {
    let mut locations = HashMap::new();
    for (index, f) in (0_u32..).zip(&record.functions) {
        if f.flags.has(FunctionFlags::TEST) || f.flags.has(FunctionFlags::NO_BODY) {
            continue;
        }
        let Some(owner) = f.owner.and_then(|owner| key(record, scope, owner.row())) else {
            continue;
        };
        let ty = types.entry(owner).or_default();
        ty.unclear |= !record.gaps.is_empty();
        let receiver = f
            .parameters
            .of(&record.parameters)
            .iter()
            .find(|p| p.kind == ParameterKind::Receiver)
            .and_then(|p| p.name);
        locations.insert(index, (owner, ty.methods.len(), receiver));
        let file = record.file;
        ty.methods.push(Method {
            item: RowRef { file, row: f.item },
            function: RowRef { file, row: index },
            visible: record.items[f.item as usize].visibility == Visibility::Public,
            fields: BTreeSet::new(),
        });
    }
    for usage in &record.field_uses {
        let Some(&(owner, index, receiver)) =
            usage.function.and_then(|row| locations.get(&row.row()))
        else {
            continue;
        };
        let direct = match record.language {
            SourceLanguage::Rust | SourceLanguage::Python => project.name(usage.receiver) == "self",
            SourceLanguage::Go => receiver == Some(usage.receiver),
            SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
                project.name(usage.receiver) == "this"
            }
        };
        if direct && let Some(ty) = types.get_mut(&owner) {
            ty.methods[index].fields.insert(usage.field);
        }
    }
}

pub(super) fn source<'a>(
    project: &'a Project,
    scopes: &Scopes<'a>,
    record: &FileRecord,
) -> Result<Option<(u32, &'a crate::engine::facts::SourceFile)>, Reason> {
    let file = project
        .sources()
        .file(record.file)
        .ok_or(Reason::PartUnread)?;
    Ok(scopes
        .number(file)
        .filter(|_| file.class.may_get_finding())
        .map(|scope| (scope, file)))
}

pub(super) fn read<'a>(
    project: &'a Project,
    scopes: &Scopes<'a>,
    work: &Work,
) -> Result<Types, Reason> {
    let mut types = Types::new();
    for record in project.records() {
        let Some((scope, file)) = source(project, scopes, record)? else {
            continue;
        };
        let sizes = [
            record.types.len(),
            record.members.len(),
            record.functions.len(),
            record.parameters.len(),
            record.field_uses.len(),
        ];
        work.draw(1 + sizes.into_iter().map(|n| n as u64).sum::<u64>() * 3)?;
        let private: HashSet<_> = record
            .notes_of(NAME)
            .iter()
            .filter(|note| note.kind == PRIVATE)
            .filter_map(|note| Some((note.line, note.name?)))
            .collect();
        for ty in record.types.iter().filter(|ty| ty.form == TypeForm::Record) {
            let Some(id) = key(record, scope, ty.item) else {
                continue;
            };
            let own = types.entry(id).or_default();
            own.unclear |= own.place.is_some() || !record.gaps.is_empty();
            let item = &record.items[ty.item as usize];
            own.place = Some(Place::lines(&file.path, item.lines).named(project.name(item.name)));
            for member in ty.members.of(&record.members) {
                if member.kind == MemberKind::Field {
                    own.fields
                        .insert(member.name, private.contains(&(ty.item, member.name)));
                }
            }
        }
        methods(project, record, scope, &mut types);
    }
    types.retain(|_, r| r.place.is_some());
    // Resolve only after all files have contributed their declarations.
    for ty in types.values_mut() {
        ty.fields_unclear = ty
            .methods
            .iter()
            .flat_map(|m| &m.fields)
            .any(|name| !ty.fields.contains_key(name));
    }
    Ok(types)
}
