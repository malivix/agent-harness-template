//! In a source-only sample a manifest may be missing. Require an explicit chain of
//! module declarations from one root to both files before trusting a crate import.
use super::{HashMap, Link, NameId, Project, Reason, RowRef, Work};
use crate::engine::facts::{
    CallForm, FileId, ImportForm, NameFlags, NameUse, SourceLanguage, Visibility,
};

type Imported = Option<(NameId, NameId)>;
#[derive(Default)]
pub(in crate::measures::calls) struct Modules {
    // Ambiguous ownership (for example a shared module of a library and program) stays open.
    pub(in crate::measures::calls) owners: HashMap<FileId, Option<(FileId, String)>>,
    imports: HashMap<(FileId, NameId), Imported>,
}

impl Modules {
    pub(in crate::measures::calls) fn build(
        project: &Project,
        work: &Work,
    ) -> Result<Self, Reason> {
        let mut files = HashMap::new();
        let mut stack = Vec::new();
        let mut index = Self::default();
        for record in project
            .records()
            .iter()
            .filter(|r| r.language == SourceLanguage::Rust)
        {
            let path = &project
                .sources()
                .file(record.file)
                .ok_or(Reason::PartUnread)?
                .path;
            files.insert(path.as_ref(), record.file);
            if let Some(parent) = path.parent()
                && matches!(
                    path.file_name().and_then(|n| n.to_str()),
                    Some("lib.rs" | "main.rs")
                )
            {
                stack.push((
                    record.file,
                    record.file,
                    parent.to_path_buf(),
                    String::from("crate"),
                ));
            }
            work.draw(1 + record.import_names.len() as u64)?;
            for import in record.imports.iter().filter(|i| i.owner.is_none()) {
                for name in import.names.of(&record.import_names) {
                    index
                        .imports
                        .entry((record.file, name.here))
                        .and_modify(|v| *v = None)
                        .or_insert(Some((import.path, name.name)));
                }
            }
        }
        while let Some((root, id, folder, module)) = stack.pop() {
            work.draw(1 + module.len() as u64)?;
            let record = project.record(id).ok_or(Reason::PartUnread)?;
            let slot = index.owners.entry(id);
            if let std::collections::hash_map::Entry::Occupied(mut entry) = slot {
                if entry.get().is_none() {
                    continue;
                }
                entry.insert(None);
            } else {
                slot.or_insert_with(|| Some((root, module.clone())));
            }
            for import in &record.imports {
                if import.form != ImportForm::Module
                    || import.owner.is_some()
                    || import.file.is_some()
                {
                    continue;
                }
                let name = project.name(import.path);
                let child = folder.join(name);
                let direct = files.get(child.with_extension("rs").as_path());
                let nested = files.get(child.join("mod.rs").as_path());
                if let (Some(&next), None) | (None, Some(&next)) = (direct, nested) {
                    stack.push((root, next, child, format!("{module}::{name}")));
                }
            }
        }
        Ok(index)
    }
    fn matches(&self, project: &Project, at: RowRef, first: RowRef, name: NameId) -> Option<bool> {
        let (root, _) = self.owners.get(&at.file)?.as_ref()?;
        let (other, path) = self.owners.get(&first.file)?.as_ref()?;
        let (module, original) = self.imports.get(&(at.file, name))?.as_ref()?;
        let item = project.record(first.file)?.items.get(first.row as usize)?;
        Some(
            root == other
                && project.name(*module) == path
                && item.name == *original
                && item.owner.is_none()
                && item.visibility != Visibility::Private,
        )
    }
}

pub(super) fn resolve(
    project: &Project,
    at: RowRef,
    index: &mut Option<Modules>,
    work: &Work,
) -> Result<Link, Reason> {
    let link = project.links(work)?.target(at);
    let Link::Doubtful { first, count: 1 } = link else {
        return Ok(link);
    };
    let record = project.record(at.file).ok_or(Reason::PartUnread)?;
    let call = &record.calls[at.row as usize];
    let [name] = call.callee.of(&record.callee_names) else {
        return Ok(link);
    };
    if record.language != SourceLanguage::Rust
        || call.form != CallForm::Whole
        || !project.settings().packages.is_empty()
        || NameUse::find(&record.name_uses, call.function, *name)
            .is_some_and(|u| u.flags().has(NameFlags::MADE_HERE))
    {
        return Ok(link);
    }
    if index.is_none() {
        *index = Some(Modules::build(project, work)?);
    }
    if index
        .as_ref()
        .and_then(|m| m.matches(project, at, first, *name))
        == Some(true)
    {
        Ok(Link::Certain(first))
    } else {
        Ok(link)
    }
}
