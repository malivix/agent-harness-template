//! What one worker does: it takes files from the queue and turns each into a record.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::super::answer::{Gap, Reason};
use super::super::facts::{
    FileId, FileRecord, FileText, FunctionFlags, KeptFunction, NameId, RowRef, SideSet, SourceFile,
    SourceLanguage, SourceSet, Tokens, Tree,
};
use super::super::kept::keep;
use super::super::names::Texts;
use super::super::read::{LARGE_BYTES, Parse};
use super::super::record::unsorted_record;
use super::super::{Budget, ByteSource, Limits, NameTable, WorkCounts};
use super::hashes::fixed;
use super::new_numbers::change_names;
use super::sample::{Candidate, Sample, SampleLimit};
use crate::measures::Unit;

/// What all workers share.
pub(in crate::engine) struct Shared<'a> {
    pub(in crate::engine) set: &'a SourceSet,
    pub(in crate::engine) bytes: &'a dyn ByteSource,
    pub(in crate::engine) units: &'a [&'a dyn Unit],
    pub(in crate::engine) limits: &'a Limits,
    pub(in crate::engine) parse: Parse,
    pub(in crate::engine) budget: Budget,
    /// The files, the largest first, so that no large one is left for the end.
    pub(in crate::engine) queue: Vec<FileId>,
    pub(in crate::engine) next: AtomicUsize,
    /// For each file of the set: its functions are kept, because the change touches it. `None`
    /// when no due row needs flow.
    pub(in crate::engine) changed: Option<Vec<bool>>,
    pub(in crate::engine) sample_limit: SampleLimit,
}

/// A file that was read.
#[derive(Debug)]
pub(in crate::engine) struct ReadFile {
    pub(in crate::engine) record: FileRecord,
    /// Its functions, when it was changed.
    pub(in crate::engine) kept: Vec<KeptFunction>,
    /// The changed functions that are too long for flow.
    pub(in crate::engine) unkept: Vec<Gap>,
    /// The different names of the record, in the order of [`change_names`].
    pub(in crate::engine) names: Vec<NameId>,
}

/// What one worker gives back.
#[derive(Debug)]
pub(in crate::engine) struct WorkerResult {
    pub(in crate::engine) files: Vec<ReadFile>,
    pub(in crate::engine) gaps: Vec<(FileId, Reason)>,
    pub(in crate::engine) names: NameTable,
    pub(in crate::engine) sample: Sample,
    pub(in crate::engine) counts: WorkCounts,
}

/// The memory that a worker uses again for each file.
#[derive(Default)]
struct Bench {
    text: Vec<u8>,
    tokens: Tokens,
    tree: Tree,
}

struct Worker<'a> {
    shared: &'a Shared<'a>,
    bench: Bench,
    /// By the number of a name: the last file that had it, plus 1.
    seen: Vec<u32>,
    done: WorkerResult,
}

/// Memory for a byte of source: the columns of a file full of short tokens, while they grow.
const BYTES_PER_BYTE: u64 = 40;
/// Memory for the largest file. The limit of 2 million tokens keeps it below.
const MOST_BYTES: u64 = 120 << 20;
/// The bytes of a record that stay, for each byte of the file. Of 16 public
/// projects no record above 200 KB has more than 3.4; a file full of `fn f(){}` has 18.
const RECORD_BYTES_PER_BYTE: usize = 5;
/// What a record may have on top, so a small file is never too large.
const SMALL_RECORD: usize = 2 << 20;
/// What a different name costs beside the record: its place in the table of the worker and in the
/// one of all, and its new number.
const NAME_BYTES: usize = 48;
/// Tokens that are copied for flow, for each token of the file. Functions inside of functions are
/// copied with each one around them.
const COPIES: u64 = 8;

/// Works until the queue is empty.
pub(in crate::engine) fn read_files(shared: &Shared<'_>) -> WorkerResult {
    let mut worker = Worker {
        shared,
        bench: Bench::default(),
        seen: Vec::new(),
        done: WorkerResult {
            files: Vec::new(),
            gaps: Vec::new(),
            names: NameTable::default(),
            sample: Sample::new(shared.limits.sample),
            counts: WorkCounts::default(),
        },
    };
    while let Some(&id) = shared
        .queue
        .get(shared.next.fetch_add(1, Ordering::Relaxed))
    {
        worker.take(id);
    }
    let mut done = worker.done;
    done.counts.name_steps = done.names.steps();
    done.names = done.names.into_texts();
    done
}

impl Worker<'_> {
    fn take(&mut self, id: FileId) {
        let Some(file) = self.shared.set.file(id) else {
            return;
        };
        let Some(language) = file.language else {
            return;
        };
        let bytes = file.size.saturating_mul(BYTES_PER_BYTE).min(MOST_BYTES);
        let ticket = self.shared.budget.reserve(bytes);
        // A fault in a reader costs one file and not the run. Nothing half done stays: the bench is
        // thrown away, and a name that no record has is not taken over.
        let read = catch_unwind(AssertUnwindSafe(|| self.read(id, file, language)));
        let is_whole = read.is_ok();
        match read {
            Ok(Ok(read)) => self.done.files.push(read),
            Ok(Err(reason)) => self.done.gaps.push((id, reason)),
            Err(_panic) => self.done.gaps.push((id, Reason::Unreadable)),
        }
        if !is_whole || file.size > LARGE_BYTES as u64 {
            self.bench = Bench::default();
        }
        drop(ticket);
    }

    fn read(
        &mut self,
        id: FileId,
        file: &SourceFile,
        language: SourceLanguage,
    ) -> Result<ReadFile, Reason> {
        let Bench { text, tokens, tree } = &mut self.bench;
        self.shared.bytes.read(file, text)?;
        let steps = (self.shared.parse)(language, text, tokens, tree)?;
        let file = FileText {
            id,
            file,
            language,
            text,
            tokens,
            tree,
        };
        // The rows of the tree alone can say it, before the record takes the memory.
        let most = file.text.len().saturating_mul(RECORD_BYTES_PER_BYTE);
        let most = most.saturating_add(SMALL_RECORD);
        let names = tokens.names.len() as usize * NAME_BYTES;
        if tree.record_bytes() + names > most {
            return Err(Reason::TooLarge);
        }
        let mut texts = Texts::new(&file, &mut self.done.names);
        let record = unsorted_record(&file, &mut texts, self.shared.units)?;
        let mut read = ReadFile {
            record,
            kept: Vec::new(),
            unkept: Vec::new(),
            names: Vec::new(),
        };
        let count = texts.table().len();
        list_names(&mut self.seen, count, id, &mut read);
        // Now the texts count too, which have a number as a name has.
        if read.record.bytes() + read.names.len() * NAME_BYTES > most {
            return Err(Reason::TooLarge);
        }
        let candidates = self.shared.keep(&file, &mut texts, &mut read)?;
        for candidate in candidates {
            self.done.sample.add(candidate, &self.shared.sample_limit);
        }
        self.done.counts.add(&WorkCounts {
            files: 1,
            bytes: file.text.len() as u64,
            tokens: u64::from(read.record.tokens),
            lexer_steps: steps.lexer,
            tree_steps: steps.tree,
            ..WorkCounts::default()
        });
        Ok(read)
    }
}

/// Finds the different names of the record. The step that joins the tables then looks each up
/// once per file. `count` is the number of names in the table of the worker.
fn list_names(seen: &mut Vec<u32>, count: u32, id: FileId, read: &mut ReadFile) {
    seen.resize(count as usize, 0);
    let names = &mut read.names;
    change_names(&mut read.record, |name| {
        if let Some(last) = seen.get_mut(name.index())
            && std::mem::replace(last, id.0 + 1) != id.0 + 1
        {
            names.push(name);
        }
        name
    });
}

impl Shared<'_> {
    /// Copies the functions of a changed file, and those of the head that can be in the sample.
    fn keep(
        &self,
        file: &FileText<'_>,
        texts: &mut Texts<'_>,
        into: &mut ReadFile,
    ) -> Result<Vec<Candidate>, Reason> {
        let mut candidates = Vec::new();
        let Some(changed) = &self.changed else {
            return Ok(candidates);
        };
        let mut picked = Vec::new();
        let is_changed = changed.get(file.id.index()).copied().unwrap_or(true);
        let can_be_sample = file.file.side.has(SideSet::HEAD) && file.file.class.may_get_finding();
        // Counted before the look at the sample, so it is the same for any number of threads.
        let mut room = u64::from(into.record.tokens)
            .saturating_mul(COPIES)
            .saturating_add(1_000);
        for (row, mark) in (0..).zip(&file.tree.functions) {
            if mark.flags.has(FunctionFlags::NO_BODY) {
                continue;
            }
            let length = mark.span.last.saturating_sub(mark.span.first) + 1;
            let left = room.checked_sub(u64::from(length));
            let Some(left) = left.filter(|_| length <= self.limits.kept_tokens) else {
                if is_changed {
                    let function = into.record.functions.get(row as usize);
                    let gap = Gap::file(&file.file.path, Reason::TooLarge);
                    let lines = function.map(|function| function.lines);
                    into.unkept.push(Gap { lines, ..gap });
                }
                continue;
            };
            room = left;
            if is_changed {
                into.kept.push(keep(file, row, texts)?);
            }
            if !can_be_sample {
                continue;
            }
            let name = file.tokens.text(mark.name, file.text);
            let hash = fixed(file.file.path.as_os_str().as_encoded_bytes(), name);
            if self.sample_limit.allows(hash) {
                picked.push((hash, row));
            }
        }
        // Only the best of one file can be among the best of all, so only they are copied.
        picked.sort_unstable();
        picked.truncate(self.limits.sample);
        for (hash, row) in picked {
            let function = (!is_changed).then(|| keep(file, row, texts));
            candidates.push(Candidate {
                hash,
                row: RowRef { file: file.id, row },
                function: function.transpose()?,
            });
        }
        Ok(candidates)
    }
}
