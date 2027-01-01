//! A directed graph of resolved type uses. Keep repeated call sites and
//! individual fields as separate counts even when the edge already exists.
use super::super::members::{Key, key};
use super::annotations;
use crate::engine::answer::{Place, Reason};
use crate::engine::facts::{FileRecord, FunctionFlags, Link, ParameterKind, RowRef, TypeForm};
use crate::engine::{CallLinks, NameUses, Project, Work, Written};
use crate::measures::shape::types::Scopes;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Node {
    pub place: Place,
    pub package: Option<Arc<Path>>,
    pub outgoing: BTreeSet<Key>,
    pub typed: BTreeSet<Key>,
    pub neighbors: BTreeSet<Key>,
    pub sites: u64,
    pub fields: u64,
    pub unclear: bool,
    pub calls_open: bool,
    pub fields_gap: Option<Reason>,
    pub signature_gap: Option<Reason>,
}

#[derive(Default)]
pub(super) struct Side {
    pub nodes: BTreeMap<Key, Node>,
    pub packages: BTreeSet<Arc<Path>>,
    by_item: BTreeMap<RowRef, Key>,
    pub missing: bool,
}

struct Reader<'a> {
    project: &'a Project,
    uses: &'a NameUses,
    calls: &'a CallLinks,
    written: Written<'a>,
    work: &'a Work,
}

impl Side {
    pub(super) fn read<'a>(
        project: &'a Project,
        scopes: &Scopes<'a>,
        work: &Work,
    ) -> Result<Self, Reason> {
        let reader = Reader {
            project,
            uses: project.uses(work)?,
            calls: project.links(work)?,
            written: Written::new(project, work)?,
            work,
        };
        let mut side = Self::default();
        let unresolved: HashSet<_> = project
            .imports(work)?
            .unresolved
            .iter()
            .map(|u| u.from)
            .collect();
        let mut files = Vec::new();
        for record in project.records() {
            let Some((scope, file)) = super::super::members::source(project, scopes, record)?
            else {
                continue;
            };
            work.draw(1 + u64::from(record.tokens) * 3)?;
            files.push(record);
            let dir = file
                .path
                .parent()
                .filter(|d| !d.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            let package = Arc::<Path>::from(dir);
            side.packages.insert(Arc::clone(&package));
            let unclear = !record.gaps.is_empty() || unresolved.contains(&record.file);
            side.missing |= unclear;
            for ty in record
                .types
                .iter()
                .filter(|t| t.form != TypeForm::Extension)
            {
                let Some(id) = key(record, scope, ty.item) else {
                    continue;
                };
                let item = &record.items[ty.item as usize];
                let node = side.nodes.entry(id).or_default();
                node.unclear |= unclear || node.place.path.is_some();
                node.package = Some(Arc::clone(&package));
                node.place = Place::lines(&file.path, item.lines).named(project.name(item.name));
                side.by_item.insert(
                    RowRef {
                        file: record.file,
                        row: ty.item,
                    },
                    id,
                );
            }
        }
        let mut functions = BTreeMap::new();
        for record in &files {
            reader.functions(record, &mut side, &mut functions)?;
            reader.fields(record, &mut side)?;
        }
        side.connect(&functions, reader.uses, work)?;
        Ok(side)
    }
    fn connect(
        &mut self,
        functions: &BTreeMap<RowRef, Key>,
        uses: &NameUses,
        work: &Work,
    ) -> Result<(), Reason> {
        for (&item, &to) in &self.by_item {
            let Some((certain, _)) = uses.direct_users(item) else {
                continue;
            };
            work.draw(certain.len() as u64)?;
            for from in certain
                .iter()
                .filter_map(|f| functions.get(f))
                .filter(|&&id| id != to)
            {
                if let Some(node) = self.nodes.get_mut(from) {
                    node.outgoing.insert(to);
                }
            }
        }
        let mut reverse = Vec::new();
        for (&from, node) in &mut self.nodes {
            work.draw(1 + node.outgoing.len() as u64)?;
            node.neighbors.clone_from(&node.outgoing);
            reverse.extend(node.outgoing.iter().map(|&to| (to, from)));
        }
        for (to, from) in reverse {
            if let Some(node) = self.nodes.get_mut(&to) {
                node.neighbors.insert(from);
            }
        }
        Ok(())
    }
}

impl Reader<'_> {
    fn owner(&self, items: &BTreeMap<RowRef, Key>, at: RowRef) -> Option<Key> {
        let ty = if let Link::Certain(real) = self.uses.extended(at) {
            real
        } else {
            at
        };
        items.get(&ty).copied()
    }

    fn fields(&self, record: &FileRecord, side: &mut Side) -> Result<(), Reason> {
        for ty in &record.types {
            let at = RowRef {
                file: record.file,
                row: ty.item,
            };
            let Some(&id) = side.by_item.get(&at) else {
                continue;
            };
            let Some(node) = side.nodes.get_mut(&id) else {
                continue;
            };
            let source = annotations::Source {
                project: self.project,
                file: record,
                writer: &self.written,
                items: &side.by_item,
                work: self.work,
            };
            for &base in ty.bases.of(&record.bases) {
                source.add(id, node, base, None)?;
            }
            for member in ty.members.of(&record.members) {
                if let Some(text) = member.written {
                    source.add(id, node, text, Some(member.kind))?;
                }
            }
        }
        Ok(())
    }

    fn functions(
        &self,
        record: &FileRecord,
        side: &mut Side,
        functions: &mut BTreeMap<RowRef, Key>,
    ) -> Result<(), Reason> {
        let file = record.file;
        for (row, f) in (0u32..).zip(&record.functions) {
            let Some(owner) = f.owner else { continue };
            if f.flags.has(FunctionFlags::TEST) {
                continue;
            }
            let Some(id) = self.owner(
                &side.by_item,
                RowRef {
                    file,
                    row: owner.row(),
                },
            ) else {
                continue;
            };
            let Some(node) = side.nodes.get_mut(&id) else {
                continue;
            };
            let at = RowRef { file, row };
            node.unclear |= !record.gaps.is_empty();
            functions.insert(at, id);
            let source = annotations::Source {
                project: self.project,
                file: record,
                writer: &self.written,
                items: &side.by_item,
                work: self.work,
            };
            let params = f
                .parameters
                .of(&record.parameters)
                .iter()
                .filter(|p| p.kind != ParameterKind::Receiver)
                .filter_map(|p| p.written);
            for text in params.chain(f.result) {
                source.add(id, node, text, None)?;
            }
            for &site in self.calls.calls_of(at) {
                let target = self.calls.target(RowRef { file, row: site });
                self.call(&side.by_item, id, node, target);
            }
        }
        Ok(())
    }

    fn call(&self, items: &BTreeMap<RowRef, Key>, id: Key, node: &mut Node, target: Link) {
        match target {
            Link::Certain(at) => {
                let parent = self.project.item(at).and_then(|item| item.owner);
                let owner = items.get(&at).copied().or_else(|| {
                    self.owner(
                        items,
                        RowRef {
                            file: at.file,
                            row: parent?.row(),
                        },
                    )
                });
                if owner != Some(id) {
                    node.sites += 1;
                    node.outgoing.extend(owner);
                }
            }
            Link::Outside(_) => node.sites += 1,
            Link::Local | Link::Missing | Link::Doubtful { .. } => node.calls_open = true,
        }
    }
}
