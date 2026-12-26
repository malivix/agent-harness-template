//! What a crate takes from its workspace
//! (<https://doc.rust-lang.org/cargo/reference/workspaces.html#the-package-table>).

use std::collections::{HashMap, HashSet};

use super::super::manifest::FROM_WORKSPACE;
use super::super::{Dependency, Formats, Manifest, ManifestKind};
use crate::engine::answer::{Gap, Reason};

/// Puts the values of the workspace where a manifest says `workspace = true`. Without that value
/// the row keeps no guess, and the manifest is a gap.
pub(super) fn inherit(formats: &mut Formats) {
    let mut shared = HashMap::new();
    for manifest in &mut formats.manifests {
        if let Some(own) = manifest.shared.take() {
            shared.insert(manifest.folder().to_owned(), Shared::new(*own));
        }
    }
    for manifest in &mut formats.manifests {
        let around = manifest.folder().ancestors();
        let around = around.into_iter().find_map(|folder| shared.get(folder));
        if !fill(manifest, around) {
            let gap = Gap::file(&manifest.path, Reason::PartUnread);
            formats.gaps.push(gap);
        }
    }
    for manifest in &mut formats.manifests {
        let own = shared.remove(manifest.folder());
        if manifest.kind == ManifestKind::Cargo {
            manifest.shared = own.map(|own| Box::new(own.manifest));
        }
    }
}

struct Shared {
    manifest: Manifest,
    /// The dependencies by their name in an import.
    needs: HashMap<String, Dependency>,
    patched: HashSet<String>,
}

impl Shared {
    fn new(manifest: Manifest) -> Self {
        let needs = manifest.imported();
        let needs = needs.map(|(name, need)| (name.to_owned(), need.clone()));
        Self {
            needs: needs.collect(),
            patched: manifest.patched.iter().cloned().collect(),
            manifest,
        }
    }
}

/// False when the workspace does not have a value.
fn fill(manifest: &mut Manifest, shared: Option<&Shared>) -> bool {
    let mut is_whole = true;
    let around = shared.map(|shared| &shared.manifest);
    let texts = [
        (
            &mut manifest.version,
            around.and_then(|own| own.version.as_ref()),
        ),
        (
            &mut manifest.licence,
            around.and_then(|own| own.licence.as_ref()),
        ),
    ];
    for (own, value) in texts {
        if own.as_deref() == Some(FROM_WORKSPACE) {
            *own = value.cloned();
            is_whole &= own.is_some();
        }
    }
    for (at, need) in (0_u32..).zip(&mut manifest.dependencies) {
        if need.wanted != FROM_WORKSPACE {
            continue;
        }
        let Some(value) = shared.and_then(|shared| shared.needs.get(&need.name)) else {
            is_whole = false;
            continue;
        };
        need.wanted.clone_from(&value.wanted);
        need.is_local = value.is_local;
        if need.name != value.name {
            let name = std::mem::replace(&mut need.name, value.name.clone());
            manifest.renamed.push((at, name));
        }
    }
    manifest.renamed.sort_unstable();
    if let Some(shared) = shared {
        for need in &mut manifest.dependencies {
            need.is_local |= shared.patched.contains(&need.name);
        }
    }
    is_whole
}
