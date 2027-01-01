//! Look up a written type path using the same scope and imports as a call.
use super::items::{lookup::Lookup, meaning::Meaning, place::Place};
use crate::engine::answer::Reason;
use crate::engine::facts::{FileRecord, ItemKind, Link, NameId};
use crate::engine::{Project, Work};

pub(crate) struct Written<'a>(Lookup<'a>);

impl<'a> Written<'a> {
    pub(crate) fn new(project: &'a Project, work: &'a Work) -> Result<Self, Reason> {
        let uses = project.uses(work)?;
        Ok(Self(Lookup {
            project,
            items: uses.items(),
            declarations: uses.all_declarations(),
            graph: project.imports(work)?,
            tables: uses.tables(),
            work,
        }))
    }

    /// A declaration must be unique at the use site, even when a spelling
    /// occurs just once in the entire project.
    pub(crate) fn resolve(&self, file: &FileRecord, path: &[NameId]) -> Result<Link, Reason> {
        let Some((&name, tail)) = path.split_first() else {
            return Ok(Link::Missing);
        };
        let mut found = Meaning::default();
        self.0.plain(&Place::top(file), name, path, &mut found)?;
        for &part in tail {
            if found.outside.is_some() {
                break;
            }
            if let (Some(module), [], false) =
                (found.module, found.items.as_slice(), found.is_doubtful)
            {
                self.0.in_module(Ok(module), part, &mut found)?;
            } else if let Some(at) = found.certain().filter(|&at| {
                self.0
                    .item(at)
                    .is_some_and(|it| it.kind == ItemKind::Module)
            }) {
                self.0.in_module(Err(at), part, &mut found)?;
            } else {
                return Ok(Link::Missing);
            }
        }
        if let Some(at) = found.certain()
            && !self.0.is_unread(at)
            && self.0.item(at).is_some_and(|it| it.kind == ItemKind::Type)
        {
            return Ok(Link::Certain(at));
        }
        if let Some(package) = found.outside
            && found.items.is_empty()
            && !found.is_doubtful
        {
            return Ok(Link::Outside(package));
        }
        Ok(Link::Missing)
    }
}
