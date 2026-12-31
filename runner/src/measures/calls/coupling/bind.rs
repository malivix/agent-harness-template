//! Associate local import spellings with project files, preserving ambiguity.
use super::{FileId, FileRecord, HashMap, Project, Reason, SourceLanguage, Work};
use crate::engine::facts::{ImportForm, ImportKind, NameId};
use crate::measures::calls::meaning::modules::Modules;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Target {
    pub file: FileId,
    pub item: Option<NameId>,
}
#[derive(Default)]
pub(super) struct Bindings<'a> {
    pub names: HashMap<&'a str, Option<Target>>,
}

#[derive(Default)]
pub(super) struct Imports {
    unresolved: std::collections::HashSet<(FileId, u32)>,
    declared: HashMap<(FileId, String), FileId>,
    roots: HashMap<FileId, FileId>,
}
// Both Python and Rust can import a module as a name in its parent.
fn module_name(project: &Project, file: FileId) -> Option<&str> {
    let path = &project.sources().file(file)?.path;
    match path.file_stem()?.to_str()? {
        "__init__" | "mod" => path.parent()?.file_name()?.to_str(),
        stem => Some(stem),
    }
}
impl Imports {
    pub(super) fn new(project: &Project, work: &Work) -> Result<Self, Reason> {
        let mut state = Self::default();
        for edge in &project.imports(work)?.unresolved {
            if edge.is_inside {
                state.unresolved.insert((edge.from, edge.import));
            }
        }
        if project.settings().packages.is_empty()
            && project
                .records()
                .iter()
                .any(|r| r.language == SourceLanguage::Rust)
        {
            let modules = Modules::build(project, work)?;
            for record in project.records() {
                let file = record.file;
                if let Some(Some((root, path))) = modules.owners.get(&file).cloned() {
                    state.roots.insert(file, root);
                    state.declared.insert((root, path), file);
                }
            }
        }
        Ok(state)
    }
    pub(super) fn bind<'a>(
        &self,
        project: &'a Project,
        record: &FileRecord,
        work: &Work,
    ) -> Result<Bindings<'a>, Reason> {
        let mut result = Bindings::default();
        let mut local = HashMap::<u32, Option<FileId>>::new();
        let edges = project.imports(work)?.of(record.file);
        work.draw((record.imports.len() + record.import_names.len() + edges.len()) as u64)?;
        for edge in edges {
            local
                .entry(edge.import)
                .and_modify(|previous| {
                    if *previous != Some(edge.to) {
                        *previous = None;
                    }
                })
                .or_insert(Some(edge.to));
        }
        for (row, import) in (0u32..).zip(&record.imports) {
            if import.kind == ImportKind::TestOnly || import.form != ImportForm::Path {
                continue;
            }
            let path = project.name(import.path);
            let mut to = local.get(&row).copied();
            if to.is_none()
                && let Some(&root) = self.roots.get(&record.file)
            {
                to = self
                    .declared
                    .get(&(root, path.to_owned()))
                    .copied()
                    .map(Some);
            }
            if to.is_none() && !self.unresolved.contains(&(record.file, row)) && import.level == 0 {
                continue;
            }
            let mut add = |name: &'a str, file: Option<FileId>, item| {
                let binding = file.map(|file| Target { file, item });
                result
                    .names
                    .entry(name)
                    .and_modify(|v| *v = v.filter(|old| Some(*old) == binding))
                    .or_insert(binding);
            };
            let names = import.names.of(&record.import_names);
            if names.is_empty() {
                let default = path.rsplit(['/', ':', '.']).next().unwrap_or(path);
                add(
                    import.here.map_or(default, |id| project.name(id)),
                    to.flatten(),
                    None,
                );
            }
            for n in names {
                let original = project.name(n.name);
                let child = self
                    .roots
                    .get(&record.file)
                    .and_then(|root| self.declared.get(&(*root, format!("{path}::{original}"))))
                    .copied();
                let file = child.or(to.flatten());
                let module = child.is_some()
                    || original == "*"
                    || record.language == SourceLanguage::Go
                    || matches!(
                        record.language,
                        SourceLanguage::Python | SourceLanguage::Rust
                    ) && file.and_then(|id| module_name(project, id)) == Some(original)
                        && path.rsplit(['.', ':']).next() != Some(original);
                add(project.name(n.here), file, (!module).then_some(n.name));
            }
        }
        Ok(result)
    }
}
