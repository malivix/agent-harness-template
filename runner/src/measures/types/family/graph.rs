//! Direct class edges and longest paths. Parents must be resolved at the use site.
use super::super::{
    NAME,
    members::{self, Key},
};
use super::body;
use crate::engine::answer::{Place, Reason};
use crate::engine::facts::{
    FileRecord, FunctionFlags, Link, NameId, RowRef, SourceLanguage, TypeDecl, TypeForm, Visibility,
};
use crate::engine::{Project, Work, Written};
use crate::measures::shape::types::Scopes;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

pub(super) struct Method {
    pub place: Place,
    pub kind: Kind,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Concrete,
    Empty,
    Abstract,
    Unclear,
}

#[derive(Default)]
pub(super) struct Class {
    pub place: Place,
    pub parents: BTreeSet<usize>,
    pub children: Vec<usize>,
    pub depth: Option<u32>,
    pub methods: BTreeMap<NameId, Method>,
    pub open: bool,
    pub duplicate: bool,
}

#[derive(Default)]
pub(super) struct Family {
    pub classes: Vec<Class>,
    pub keys: BTreeMap<Key, usize>,
    items: HashMap<RowRef, usize>,
    pub missing: bool,
}

impl Family {
    pub(super) fn read<'a>(
        project: &'a Project,
        scopes: &Scopes<'a>,
        work: &Work,
    ) -> Result<Self, Reason> {
        let mut graph = Self::default();
        let written = Written::new(project, work)?;
        let mut files = Vec::new();
        for file in project
            .records()
            .iter()
            .filter(|f| body::supported(f.language))
        {
            let Some((scope, source)) = members::source(project, scopes, file)? else {
                continue;
            };
            work.draw(1 + u64::from(file.tokens) * 3)?;
            files.push(file);
            graph.missing |= !file.gaps.is_empty();
            for ty in file.types.iter().filter(|ty| ty.form == TypeForm::Record) {
                let Some(key) = members::key(file, scope, ty.item) else {
                    continue;
                };
                let item = &file.items[ty.item as usize];
                let i = *graph.keys.entry(key).or_insert_with(|| {
                    graph.classes.push(Class::default());
                    graph.classes.len() - 1
                });
                let class = &mut graph.classes[i];
                class.duplicate |= class.place.path.is_some();
                class.open |= class.duplicate || !file.gaps.is_empty();
                class.place = Place::lines(&source.path, item.lines).named(project.name(item.name));
                graph.items.insert(
                    RowRef {
                        file: file.file,
                        row: ty.item,
                    },
                    i,
                );
            }
        }
        for file in files {
            let marks: HashSet<_> = file
                .notes_of(NAME)
                .iter()
                .map(|n| (n.line, n.kind))
                .collect();
            graph.parents(project, &written, file, &marks)?;
            graph.methods(project, file, &marks);
        }
        graph.depths()?;
        Ok(graph)
    }

    pub(super) fn complete(&self) -> bool {
        !self.missing
            && self.classes.iter().all(|class| {
                class.depth.is_some() && class.methods.values().all(|m| m.kind != Kind::Unclear)
            })
    }

    fn parents(
        &mut self,
        project: &Project,
        written: &Written<'_>,
        file: &FileRecord,
        marks: &HashSet<(u32, u16)>,
    ) -> Result<(), Reason> {
        for ty in &file.types {
            let Some(i) = self.index(file, ty.item) else {
                continue;
            };
            for &name in bases(file, ty, marks) {
                let text = project.name(name);
                if text == "object" && file.language == SourceLanguage::Python {
                    continue;
                }
                let Some(&at) =
                    parent(project, written, file, text)?.and_then(|row| self.items.get(&row))
                else {
                    self.classes[i].open = true;
                    continue;
                };
                if self.classes[i].parents.insert(at) {
                    self.classes[at].children.push(i);
                }
            }
        }
        Ok(())
    }

    pub(super) fn index(&self, record: &FileRecord, row: u32) -> Option<usize> {
        self.items
            .get(&RowRef {
                file: record.file,
                row,
            })
            .copied()
    }

    fn methods(&mut self, project: &Project, file: &FileRecord, marks: &HashSet<(u32, u16)>) {
        for f in &file.functions {
            let Some(i) = f.owner.and_then(|owner| self.index(file, owner.row())) else {
                continue;
            };
            let class = &mut self.classes[i];
            let name = project.name(f.name);
            let private = if file.language == SourceLanguage::Python {
                super::private_python(name)
            } else {
                file.items[f.item as usize].visibility == Visibility::Private
            };
            if private
                || f.flags.has(FunctionFlags::TEST)
                || marks.contains(&(f.item, body::STATIC))
                || matches!(name, "constructor" | "__init__" | "__new__")
            {
                continue;
            }
            let kind = if f.flags.has(FunctionFlags::UNREAD_PART) {
                Kind::Unclear
            } else if marks.contains(&(f.item, body::ABSTRACT)) {
                Kind::Abstract
            } else if marks.contains(&(f.item, body::STUB)) {
                Kind::Empty
            } else {
                Kind::Concrete
            };
            let owner = class.place.name.as_deref().unwrap_or_default();
            let mut place = class.place.clone().named(&format!("{owner}.{name}"));
            place.lines = Some(f.lines);
            class
                .methods
                .entry(f.name)
                .and_modify(|m| m.kind = Kind::Unclear)
                .or_insert(Method { place, kind });
        }
    }

    /// The queue never admits a cycle or its descendants. An external
    /// parent also leaves the depth open all the way down its branch.
    fn depths(&mut self) -> Result<(), Reason> {
        let mut left: Vec<_> = self.classes.iter().map(|c| c.parents.len()).collect();
        let mut queue: VecDeque<_> = (0..left.len()).filter(|&i| left[i] == 0).collect();
        while let Some(i) = queue.pop_front() {
            let class = &self.classes[i];
            let mut depth = (!class.open).then_some(0);
            for &parent in &class.parents {
                let Some((so_far, d)) = depth.zip(self.classes[parent].depth) else {
                    depth = None;
                    break;
                };
                depth = Some(so_far.max(d.checked_add(1).ok_or(Reason::TooLarge)?));
            }
            self.classes[i].depth = depth;
            for &j in &self.classes[i].children {
                left[j] -= 1;
                if left[j] == 0 {
                    queue.push_back(j);
                }
            }
        }
        Ok(())
    }
}

fn bases<'a>(file: &'a FileRecord, ty: &TypeDecl, marks: &HashSet<(u32, u16)>) -> &'a [NameId] {
    let names = ty.bases.of(&file.bases);
    if file.language == SourceLanguage::Python {
        names
    } else if marks.contains(&(ty.item, body::EXTENDS)) {
        names.get(..1).unwrap_or_default()
    } else {
        &[]
    }
}

fn parent(
    project: &Project,
    written: &Written<'_>,
    file: &FileRecord,
    text: &str,
) -> Result<Option<RowRef>, Reason> {
    let name = text.split(['[', '<']).next().unwrap_or_default();
    let path: Option<Vec<_>> = name
        .split('.')
        .map(|part| project.find(part.trim()))
        .collect();
    let Some(path) = path else { return Ok(None) };
    Ok(if let Link::Certain(at) = written.resolve(file, &path)? {
        Some(at)
    } else {
        None
    })
}
