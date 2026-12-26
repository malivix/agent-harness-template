//! Imports of Go.

use super::super::super::Work;
use super::super::super::answer::Reason;
use super::super::super::facts::{FileId, FileRecord, Import};
use super::packages::{Family, Named};
use super::standard::STANDARD;
use super::{EDGE_STEPS, Found, Tables};

/// Puts the files of the imported package into `files`.
///
/// An import path is the path of a module and then a folder in it, and the longest module that fits
/// wins (<https://go.dev/ref/mod#resolve-pkg-mod>). A package is all files of one folder, so an
/// import has an edge to each of them. Files for another system are among them, because the build
/// tags of the run are not known.
///
/// A copy of an outside package in `vendor/` is still an outside package.
pub(super) fn find(
    tables: &Tables<'_>,
    record: &FileRecord,
    import: &Import,
    files: &mut Vec<FileId>,
    work: &Work,
) -> Result<Found, Reason> {
    let path = tables.project.name(import.path);
    work.draw(1 + path.len() as u64 / 8)?;
    let (packages, places) = (&tables.packages, &tables.places);
    let folder = places.folder_of(record.file);
    let first = path.split('/').next().unwrap_or(path);
    // "./x" is allowed only outside of modules, and "/x" never.
    if matches!(first, "" | "." | "..") {
        return Ok(Found::Nothing);
    }
    for (name, rest) in prefixes(path) {
        let module = packages.named(Family::Go, name, folder);
        if module != Named::No {
            let module = module.only();
            let root = module.and_then(|module| packages.folder(module));
            let below = root.and_then(|root| places.walk(root, rest));
            // A folder with an own `go.mod` is not in the module around it.
            let own = below.filter(|&below| packages.around(Family::Go, below) == module);
            let spots = own.map_or(&[][..], |own| places.go_files(own));
            work.draw(EDGE_STEPS.saturating_mul(spots.len() as u64))?;
            if spots.is_empty() || !spots.iter().all(|spot| spot.is_sure) {
                return Ok(Found::Nothing);
            }
            files.extend(spots.iter().map(|spot| spot.file));
            return Ok(Found::Files);
        }
        if packages
            .needs(places, Family::Go, (folder, false), name)
            .is_some()
        {
            return Ok(Found::Outside(import.path));
        }
    }
    // "Module paths without a dot in the first part are reserved for the standard library" and for
    // modules that are never downloaded. With a dot it is a module that no manifest has.
    let is_outside =
        STANDARD.go.contains(first) || (first.contains('.') && !packages.has_gaps(Family::Go));
    Ok(if is_outside {
        Found::Outside(import.path)
    } else {
        Found::Nothing
    })
}

/// The path and all that it starts with, the longest first, each with what follows.
fn prefixes(path: &str) -> impl Iterator<Item = (&str, &str)> {
    let ends = path.rmatch_indices('/').map(|(end, _)| end);
    std::iter::once((path, "")).chain(ends.map(|end| (&path[..end], &path[end + 1..])))
}
