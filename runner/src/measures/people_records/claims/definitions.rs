//! Only declarations at comparable paths can settle a removal claim.
use crate::engine::Project;
use crate::engine::answer::{Place, Reason};
use crate::engine::facts::{ChangeStatus, SideSet};
use crate::measures::View;
use std::collections::{HashMap, HashSet};
use std::path::Path;

#[derive(Default)]
pub(super) struct Definitions<'a> {
    names: HashMap<(&'a Path, &'a str), Option<Place>>,
    complete: HashSet<&'a Path>,
}

impl<'a> Definitions<'a> {
    pub(super) fn read(
        view: &View<'a>,
        project: &'a Project,
        side: SideSet,
    ) -> Result<Self, Reason> {
        let mut found = Self::default();
        view.work().draw(view.sources().files.len() as u64)?;
        if !view.all_files_available() {
            return Ok(found);
        }
        for record in project.records() {
            view.work().draw(1 + record.functions.len() as u64)?;
            let Some(file) = view.sources().file(record.file) else {
                continue;
            };
            if !file.side.has(side)
                || !file.class.may_get_finding()
                || file.hidden
                || !record.gaps.is_empty()
            {
                continue;
            }
            let path: &Path = &file.path;
            found.complete.insert(path);
            for function in &record.functions {
                let name = project.name(function.name);
                let place = Place::lines(&file.path, function.lines).named(name);
                found
                    .names
                    .entry((path, name))
                    .and_modify(|saved| *saved = None)
                    .or_insert(Some(place));
            }
        }
        if side == SideSet::HEAD {
            found.changed_paths(view)?;
        }
        Ok(found)
    }

    fn changed_paths(&mut self, view: &View<'a>) -> Result<(), Reason> {
        // Change lists renames against the first base only. A path deleted
        // there could be a rename against another equally good base.
        let single_base = view.bases()?.len() == 1;
        for changed in &view.change()?.files {
            view.work().draw(1)?;
            match changed.status {
                ChangeStatus::Deleted if single_base => {
                    self.complete.insert(&changed.path);
                }
                ChangeStatus::Deleted | ChangeStatus::Renamed | ChangeStatus::TypeChanged => {
                    self.complete.remove(changed.path.as_ref());
                    if let Some(old) = &changed.old_path {
                        self.complete.remove(old.as_ref());
                    }
                }
                ChangeStatus::Added | ChangeStatus::Modified | ChangeStatus::Copied => (),
            }
        }
        Ok(())
    }

    pub(super) fn removed(&self, bases: &[Self], path: &Path, name: &str) -> Option<(Place, bool)> {
        let key = (path, name);
        if !self.complete.contains(path)
            || !bases.iter().all(|base| {
                base.complete.contains(path) && base.names.get(&key).is_some_and(Option::is_some)
            })
        {
            return None;
        }
        match self.names.get(&key) {
            Some(Some(place)) => Some((place.clone(), false)),
            Some(None) => None,
            None => Some((Place::project(), true)),
        }
    }
}
