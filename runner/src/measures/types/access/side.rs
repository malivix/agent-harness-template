//! A field is identified by its declaring type as well as by its name.
use super::super::{
    NAME,
    members::{self, Key, Types},
};
use crate::engine::answer::{Place, Reason};
use crate::engine::facts::{
    FileRecord, FunctionFlags, Link, NameId, ParameterKind, RowRef, SourceLanguage, TypeForm,
};
use crate::engine::{Project, Work, Written};
use crate::measures::shape::types::Scopes;
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub(super) struct Usage {
    pub place: Place,
    pub used: BTreeMap<Key, BTreeSet<NameId>>,
    pub unclear: BTreeSet<(NameId, NameId)>,
    pub weight: u64,
    pub name: NameId,
    targets: HashMap<NameId, Option<Key>>,
}
#[derive(Default)]
pub(super) struct Fields {
    pub names: BTreeSet<NameId>,
    pub choice: bool,
    pub duplicate: bool,
    written: HashMap<NameId, NameId>,
    item: Option<RowRef>,
}
#[derive(Default)]
pub(super) struct Side {
    pub types: Types,
    pub fields: BTreeMap<Key, Fields>,
    pub functions: BTreeMap<RowRef, Usage>,
    items: HashMap<RowRef, Key>,
}

impl Side {
    pub(super) fn read<'a>(
        project: &'a Project,
        scopes: &Scopes<'a>,
        work: &Work,
    ) -> Result<Self, Reason> {
        let mut side = Self {
            types: members::read(project, scopes, work)?,
            ..Self::default()
        };
        let mut files = Vec::new();
        for file in project.records() {
            let Some((scope, source)) = members::source(project, scopes, file)? else {
                continue;
            };
            work.draw(1 + u64::from(file.tokens) * 3)?;
            files.push((file, scope, source));
            for ty in file
                .types
                .iter()
                .filter(|t| matches!(t.form, TypeForm::Record | TypeForm::Choice))
            {
                let Some(key) = members::key(file, scope, ty.item) else {
                    continue;
                };
                let item = RowRef {
                    file: file.file,
                    row: ty.item,
                };
                side.items.insert(item, key);
                let fields = side.fields.entry(key).or_default();
                fields.duplicate |= fields.item.is_some();
                fields.choice = ty.form == TypeForm::Choice;
                fields.item = Some(item);
                for name in ty.members.of(&file.members) {
                    fields.duplicate |= !fields.names.insert(name.name);
                    fields.written.extend(name.written.map(|w| (name.name, w)));
                }
            }
        }
        let written = Written::new(project, work)?;
        for (file, scope, source) in files {
            let reader = Reader {
                project,
                work,
                side: &side,
                written: &written,
                file,
            };
            let functions = reader.functions(scope, source)?;
            side.functions.extend(functions);
        }
        Ok(side)
    }
}
struct Reader<'a> {
    project: &'a Project,
    work: &'a Work,
    side: &'a Side,
    written: &'a Written<'a>,
    file: &'a FileRecord,
}
impl Reader<'_> {
    fn resolve(&self, file: &FileRecord, text: &str) -> Result<Option<Key>, Reason> {
        self.work.draw(1 + text.len() as u64)?;
        let text = text.trim_start_matches(['&', '*', ' ']);
        let text = text.strip_prefix("mut ").unwrap_or(text);
        let path: Option<Vec<_>> = text
            .split(['.', ':'])
            .filter(|s| !s.trim().is_empty())
            .map(|part| self.project.find(part.trim()))
            .collect();
        let Some(path) = path else { return Ok(None) };
        let Link::Certain(at) = self.written.resolve(file, &path)? else {
            return Ok(None);
        };
        Ok(self.side.items.get(&at).copied())
    }

    fn functions(
        &self,
        scope: u32,
        source: &crate::engine::facts::SourceFile,
    ) -> Result<BTreeMap<RowRef, Usage>, Reason> {
        let mut functions = BTreeMap::new();
        let file = self.file;
        let at = |row| RowRef {
            file: file.file,
            row,
        };
        for (row, f) in (0u32..).zip(&file.functions) {
            if f.flags.has(FunctionFlags::TEST) || f.flags.has(FunctionFlags::NO_BODY) {
                continue;
            }
            let owner = f.owner.and_then(|id| members::key(file, scope, id.row()));
            let label = if let Some(id) = owner {
                format!("{}.{}", self.project.name(id.2), self.project.name(f.name))
            } else {
                self.project.name(f.name).to_owned()
            };
            let place = Place::lines(&source.path, f.lines).named(&label);
            let mut u = Usage {
                place,
                used: BTreeMap::new(),
                unclear: BTreeSet::new(),
                weight: u64::from(f.counts.cyclomatic()),
                name: f.name,
                targets: HashMap::new(),
            };
            for param in f.parameters.of(&file.parameters) {
                let Some(name) = param.name else { continue };
                let id = match (param.kind, param.written) {
                    (ParameterKind::Receiver, _) => owner,
                    (_, Some(w)) => self.resolve(file, self.project.name(w))?,
                    (_, None) => None,
                };
                u.targets.insert(name, id);
            }
            if let Some(key) = owner {
                let me = match file.language {
                    SourceLanguage::Go => None,
                    SourceLanguage::Python | SourceLanguage::Rust => self.project.find("self"),
                    SourceLanguage::JavaScript
                    | SourceLanguage::TypeScript
                    | SourceLanguage::Script => self.project.find("this"),
                };
                if let Some(name) = me {
                    u.targets.insert(name, Some(key));
                }
            }
            functions.insert(at(row), u);
        }
        for field in &file.field_uses {
            let Some(u) = field
                .function
                .and_then(|id| functions.get_mut(&at(id.row())))
            else {
                continue;
            };
            self.link(u, field.receiver, field.field)?;
        }
        for mark in file
            .notes_of(NAME)
            .iter()
            .filter(|m| m.kind == super::VARIANT)
        {
            let Some(u) = functions.get_mut(&at(mark.line)) else {
                continue;
            };
            let Some((ty, name)) = mark
                .name
                .and_then(|n| self.project.name(n).split_once("::"))
            else {
                continue;
            };
            if let (Some(key), Some(id)) = (self.resolve(file, ty)?, self.project.find(name))
                && self.side.fields[&key].choice
                && self.side.fields[&key].names.contains(&id)
            {
                u.used.entry(key).or_default().insert(id);
            }
        }
        Ok(functions)
    }

    fn receiver(&self, u: &Usage, text: &str) -> Result<Option<Key>, Reason> {
        let mut chain = text.split('.').map(str::trim);
        let Some(first) = chain.next().and_then(|name| self.project.find(name)) else {
            return Ok(None);
        };
        let mut key = if let Some(known) = u.targets.get(&first) {
            *known
        } else {
            self.resolve(self.file, self.project.name(first))?
                .filter(|k| self.side.fields[k].choice)
        };
        for part in chain {
            let Some(fields) = key.and_then(|id| self.side.fields.get(&id)) else {
                return Ok(None);
            };
            let Some(w) = self
                .project
                .find(part)
                .and_then(|id| fields.written.get(&id))
            else {
                return Ok(None);
            };
            let Some(file) = fields.item.and_then(|i| self.project.record(i.file)) else {
                return Ok(None);
            };
            key = self.resolve(file, self.project.name(*w))?;
        }
        Ok(key)
    }
    fn link(&self, u: &mut Usage, receiver: NameId, name: NameId) -> Result<(), Reason> {
        let key = if let Some(id) = u.targets.get(&receiver) {
            *id
        } else {
            let id = self.receiver(u, self.project.name(receiver))?;
            u.targets.insert(receiver, id);
            id
        };
        if let Some(key) = key
            && self
                .side
                .fields
                .get(&key)
                .is_some_and(|s| !s.duplicate && s.names.contains(&name))
        {
            u.used.entry(key).or_default().insert(name);
        } else {
            u.unclear.insert((receiver, name));
        }
        Ok(())
    }
}
