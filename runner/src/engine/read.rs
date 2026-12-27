//! The first pass: all files, on all sides, through the same workers.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex, PoisonError};

use super::answer::{Gap, Reason};
use super::facts::{
    FactGroup, FactSet, FileId, FileRecord, KeptFunction, NameId, Pair, SideSet, SourceLanguage,
    SourceSet, Tokens, Tree,
};
use super::project::file_reader::{ReadFile, Shared, WorkerResult, read_files};
use super::project::new_numbers::{change_kept_names, change_names};
use super::project::pairs::Pairing;
use super::project::sample::{Sample, SampleLimit};
use super::project::workers::on_threads;
use super::{
    Budget, ByteSource, Fuel, Limits, NameTable, Project, ProjectParts, ProjectSettings, ReadPlan,
    Reading, Unread, WorkCounts, tokens, tree,
};

/// The steps that the two readers of one file took.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Steps {
    pub(super) lexer: u64,
    pub(super) tree: u64,
}

/// A file above this size gets its memory at once, and gives it back at once.
pub(super) const LARGE_BYTES: usize = 1 << 20;

/// Turns the bytes of a file into tokens and a tree. Tests give their own.
pub(super) type Parse = fn(SourceLanguage, &[u8], &mut Tokens, &mut Tree) -> Result<Steps, Reason>;

/// Reads every file of `set` that has a language, as `plan` says.
///
/// A file that cannot be read is a gap and no error. The result does not depend on
/// `limits.threads`.
///
/// # Errors
///
/// [`Reason::TooLarge`] when the names of the project do not fit, or [`Reason::Unreadable`] when a
/// worker was lost while it put the result together.
pub fn read(
    set: &Arc<SourceSet>,
    bytes: &dyn ByteSource,
    plan: ReadPlan<'_>,
    limits: &Limits,
) -> Result<Reading, Reason> {
    read_with(set, bytes, plan, limits, parse)
}

pub(super) fn parse(
    language: SourceLanguage,
    text: &[u8],
    into: &mut Tokens,
    nodes: &mut Tree,
) -> Result<Steps, Reason> {
    let is_large = text.len() > LARGE_BYTES;
    if is_large {
        // A list that grows is copied, and for a moment both copies are there. Memory that nobody
        // writes to costs nothing.
        into.reserve(text.len().min(Limits::FILE_TOKENS) + 1);
    }
    let mut lexer = Fuel::for_text(text.len());
    tokens(language, text, &mut lexer, into)?;
    if is_large {
        nodes.reserve(into.len());
    }
    let mut reader = Fuel::for_tree(into.len());
    tree(language, text, into, &mut reader, nodes)?;
    Ok(Steps {
        lexer: lexer.spent(),
        tree: reader.spent(),
    })
}

/// As [`read`], with other readers.
pub(super) fn read_with(
    set: &Arc<SourceSet>,
    bytes: &dyn ByteSource,
    plan: ReadPlan<'_>,
    limits: &Limits,
    parse: Parse,
) -> Result<Reading, Reason> {
    let bases = wanted_bases(set, plan.needs, limits);
    let count = *bases.as_ref().unwrap_or(&0);
    let queue = queue(set, count);
    let shared = Shared {
        set,
        bytes,
        units: plan.units,
        limits,
        parse,
        budget: Budget::new(limits.memory),
        changed: changed_files(set, plan.needs),
        next: AtomicUsize::new(0),
        sample_limit: SampleLimit::new(),
        queue,
    };
    let workers = on_threads(limits.threads, &|| read_files(&shared)).results;
    let gaps = gaps(&shared, &workers);
    let read = AllFiles::join(workers, &shared)?;
    let mut sides = Sides {
        set,
        settings: plan.settings.into_iter(),
        limits,
        read: &read,
    };
    let head = sides.project(SideSet::HEAD, Vec::new());
    let bases = bases.map(|own| sides.bases(own));
    Ok(Reading {
        sources: Arc::clone(set),
        head,
        bases,
        gaps,
        counts: read.counts,
    })
}

/// How many merge bases are read, or why none is.
fn wanted_bases(set: &SourceSet, needs: FactSet, limits: &Limits) -> Result<usize, Reason> {
    if !needs.has(FactGroup::Base) {
        return Err(Reason::UndeclaredFact);
    }
    let count = set.change.bases.as_ref().map_err(|&reason| reason)?.len();
    if count == 0 {
        return Err(Reason::NoMergeBase);
    }
    // A `SideSet` has room for four.
    if count > limits.bases || SideSet::base(count - 1) == SideSet::default() {
        return Err(Reason::TooManyBases);
    }
    Ok(count)
}

/// The files of the head and of the first `bases` merge bases, the largest first.
fn queue(set: &SourceSet, bases: usize) -> Vec<FileId> {
    let wanted = (0..bases)
        .map(SideSet::base)
        .fold(SideSet::HEAD, SideSet::with);
    let files = set.numbered();
    let files = files.filter(|(_, file)| file.language.is_some() && file.side.has(wanted));
    let mut files: Vec<_> = files.map(|(id, file)| (Reverse(file.size), id)).collect();
    files.sort_unstable();
    files.into_iter().map(|(_, id)| id).collect()
}

/// Which files the change touches, when a due row needs their functions for flow.
fn changed_files(set: &SourceSet, needs: FactSet) -> Option<Vec<bool>> {
    if !needs.has_any(&[FactGroup::Flow, FactGroup::DefUse]) {
        return None;
    }
    let count = set.change.bases.as_ref().map_or(0, Vec::len);
    let files = set.files.iter();
    if count == 0 {
        // Every file would stand on one side only. Then the list of the change decides.
        let listed: HashSet<_> = set.change.files.iter().map(|file| &file.path).collect();
        return Some(files.map(|file| listed.contains(&file.path)).collect());
    }
    let sides: Vec<SideSet> = (0..count)
        .map(SideSet::base)
        .chain([SideSet::HEAD])
        .collect();
    let is_everywhere = |own: SideSet| sides.iter().all(|&side| own.has(side));
    Some(files.map(|file| !is_everywhere(file.side)).collect())
}

/// The files that no worker brought back. One whose worker was lost is among them.
fn gaps(shared: &Shared<'_>, workers: &[WorkerResult]) -> Unread {
    let mut found: Vec<Option<Reason>> = vec![Some(Reason::Unreadable); shared.set.files.len()];
    for worker in workers {
        for read in &worker.files {
            found[read.record.file.index()] = None;
        }
        for &(id, reason) in &worker.gaps {
            found[id.index()] = Some(reason);
        }
    }
    let mut files: Vec<(FileId, Gap)> = shared
        .queue
        .iter()
        .filter_map(|&id| {
            let reason = found[id.index()]?;
            Some((id, Gap::file(&shared.set.file(id)?.path, reason)))
        })
        .collect();
    files.sort_unstable_by_key(|(id, _)| *id);
    Unread {
        files,
        list: Vec::new(),
    }
}

/// All files that were read, with names in the numbers of one table.
struct AllFiles {
    names: Arc<NameTable>,
    /// By the number of the file.
    records: Vec<Option<Arc<FileRecord>>>,
    /// Sorted by row.
    kept: Vec<Arc<KeptFunction>>,
    /// What is too long to be kept.
    unkept: Vec<(FileId, Vec<Gap>)>,
    counts: WorkCounts,
}

/// For each worker and each number in its table: the number in the table of all.
type NewNumbers = Vec<Vec<Option<NameId>>>;

impl AllFiles {
    /// Joins what the workers found, in the order of the files.
    fn join(workers: Vec<WorkerResult>, shared: &Shared<'_>) -> Result<Self, Reason> {
        let mut joining = Joining {
            old: Vec::new(),
            new: Vec::new(),
            names: NameTable::default(),
        };
        let mut counts = WorkCounts::default();
        let mut files: Vec<(usize, ReadFile)> = Vec::new();
        let mut samples = Vec::new();
        for (worker, result) in workers.into_iter().enumerate() {
            counts.add(&result.counts);
            joining.new.push(vec![None; result.names.len() as usize]);
            joining.old.push(result.names);
            files.extend(result.files.into_iter().map(|read| (worker, read)));
            samples.push(result.sample);
        }
        files.sort_unstable_by_key(|(_, read)| read.record.file);
        for (worker, read) in &files {
            for &name in &read.names {
                joining.number(*worker, name)?;
            }
        }
        let kept = joining.kept(&mut files, samples, shared)?;
        change_records(&mut files, &joining.new, shared.limits.threads)?;
        counts.name_steps += joining.names.steps();
        let mut records: Vec<Option<Arc<FileRecord>>> = vec![None; shared.set.files.len()];
        let mut unkept = Vec::new();
        for (_, read) in files {
            let id = read.record.file;
            if !read.unkept.is_empty() {
                unkept.push((id, read.unkept));
            }
            records[id.index()] = Some(Arc::new(read.record));
        }
        Ok(Self {
            names: Arc::new(joining.names),
            records,
            kept,
            unkept,
            counts,
        })
    }
}

/// The tables of the workers and the one of all.
struct Joining {
    old: Vec<NameTable>,
    new: NewNumbers,
    names: NameTable,
}

impl Joining {
    fn number(&mut self, worker: usize, name: NameId) -> Result<NameId, Reason> {
        if let Some(known) = self.new[worker][name.index()] {
            return Ok(known);
        }
        let number = self.names.add(self.old[worker].name(name))?;
        self.new[worker][name.index()] = Some(number);
        Ok(number)
    }

    /// The functions of changed files and the sample, sorted by row.
    fn kept(
        &mut self,
        files: &mut [(usize, ReadFile)],
        samples: Vec<Sample>,
        shared: &Shared<'_>,
    ) -> Result<Vec<Arc<KeptFunction>>, Reason> {
        let mut kept: Vec<(usize, KeptFunction)> = Vec::new();
        for (worker, read) in files {
            kept.extend(read.kept.drain(..).map(|own| (*worker, own)));
        }
        let mut best = Sample::new(shared.limits.sample);
        let mut worker_of = HashMap::new();
        for (worker, sample) in samples.into_iter().enumerate() {
            for candidate in sample.into_best() {
                worker_of.insert(candidate.row, worker);
                best.add(candidate, &shared.sample_limit);
            }
        }
        // Only this part is sorted while the others come behind it.
        let changed = kept.len();
        for candidate in best.into_best() {
            if let Some(mut function) = candidate.function {
                function.in_sample = true;
                kept.push((worker_of[&candidate.row], function));
            } else if let Ok(place) =
                kept[..changed].binary_search_by_key(&candidate.row, |(_, own)| own.row)
            {
                kept[place].1.in_sample = true;
            }
        }
        kept.sort_unstable_by_key(|(_, own)| own.row);
        let mut all = Vec::with_capacity(kept.len());
        for (worker, mut own) in kept {
            let mut failed = None;
            change_kept_names(&mut own, |name| {
                self.number(worker, name).unwrap_or_else(|reason| {
                    failed = Some(reason);
                    name
                })
            });
            if let Some(reason) = failed {
                return Err(reason);
            }
            all.push(Arc::new(own));
        }
        Ok(all)
    }
}

/// Puts the new numbers into all records.
fn change_records(
    files: &mut [(usize, ReadFile)],
    new: &NewNumbers,
    threads: usize,
) -> Result<(), Reason> {
    let queue = Mutex::new(files.iter_mut());
    let work = || {
        let next = || queue.lock().unwrap_or_else(PoisonError::into_inner).next();
        while let Some((worker, read)) = next() {
            let new = &new[*worker];
            // Every name of a record is in its list, so each has a number.
            change_names(&mut read.record, |name| new[name.index()].unwrap_or(name));
            read.record.name_uses.sort_unstable();
            read.record.text_uses.sort_unstable();
        }
    };
    if on_threads(threads, &work).is_broken {
        return Err(Reason::Unreadable);
    }
    Ok(())
}

/// Puts the projects together.
struct Sides<'a> {
    set: &'a Arc<SourceSet>,
    /// Those of the head and then of each base, so the projects are made in this order.
    settings: std::vec::IntoIter<ProjectSettings>,
    limits: &'a Limits,
    read: &'a AllFiles,
}

impl Sides<'_> {
    fn bases(&mut self, count: usize) -> Vec<Project> {
        let records: Vec<_> = self.read.records.iter().map(Option::as_deref).collect();
        let mut pairing = Pairing::new(self.set, &records);
        let bases = (0..count).map(|position| {
            let side = SideSet::base(position);
            self.project(side, pairing.of(side))
        });
        bases.collect()
    }

    fn project(&mut self, side: SideSet, pairs: Vec<Pair>) -> Project {
        let stands_here = |id: FileId| self.set.file(id).is_some_and(|file| file.side.has(side));
        let records = self.read.records.iter().flatten();
        let records = records.filter(|record| stands_here(record.file));
        let kept = self
            .read
            .kept
            .iter()
            .filter(|own| stands_here(own.row.file));
        let unkept = self.read.unkept.iter().filter(|(id, _)| stands_here(*id));
        let parts = ProjectParts {
            sources: Arc::clone(self.set),
            records: records.cloned().collect(),
            names: Arc::clone(&self.read.names),
            kept: kept.cloned().collect(),
            pairs,
            settings: self.settings.next().unwrap_or_default(),
        };
        let unkept = unkept.flat_map(|(_, gaps)| gaps.iter().cloned());
        Project::new(parts, self.limits.steps_per_token)
            .without(unkept.collect())
            .on(self.limits.threads)
    }
}
