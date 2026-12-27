//! Whether the change took something away that an unclear import may lead to.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use super::behind::{Behind, Shift};
use super::known::OTHERS;
use crate::engine::answer::Reason;
use crate::engine::facts::SourceSet;
use crate::formats::{FormatKind, Formats};
use crate::measures::meaning::{Meaning, is_same_at};

/// What each manifest and each lock names, by its path at the head.
type Named<'a> = BTreeMap<&'a Path, BTreeSet<&'a str>>;

/// What an import that was unclear before the change and after it can mean now and could not mean
/// then. With nothing in here such an import is no news.
pub(super) struct Steady<'a> {
    /// The change touched what gives names a meaning, and the names there do not tell how.
    is_open: bool,
    meaning: Meaning<'a>,
}

impl<'a> Steady<'a> {
    pub(super) fn new(
        head: &'a Formats,
        (base, at): (&'a Formats, usize),
        moved: &'a HashMap<PathBuf, PathBuf>,
        (set, meaning): (&'a SourceSet, Meaning<'a>),
        behind: &mut Behind<'_, 'a>,
    ) -> Result<Self, Reason> {
        let now_of: HashMap<&Path, &Path> = moved
            .iter()
            .map(|(now, old)| (old.as_path(), now.as_path()))
            .collect();
        let old = named(base, &|path| now_of.get(path).copied().unwrap_or(path));
        let now = named(head, &|path| path);
        // A name that is still there means what it meant. One that is gone may have been the
        // package of the import, and a new list may stand between a file and the old one.
        let has_all = old.len() == now.len()
            && old
                .iter()
                .all(|(path, names)| now.get(path).is_some_and(|own| own.is_superset(names)));
        let is_other = |path: &Path| {
            let name = path.file_name().and_then(|name| name.to_str());
            OTHERS.iter().any(|(other, _)| name == Some(other))
        };
        let gaps = head.gaps.iter().chain(&base.gaps).map(|gap| &*gap.path);
        let damaged: BTreeSet<&Path> = gaps
            .filter(|path| {
                let kind = FormatKind::of(path);
                matches!(kind, Some(FormatKind::Manifest | FormatKind::Lock))
            })
            .collect();
        let mut changed = set.files.iter().filter(|file| !is_same_at(file, at));
        let is_touched = changed.any(|file| is_other(&file.path) || damaged.contains(&*file.path));
        let mut is_open = !has_all || is_touched || !meaning.keeps_paths();
        if !is_open {
            // Such a list can point to one that is another now.
            let others = set.files.iter().map(|file| &*file.path);
            let others: BTreeSet<&Path> = others.filter(|path| is_other(path)).collect();
            for path in damaged.union(&others) {
                is_open |= behind.shift(path, at)? == Shift::Other;
            }
        }
        Ok(Self { is_open, meaning })
    }

    /// True when the change cannot have given `import` another meaning.
    pub(super) fn keeps(&self, import: &str) -> bool {
        !self.is_open && !self.meaning.has_lost(import)
    }

    /// True when the change cannot have given any import another meaning.
    pub(super) fn keeps_all(&self) -> bool {
        !self.is_open && self.meaning.gone().is_empty()
    }
}

fn named<'a>(formats: &'a Formats, path_of: &dyn Fn(&'a Path) -> &'a Path) -> Named<'a> {
    let mut all = Named::new();
    for own in &formats.manifests {
        let shared = own.shared.iter().flat_map(|shared| &shared.dependencies);
        let needs = own.dependencies.iter().chain(&own.indirect).chain(shared);
        let renamed = own.renamed.iter().map(|(_, name)| name.as_str());
        let names = needs.map(|need| need.name.as_str());
        let names = names.chain(renamed).chain(own.name.as_deref());
        all.entry(path_of(&own.path)).or_default().extend(names);
    }
    for lock in &formats.locks {
        let names = lock.packages.iter().map(|own| own.name.as_str());
        all.entry(path_of(&lock.path)).or_default().extend(names);
    }
    all
}
