//! Joins many small tables to few.
//!
//! There is no lock. Two runs that join the same tables write the same bytes under the same name.
//! What a run deletes stands in a table that it has read back. Two runs can still each delete what
//! the other relied on. Then rows are missing and are computed again; none can be wrong.

use std::path::{Path, PathBuf};

use super::folder::{context_folder, disk};
use super::publish::{holds, pieces, table as publish};
use super::table::{self, Head, Read};
use super::{Context, Kind, StoreFault, StoreFolder, StoredRows, StoredTable, generation};

/// The kinds whose tables can be joined. A list from outside names its tables, so they stay.
const KINDS: [Kind; 2] = [Kind::Commits, Kind::CommitLines];
/// So many small tables stay as they are.
const MOST: usize = 8;
/// Below this a table is small. It is half of what a joined table can have, so a joined one is
/// large, except the last, and is not joined again at the end of each run.
const SMALL: u64 = 4 << 20;
/// The most bytes that are joined at once. The rest waits for the next run.
const AT_ONCE: u64 = 64 << 20;

/// Joins the small tables of each context that has more than eight.
pub(super) fn merge(folder: &StoreFolder) -> Result<(), StoreFault> {
    for kind in KINDS {
        let generation = generation::newest(folder, kind)?;
        let Some(at) = folder.find(&[&kind.folder(), &generation])? else {
            continue;
        };
        for entry in disk::list(&at)?.into_iter().filter(|entry| entry.is_folder) {
            let small = small_tables(&at.join(&entry.name))?;
            if small.len() > MOST {
                join(folder, kind, &generation, &small)?;
            }
        }
    }
    Ok(())
}

/// The small tables of a context, smallest first, up to [`AT_ONCE`].
fn small_tables(context: &Path) -> Result<Vec<PathBuf>, StoreFault> {
    let mut found = Vec::new();
    for name in table::names(context)? {
        let path = context.join(name);
        // One that is gone was joined by another run.
        if let Ok(Some((size, _))) = disk::state(&path)
            && size < SMALL
        {
            found.push((size, path));
        }
    }
    found.sort_unstable();
    let mut left = AT_ONCE;
    let fitting = found.into_iter().map_while(|(size, path)| {
        left = left.checked_sub(size)?;
        Some(path)
    });
    Ok(fitting.collect())
}

/// The context of tables, the tables, and where each one stands.
type Sound<'a> = (Context, Vec<StoredTable>, Vec<&'a PathBuf>);

fn join(
    folder: &StoreFolder,
    kind: Kind,
    generation: &str,
    small: &[PathBuf],
) -> Result<(), StoreFault> {
    let Some((context, tables, joined)) = sound(kind, small) else {
        return Ok(());
    };
    let rows = StoredRows::new(kind, context, generation.to_owned(), tables);
    if rows.clashes() > 0 {
        generation::start_new(folder, kind)?;
        return Err(StoreFault::Clash(rows.clashes()));
    }
    let all: Vec<_> = rows.iter().collect();
    let pieces = pieces(&all);
    if pieces.len() >= joined.len() {
        return Ok(());
    }
    let head = Head::new(kind, &context);
    let inner = context_folder(&context);
    let name = kind.folder();
    let place = [name.as_str(), generation, &inner];
    let mut written = Vec::with_capacity(pieces.len());
    for piece in pieces {
        let bytes = table::build(&head, piece);
        let path = folder.path().join(place.join("/"));
        let path = path.join(publish(folder, &place, &bytes)?);
        // Nothing is deleted before its rows were read in their new place.
        if !holds(&path, &bytes) || table::check(bytes).is_err() {
            return Err(StoreFault::Damaged(path.display().to_string()));
        }
        written.push(path);
    }
    for path in joined.into_iter().filter(|path| !written.contains(path)) {
        // One that stays has the same rows once more.
        drop(disk::remove(path));
    }
    Ok(())
}

/// The tables that belong to the folder in which they stand.
fn sound(kind: Kind, paths: &[PathBuf]) -> Option<Sound<'_>> {
    let inner = paths.first()?.parent()?.file_name()?.to_str()?;
    let (mut context, mut tables, mut joined) = (None, Vec::new(), Vec::new());
    for (path, read) in paths.iter().zip(table::read_all(paths)) {
        // The reader has removed a torn one. The next run names what stays.
        let Read::Sound(head, table) = read else {
            continue;
        };
        let own = *context.get_or_insert(head.context);
        if head == Head::new(kind, &own) && context_folder(&own) == inner {
            tables.push(table);
            joined.push(path);
        } else if tables.is_empty() {
            context = None;
        }
    }
    Some((context?, tables, joined))
}
