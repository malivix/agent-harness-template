//! Bind aliases to qualified names within this file.
use super::{
    FileRecord, HashMap, HashSet, NameId, Project, Reason, SourceLanguage, Work, separator,
};
use crate::engine::facts::{ImportForm, ImportKind, NameFlags, NameUse, RowId};

#[derive(Default)]
pub(super) struct Imports<'a> {
    aliases: HashMap<&'a str, Option<String>>,
    pub known: HashSet<String>,
    pub stars: Vec<&'a str>,
    hidden: HashMap<NameId, u32>,
}
impl<'a> Imports<'a> {
    fn put(&mut self, local: &'a str, path: String) {
        self.known.insert(path.clone());
        self.aliases
            .entry(local)
            .and_modify(|previous| {
                if previous.as_deref() != Some(&path) {
                    *previous = None;
                }
            })
            .or_insert(Some(path));
    }
    pub(super) fn read(
        project: &'a Project,
        record: &FileRecord,
        work: &Work,
    ) -> Result<Self, Reason> {
        let mut result = Self::default();
        let sep = separator(record.language);
        work.draw((record.imports.len() + record.import_names.len() + record.items.len()) as u64)?;
        for item in &record.items {
            if item.owner.is_none() && !item.is_local {
                result.hidden.insert(item.name, item.lines.first);
            }
        }
        for import in &record.imports {
            if import.kind == ImportKind::TestOnly || import.form != ImportForm::Path {
                continue;
            }
            let path = project.name(import.path);
            if path.is_empty() {
                continue;
            }
            let names = import.names.of(&record.import_names);
            if names.is_empty() {
                let name = path.rsplit(['/', ':']).next().unwrap_or(path);
                if record.language == SourceLanguage::Python && import.here.is_none() {
                    let root = path.split('.').next().unwrap_or(path);
                    result.put(root, root.to_owned());
                    result.known.insert(path.to_owned());
                } else {
                    result.put(
                        import.here.map_or(name, |n| project.name(n)),
                        path.to_owned(),
                    );
                }
            }
            for n in names {
                let name = project.name(n.name);
                let local = project.name(n.here);
                work.draw(path.len() as u64)?;
                if local == "." || local == "*" {
                    result.stars.push(path);
                } else if record.language == SourceLanguage::Go
                    || matches!(name, "*" | "import" | "=" | "default" | "self")
                {
                    result.put(local, path.to_owned());
                } else {
                    result.put(local, format!("{path}{sep}{name}"));
                }
            }
        }
        Ok(result)
    }
    pub(super) fn expand(&self, text: &str, sep: &str) -> Result<String, Reason> {
        let root = text.split(sep).next().unwrap_or(text);
        match self.aliases.get(root) {
            Some(Some(path)) => Ok(format!("{path}{}", &text[root.len()..])),
            Some(None) => Err(Reason::UnclearLink),
            None => Ok(text.to_owned()),
        }
    }
    pub(super) fn local_type(&self, name: NameId, line: u32) -> bool {
        self.hidden
            .get(&name)
            .is_some_and(|declared| *declared <= line)
    }

    pub(super) fn shadowed(&self, record: &FileRecord, scope: Option<RowId>, name: NameId) -> bool {
        self.hidden.contains_key(&name)
            || scope.is_some()
                && NameUse::find(&record.name_uses, scope, name)
                    .is_some_and(|n| n.flags().has(NameFlags::MADE_HERE))
    }
}
