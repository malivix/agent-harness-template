//! Which module of a merge base is a module of the head.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::side::Side;
use crate::engine::answer::{BaseValue, PairKind, Value};
use crate::engine::facts::{ChangeStatus, SourceLanguage, SourceSet};

/// The modules of the head beside those of one merge base.
pub(super) struct Twins {
    /// The module of the base for each one of the head.
    of: Vec<Option<u32>>,
    /// Those that have another path now.
    moved: HashMap<u32, Arc<Path>>,
}

impl Twins {
    pub(super) fn new(head: &Side<'_>, base: &Side<'_>, set: &SourceSet) -> Self {
        let old: HashMap<&Path, u32> = base
            .modules()
            .filter_map(|module| Some((base.path(module)?, module)))
            .collect();
        let renames = renames(set);
        let mut twins = Self {
            of: vec![None; head.count() as usize],
            moved: HashMap::new(),
        };
        for module in head.modules() {
            let path = head.path(module);
            let same = path.and_then(|path| old.get(path));
            let before = path.and_then(|path| renames.get(path));
            let twin = same.or_else(|| old.get(before?.as_path()));
            if let (None, Some(_), Some(before)) = (same, twin, before) {
                twins.moved.insert(module, Arc::from(before.as_path()));
            }
            if let Some(slot) = twins.of.get_mut(module as usize) {
                *slot = twin.copied();
            }
        }
        twins
    }

    /// The module at the base.
    pub(super) fn of(&self, module: u32) -> Option<u32> {
        self.of.get(module as usize).copied().flatten()
    }

    /// The value of a module at the base.
    pub(super) fn value(&self, module: u32, value: impl Fn(u32) -> Value) -> BaseValue {
        match (self.of(module), self.moved.get(&module)) {
            (None, _) => BaseValue::Absent,
            (Some(twin), None) => BaseValue::same(value(twin)),
            (Some(twin), Some(path)) => BaseValue::Known {
                value: value(twin),
                pair: PairKind::Guessed,
                path: Some(Arc::clone(path)),
            },
        }
    }
}

/// The old path of each file that Git calls renamed, and in Go of each folder that a renamed file left.
pub(in crate::measures) fn renames(set: &SourceSet) -> HashMap<PathBuf, PathBuf> {
    let mut all = HashMap::new();
    for file in &set.change.files {
        let Some(old) = file.old_path.as_ref() else {
            continue;
        };
        if file.status != ChangeStatus::Renamed {
            continue;
        }
        if SourceLanguage::of(&file.path) == Some(SourceLanguage::Go) {
            let folder = |path: &Path| path.parent().unwrap_or(Path::new("")).to_path_buf();
            all.entry(folder(&file.path)).or_insert_with(|| folder(old));
        } else {
            all.insert(file.path.to_path_buf(), old.to_path_buf());
        }
    }
    all
}

/// The modules with a changed file.
pub(super) fn touched(head: &Side<'_>, set: &SourceSet) -> HashSet<u32> {
    let changed: HashSet<&Path> = set.change.files.iter().map(|file| &*file.path).collect();
    let records = head.records();
    let own = records.filter(|record| {
        let file = set.file(record.file);
        file.is_some_and(|file| changed.contains(&*file.path) && file.class.may_get_finding())
    });
    own.filter_map(|record| head.module(record.file)).collect()
}
