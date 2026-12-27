//! The `Allowed` type.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::super::changed::is_changed;
use super::super::{Answers, MeasureId, View};
use crate::config::architecture::Architecture;
use crate::engine::answer::{Gap, Reason};
use crate::engine::facts::{FileId, SourceLanguage};
use crate::formats::ManifestKind;
use crate::git;

const FILE: &str = "harness/architecture.toml";

/// The changed Rust files whose crate may hold unsafe code, by the settings at each merge base: a
/// change cannot allow its own.
pub(super) struct Allowed(BTreeSet<FileId>);

impl Allowed {
    /// Without settings nobody said which crates may, and the row is unknown for Rust.
    pub(super) fn of(view: &View<'_>, row: MeasureId, out: &mut Answers<'_>) -> Self {
        let set = view.sources();
        let files = set
            .numbered()
            .filter(|(_, file)| file.language == Some(SourceLanguage::Rust) && is_changed(file));
        let files: Vec<_> = files.collect();
        let mut all = Self(BTreeSet::new());
        if files.is_empty() || !out.is_due(row) {
            return all;
        }
        let both = unsafe_names(view).and_then(|names| Ok((names, crates(view)?)));
        let (names, crates) = match both {
            Ok(both) => both,
            Err(reason) => {
                let all_files = files.iter().map(|(id, _)| *id).collect();
                out.unknown(row, Gap::whole(reason));
                return Self(all_files);
            }
        };
        for (id, file) in files {
            let mut folders = file.path.ancestors().skip(1);
            let name = folders.find_map(|folder| crates.get(folder));
            if name.is_some_and(|name| names.contains(*name)) {
                all.0.insert(id);
            }
        }
        all
    }

    pub(super) fn has(&self, file: FileId) -> bool {
        self.0.contains(&file)
    }
}

/// The crates that every merge base marks with `unsafe = true`.
fn unsafe_names(view: &View<'_>) -> Result<BTreeSet<String>, Reason> {
    let set = view.sources();
    let mut names: Option<BTreeSet<String>> = None;
    for base in set.change.bases.as_ref().map_err(|reason| *reason)? {
        let text = git::show(&set.root, base, FILE).map_err(|_error| Reason::Unreadable)?;
        let text = text.ok_or(Reason::NothingDeclared)?;
        let rules = Architecture::from_toml(&text).map_err(|_error| Reason::UnknownForm)?;
        let rows = rules.crates.into_iter().filter(|row| row.unsafe_code);
        let own: BTreeSet<String> = rows.map(|row| row.name).collect();
        names = Some(match names {
            None => own,
            Some(all) => all.intersection(&own).cloned().collect(),
        });
    }
    names.ok_or(Reason::NoMergeBase)
}

/// The name of the crate in each folder. A name that a merge base knows counts more than a new one,
/// so a crate cannot take the name of another one. A manifest that nobody can read gives no name, and
/// it still ends the crate around it.
fn crates<'a>(view: &View<'a>) -> Result<BTreeMap<&'a Path, &'a str>, Reason> {
    let mut all = BTreeMap::new();
    for formats in std::iter::once(view.formats()?).chain(view.base_formats()?) {
        let damaged = formats.gaps.iter().map(|gap| &*gap.path);
        let damaged = damaged.filter(|path| path.ends_with("Cargo.toml"));
        all.extend(damaged.filter_map(|path| Some((path.parent()?, ""))));
        let own = formats.manifests.iter();
        let own = own.filter(|own| own.kind == ManifestKind::Cargo);
        all.extend(own.filter_map(|own| Some((own.folder(), own.name.as_deref()?))));
    }
    Ok(all)
}
