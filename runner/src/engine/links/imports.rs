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

use super::super::answer::Reason;
use super::super::facts::{FileId, Import, NameId, SourceLanguage};
use super::super::project::workers::in_runs;
use super::super::{Project, ProjectSettings, Work};
use super::{ImportEdge, ImportGraph, LoadedImport, OutsideImport, UnresolvedImport};
use bound_names::BoundNames;
pub(crate) use packages::Family;
use packages::Packages;
use places::Places;
pub(crate) use standard::STANDARD;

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
    /// To something of the project or of the language, and nobody can say to what.
    Inside,
    /// To nothing that is certain. It can be a package.
    Nothing,
}

/// What a name at the start of a path means.
enum Target<T> {
    /// Something of the project.
    Ours(T),
    /// A package or the standard library.
    Outside,
    /// Something of the project or of the language, and nobody can say what.
    Inside,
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
                    add(&mut found, record.file, (row, import), (target, files));
                }
                for load in &record.loads {
                    part.draw(1)?;
                    let to = match load.path {
                        Some(path) => match python.load(record.file, project.name(path), part)? {
                            python::Loaded::File(to) => Some(to),
                            python::Loaded::Unclear => None,
                            python::Loaded::Nothing => continue,
                        },
                        None => None,
                    };
                    found.loaded.push(LoadedImport {
                        from: record.file,
                        line: load.line,
                        path: load.path,
                        to,
                    });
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
        graph.loaded.append(&mut run.loaded);
    }
    // Records come in the order of their files and imports in the order of their rows, so this
    // finds sorted lists. It holds the promise also for a record that was built another way.
    graph.edges.sort_unstable();
    graph.outside.sort_unstable();
    graph.loaded.sort_unstable();
    Ok(graph)
}

/// Puts one import into exactly one of the three lists.
fn add(
    graph: &mut ImportGraph,
    from: FileId,
    (row, import): (u32, &Import),
    (found, files): (Found, &mut Vec<FileId>),
) {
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
        Found::Files | Found::Inside | Found::Nothing => {
            graph.unresolved.push(UnresolvedImport {
                from,
                import: row,
                is_inside: found == Found::Inside,
            });
        }
    }
}

#[cfg(test)]
mod tests;
