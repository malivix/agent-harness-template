//! Join concrete writes and calls with their owner. Keep only the strongest use.
use super::{
    FileId, FileRecord, HashMap, HashSet, Kind, NameId, Project, Reason, RowRef, Work,
    bind::{Bindings, Target},
    syntax,
};
use crate::engine::facts::{ItemKind, NameFlags, NameUse, RowId, ValueForm};

#[derive(Default)]
pub(super) struct Declarations<'a> {
    globals: HashSet<(FileId, &'a str)>,
    fields: HashSet<(FileId, &'a str, &'a str)>,
    instances: HashMap<(FileId, &'a str), &'a str>,
    controls: HashSet<(FileId, u32, NameId)>,
    stamp: HashSet<(FileId, NameId)>,
    functions: HashMap<RowRef, u32>,
}
impl<'a> Declarations<'a> {
    pub(super) fn add(
        &mut self,
        project: &'a Project,
        record: &FileRecord,
        work: &Work,
    ) -> Result<(), Reason> {
        let file = record.file;
        work.draw((record.notes.len() + record.functions.len() + record.items.len()) as u64)?;
        for note in record.notes_of(super::NAME) {
            let Some(name) = note.name else { continue };
            let text = project.name(name);
            if note.kind == syntax::GLOBAL {
                self.globals.insert((file, text));
            }
            if note.kind == syntax::PRIVATE
                && let Some((ty, field)) = text.split_once('.')
            {
                self.fields.insert((file, ty, field));
            }
            if note.kind == syntax::CONSTRUCTED
                && let Some((instance, ty)) = text.split_once('.')
            {
                self.instances.insert((file, instance), ty);
            }
            if note.kind == syntax::TESTED
                && let Ok(row) = u32::try_from(note.value)
            {
                self.controls.insert((file, row, name));
            }
        }
        for item in &record.items {
            if item.kind == ItemKind::Type {
                self.stamp.insert((file, item.name));
            }
        }
        for (row, f) in (0u32..).zip(&record.functions) {
            self.functions.insert(RowRef { file, row: f.item }, row);
        }
        Ok(())
    }

    pub(super) fn call(
        &self,
        project: &Project,
        at: RowRef,
        caller: RowRef,
        work: &Work,
    ) -> Result<Kind, Reason> {
        let Some(&row) = self.functions.get(&at) else {
            return Ok(Kind::Data);
        };
        let here = project.record(caller.file).ok_or(Reason::PartUnread)?;
        let there = project.record(at.file).ok_or(Reason::PartUnread)?;
        let args = here.calls[caller.row as usize]
            .arguments
            .of(&here.arguments);
        let params = there.functions[row as usize]
            .parameters
            .of(&there.parameters);
        let mut kind = Kind::Data;
        work.draw(args.len() as u64)?;
        for (arg, param) in args.iter().zip(params) {
            if arg.form == ValueForm::Flag
                && let Some(name) = arg.name.or(param.name)
                && self.controls.contains(&(at.file, row, name))
            {
                return Ok(Kind::Control);
            }
            if param
                .written
                .is_some_and(|ty| self.stamp.contains(&(at.file, ty)))
            {
                kind = Kind::Stamp;
            }
        }
        Ok(kind)
    }
}

pub(super) struct Writer<'a> {
    pub project: &'a Project,
    pub record: &'a FileRecord,
    pub names: Bindings<'a>,
    pub declarations: &'a Declarations<'a>,
    pub types: HashMap<(RowId, NameId), NameId>,
}

impl Writer<'_> {
    fn owner(&self, receiver: &str, scope: Option<RowId>) -> Result<Option<Target>, Reason> {
        let lookup = |s: &str| {
            self.names
                .names
                .get(s)
                .copied()
                .map_or(Ok(None), |t| t.map(Some).ok_or(Reason::UnclearLink))
        };
        if let (Some(row), Some(name)) = (scope, self.project.find(receiver)) {
            if let Some(ty) = self.types.get(&(row, name)) {
                let text = self.project.name(*ty);
                let spelling = text
                    .split(|c: char| !c.is_alphanumeric() && c != '_')
                    .rfind(|s| !s.is_empty())
                    .unwrap_or_default();
                return lookup(spelling);
            }
            if NameUse::find(&self.record.name_uses, scope, name)
                .is_some_and(|u| u.flags().has(NameFlags::MADE_HERE))
            {
                return Ok(None);
            }
        }
        lookup(receiver)
    }
    pub(super) fn write(
        &self,
        path: &str,
        scope: Option<RowId>,
    ) -> Result<Option<(FileId, Kind)>, Reason> {
        let mut parts = path.split('.');
        let Some(first) = parts.next() else {
            return Ok(None);
        };
        let Some(target) = self.owner(first, scope)? else {
            return Ok(None);
        };
        let file = target.file;
        let item = target
            .item
            .map(|n| self.project.name(n))
            .or_else(|| parts.next());
        let Some(item) = item else { return Ok(None) };
        let defs = self.declarations;
        if let Some(field) = parts.next() {
            let ty = defs.instances.get(&(file, item)).copied().unwrap_or(item);
            return Ok(
                (parts.next().is_none() && defs.fields.contains(&(file, ty, field)))
                    .then_some((file, Kind::Content)),
            );
        }
        Ok(defs
            .globals
            .contains(&(file, item))
            .then_some((file, Kind::Common)))
    }
}
