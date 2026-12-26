//! Finds the file behind each import.
//!
//! Each language has its own rules, and they all search the same tables: which files stand where
//! ([`Places`]), what the manifests say ([`Packages`]), and which names a file binds
//! ([`BoundNames`]). The tables take one pass over the project, and an import then costs a few
//! lookups for each part of its path.
//!
//! A doubt is never settled by a guess. An import with two possible files, or with a file that
//! may belong to another side, is unresolved.

mod bound_names;
mod go;
mod packages;
mod places;
mod python;
mod rust;
mod rust_crates;
mod rust_module;
mod rust_scopes;
mod script;
mod script_files;
mod standard;

use std::path::Path;
use std::sync::Arc;

use super::super::answer::{Gap, LineRange, Reason};
use super::super::facts::{FileId, FileRecord, Import, NameId, SourceLanguage};
use super::super::project::workers::in_runs;
use super::super::{Project, ProjectSettings, Work};
use super::{ImportEdge, ImportGraph, OutsideImport};
use bound_names::BoundNames;
use packages::Packages;
use places::Places;

/// Steps for one edge. An edge takes 20 bytes, so with 40 steps for each token of the project the
/// list stays below 50 bytes for each token, even when many files import a package of many files.
const EDGE_STEPS: u64 = 16;

/// Where an import leads. The files stand in the list that the caller gave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Found {
    /// To files of the project.
    Files,
    /// To a package, or to the standard library. The path starts with its name.
    Outside(NameId),
    /// To nothing that is certain.
    Nothing,
}

/// What a name at the start of a path means.
enum Target<T> {
    /// Something of the project.
    Ours(T),
    /// A package or the standard library.
    Outside,
    /// Nothing, or more than one thing.
    Nothing,
}

/// What all languages search.
struct Tables<'a> {
    project: &'a Project,
    places: Places<'a>,
    packages: Packages<'a>,
    names: BoundNames<'a>,
}

/// Resolves all imports of `project`.
///
/// # Errors
///
/// [`Reason::WorkLimit`] or [`Reason::Deadline`].
pub fn imports(
    project: &Project,
    settings: &ProjectSettings,
    work: &Work,
) -> Result<ImportGraph, Reason> {
    let places = Places::new(project);
    let packages = Packages::new(settings, &places);
    let tables = Tables {
        project,
        places,
        packages,
        names: BoundNames::new(project, work)?,
    };
    let rust = rust::Rust::new(&tables, settings);
    let python = python::Python::new(&tables, settings);
    let script = script::Script::new(&tables, settings);
    let records = project.records();
    let runs = in_runs(
        (project.threads(), records.len()),
        work,
        Vec::new,
        |run, files, part| {
            let mut found = ImportGraph::default();
            for record in &records[run] {
                for (row, import) in (0_u32..).zip(&record.imports) {
                    part.draw(1 + u64::from(import.names.len()))?;
                    files.clear();
                    let target = match record.language {
                        SourceLanguage::Rust => rust.find(record, (row, import), files, part)?,
                        SourceLanguage::Python => python.find(record, import, files, part)?,
                        SourceLanguage::TypeScript
                        | SourceLanguage::Script
                        | SourceLanguage::JavaScript => script.find(record, import, files, part)?,
                        SourceLanguage::Go => go::find(&tables, record, import, files, part)?,
                    };
                    let place = (project, &**record);
                    add(&mut found, place, (row, import), (target, files));
                }
            }
            Ok(found)
        },
    )?;
    let mut graph = ImportGraph::default();
    for mut run in runs {
        graph.edges.append(&mut run.edges);
        graph.outside.append(&mut run.outside);
        graph.unresolved.append(&mut run.unresolved);
    }
    // Records come in the order of their files and imports in the order of their rows, so this
    // finds sorted lists. It holds the promise also for a record that was built another way.
    graph.edges.sort_unstable();
    graph.outside.sort_unstable();
    Ok(graph)
}

/// Puts one import into exactly one of the three lists.
fn add(
    graph: &mut ImportGraph,
    (project, record): (&Project, &FileRecord),
    (row, import): (u32, &Import),
    (found, files): (Found, &mut Vec<FileId>),
) {
    let from = record.file;
    match found {
        Found::Files if !files.is_empty() => {
            files.sort_unstable();
            files.dedup();
            graph.edges.extend(files.iter().map(|&to| ImportEdge {
                from,
                import: row,
                to,
                kind: import.kind,
                hands_on: import.hands_on,
            }));
        }
        Found::Outside(path) => graph.outside.push(OutsideImport {
            from,
            import: row,
            path,
        }),
        Found::Files | Found::Nothing => {
            let file = project.sources().file(from);
            graph.unresolved.push(Gap {
                path: file.map_or_else(|| Arc::from(Path::new("")), |file| Arc::clone(&file.path)),
                lines: Some(LineRange::one(import.line)),
                reason: Reason::UnclearLink,
            });
        }
    }
}

#[cfg(test)]
mod tests;
