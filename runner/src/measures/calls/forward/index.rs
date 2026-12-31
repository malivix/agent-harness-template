//! Explicit implementation lists and Go method sets.
use super::{
    Arc, FileRecord, HashMap, HashSet, NAME, NameId, Path, Project, Reason, RowRef, SourceLanguage,
    TypeForm, Work, syntax,
};
use crate::engine::facts::{Call, Function, FunctionFlags, ItemKind, ParameterKind, TypeDecl};

type Type = (SourceLanguage, NameId);
type Member = (Type, NameId);
type Concrete = (Arc<Path>, NameId);
type Methods = std::collections::BTreeSet<NameId>;

#[derive(Default)]
pub(super) struct Index {
    names: HashMap<Type, RowRef>,
    ambiguous: HashSet<Type>,
    explicit: HashMap<Type, HashSet<Concrete>>,
    required: HashMap<RowRef, Methods>,
    providers: HashMap<NameId, HashSet<Concrete>>,
    fields: HashMap<Member, Option<NameId>>,
    methods: HashMap<Member, Option<RowRef>>,
}

fn put<T: Copy + Eq>(map: &mut HashMap<Member, Option<T>>, key: Member, value: T) {
    let old = map.entry(key).or_insert(Some(value));
    if *old != Some(value) {
        *old = None;
    }
}

fn type_name(project: &Project, written: NameId) -> Option<NameId> {
    let text = project.name(written);
    let name = text
        .split(['<', '['])
        .next()?
        .trim()
        .trim_start_matches(['*', '&'])
        .trim();
    project.find(name.rsplit(['.', ':']).next()?.trim())
}

fn key(record: &FileRecord, row: u32) -> Type {
    (record.language, record.items[row as usize].name)
}
fn concrete(path: &Arc<Path>, record: &FileRecord, name: NameId) -> Concrete {
    if record.language == SourceLanguage::Go {
        (Arc::from(path.parent().unwrap_or(path)), name)
    } else {
        (Arc::clone(path), name)
    }
}

impl Index {
    fn local_fields(&mut self, record: &FileRecord) {
        let mut field = None;
        for note in record.notes_of(NAME) {
            if note.kind == syntax::FIELD {
                field = note.name;
            }
            if note.kind == syntax::TYPE
                && let (Some(name), Some(ty)) = (field.take(), note.name)
            {
                put(&mut self.fields, (key(record, note.line), name), ty);
            }
        }
    }

    pub(super) fn add(
        &mut self,
        project: &Project,
        path: &Arc<Path>,
        record: &FileRecord,
        work: &Work,
    ) -> Result<(), Reason> {
        work.draw(
            (record.items.len()
                + record.members.len()
                + record.bases.len()
                + record.functions.len()
                + record.notes.len()) as u64,
        )?;
        let mut contracts = HashSet::new();
        for ty in &record.types {
            let id = key(record, ty.item);
            let at = RowRef {
                file: record.file,
                row: ty.item,
            };
            if ty.form != TypeForm::Extension && self.names.insert(id, at).is_some() {
                self.ambiguous.insert(id);
            }
            if interface(project, record, ty) {
                contracts.insert(ty.item);
            } else if matches!(ty.form, TypeForm::Record | TypeForm::Extension)
                && record.language != SourceLanguage::Go
            {
                for name in ty
                    .bases
                    .of(&record.bases)
                    .iter()
                    .filter_map(|&base| type_name(project, base))
                {
                    self.explicit
                        .entry((record.language, name))
                        .or_default()
                        .insert(concrete(path, record, id.1));
                }
            }
            for field in ty.members.of(&record.members) {
                if let Some(field_type) = field.written.and_then(|n| type_name(project, n)) {
                    put(&mut self.fields, (id, field.name), field_type);
                }
            }
        }
        self.local_fields(record);
        for f in &record.functions {
            let Some(owner) = f.owner else { continue };
            let id = key(record, owner.row());
            if contracts.contains(&owner.row()) {
                self.required
                    .entry(RowRef {
                        file: record.file,
                        row: owner.row(),
                    })
                    .or_default()
                    .insert(f.name);
            } else if !f.flags.has(FunctionFlags::NO_BODY)
                && record.items[owner.index()].kind == ItemKind::Type
            {
                put(
                    &mut self.methods,
                    (id, f.name),
                    RowRef {
                        file: record.file,
                        row: f.item,
                    },
                );
                if record.language == SourceLanguage::Go {
                    self.providers
                        .entry(f.name)
                        .or_default()
                        .insert(concrete(path, record, id.1));
                }
            }
        }
        Ok(())
    }

    pub(super) fn count(
        &self,
        record: &FileRecord,
        ty: &TypeDecl,
        work: &Work,
    ) -> Result<Option<usize>, Reason> {
        let id = key(record, ty.item);
        if self.ambiguous.contains(&id) {
            return Ok(None);
        }
        if record.language != SourceLanguage::Go {
            return Ok(Some(self.explicit.get(&id).map_or(0, HashSet::len)));
        }
        if !ty.bases.of(&record.bases).is_empty() {
            return Ok(None);
        }
        let Some(methods) = self.required.get(&RowRef {
            file: record.file,
            row: ty.item,
        }) else {
            return Ok(None);
        };
        let mut sets = Vec::new();
        for method in methods {
            let Some(types) = self.providers.get(method) else {
                return Ok(Some(0));
            };
            sets.push(types);
        }
        let Some(first) = sets.iter().min_by_key(|s| s.len()) else {
            return Ok(None);
        };
        work.draw((sets.len() as u64).saturating_mul(1 + first.len() as u64))?;
        let count = first
            .iter()
            .filter(|concrete| sets.iter().all(|set| set.contains(*concrete)))
            .count();
        Ok(Some(count))
    }

    pub(super) fn method(
        &self,
        project: &Project,
        record: &FileRecord,
        f: &Function,
        call: &Call,
    ) -> Option<RowRef> {
        let path = call.callee.of(&record.callee_names);
        let [root, field, method] = path else {
            return None;
        };
        let receiver = matches!(project.name(*root), "self" | "this")
            || f.parameters
                .of(&record.parameters)
                .iter()
                .any(|p| p.kind == ParameterKind::Receiver && p.name == Some(*root));
        if !receiver {
            return None;
        }
        let owner = key(record, f.owner?.row());
        let target = (
            record.language,
            self.fields.get(&(owner, *field)).copied().flatten()?,
        );
        if self.ambiguous.contains(&owner) || self.ambiguous.contains(&target) {
            return None;
        }
        self.methods.get(&(target, *method)).copied().flatten()
    }
}

pub(super) fn interface(project: &Project, record: &FileRecord, ty: &TypeDecl) -> bool {
    ty.form == TypeForm::Interface
        || record.language == SourceLanguage::Python
            && ty.bases.of(&record.bases).iter().any(|&name| {
                project
                    .name(name)
                    .rsplit('.')
                    .next()
                    .is_some_and(|s| s.trim() == "ABC")
            })
}
