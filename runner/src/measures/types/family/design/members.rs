//! Local declarations, distinct parameter types and names that a child can use.
use super::super::super::{NAME, members};
use super::super::{body, graph::Family};
use crate::engine::answer::Reason;
use crate::engine::facts::{
    FileRecord, FunctionFlags, MemberKind, NameId, ParameterKind, SourceLanguage, Visibility,
};
use crate::engine::{Project, Work};
use std::collections::{BTreeSet, HashSet};

#[derive(Default)]
pub(super) struct Names {
    pub own: BTreeSet<NameId>,
    pub available: BTreeSet<NameId>,
    pub hidden: u64,
    pub protected: u64,
    pub ambiguous: bool,
}
impl Names {
    fn add(&mut self, name: NameId, visibility: Visibility) {
        self.ambiguous |= !self.own.insert(name);
        self.hidden += u64::from(visibility != Visibility::Public);
        self.protected += u64::from(visibility == Visibility::Package);
        if visibility != Visibility::Private {
            self.available.insert(name);
        }
    }
    pub(super) fn count(&self) -> u64 {
        self.own.len() as u64
    }
}

#[derive(Default)]
pub(super) struct Declarations {
    pub methods: Names,
    pub fields: Names,
    pub abstract_names: BTreeSet<NameId>,
    pub parameters: BTreeSet<NameId>,
    pub occurrences: u64,
    pub untyped: bool,
}

fn private_python(name: &str) -> bool {
    name.starts_with("__") && !name.ends_with("__")
}

struct File<'a> {
    project: &'a Project,
    record: &'a FileRecord,
    graph: &'a Family,
    marks: HashSet<(u32, u16, Option<NameId>)>,
}
impl File<'_> {
    fn index(&self, at: u32) -> Option<usize> {
        self.graph.index(self.record, at)
    }
    fn fields(&self, into: &mut [Declarations]) {
        for ty in &self.record.types {
            let Some(i) = self.index(ty.item) else {
                continue;
            };
            for field in ty
                .members
                .of(&self.record.members)
                .iter()
                .filter(|f| f.kind == MemberKind::Field)
            {
                let marked = |kind| self.marks.contains(&(ty.item, kind, Some(field.name)));
                let hidden = marked(members::PRIVATE) || marked(members::PROTECTED);
                let private = if self.record.language == SourceLanguage::Python {
                    private_python(self.project.name(field.name))
                } else {
                    marked(members::PRIVATE)
                };
                let access = if private {
                    Visibility::Private
                } else if hidden {
                    Visibility::Package
                } else {
                    Visibility::Public
                };
                into[i].fields.add(field.name, access);
            }
        }
    }

    fn methods(&self, into: &mut [Declarations]) {
        for f in &self.record.functions {
            let Some(i) = f.owner.and_then(|owner| self.index(owner.row())) else {
                continue;
            };
            let name = self.project.name(f.name);
            if f.flags.has(FunctionFlags::TEST)
                || self.marks.contains(&(f.item, body::STATIC, None))
                || matches!(name, "__init__" | "__new__" | "constructor")
            {
                continue;
            }
            let own = &mut into[i];
            let visibility = self.record.items[f.item as usize].visibility;
            let access = if self.record.language == SourceLanguage::Python
                && visibility == Visibility::Private
                && !private_python(name)
            {
                Visibility::Package
            } else {
                visibility
            };
            own.methods.add(f.name, access);
            if self.marks.contains(&(f.item, body::ABSTRACT, None)) {
                own.abstract_names.insert(f.name);
            }
            let mut types = BTreeSet::new();
            for param in f
                .parameters
                .of(&self.record.parameters)
                .iter()
                .filter(|p| p.kind != ParameterKind::Receiver)
            {
                own.untyped |= param.written.is_none();
                types.extend(param.written);
            }
            own.occurrences += types.len() as u64;
            own.parameters.extend(types);
        }
    }
}

pub(super) fn read(
    project: &Project,
    graph: &Family,
    work: &Work,
) -> Result<Vec<Declarations>, Reason> {
    let mut result: Vec<_> = (0..graph.classes.len())
        .map(|_| Declarations::default())
        .collect();
    for record in project
        .records()
        .iter()
        .filter(|f| body::supported(f.language))
    {
        work.draw(1 + u64::from(record.tokens) * 2)?;
        let marks = record
            .notes_of(NAME)
            .iter()
            .map(|n| (n.line, n.kind, n.name))
            .collect();
        let file = File {
            project,
            record,
            graph,
            marks,
        };
        file.fields(&mut result);
        file.methods(&mut result);
    }
    Ok(result)
}
