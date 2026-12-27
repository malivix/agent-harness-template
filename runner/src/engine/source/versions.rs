//! Joins today's files with the old versions: one entry for each version of each file, and the
//! lines that the change wrote.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::class::Mark;
use super::disk;
use super::lines::{self, Lines};
use super::lists::{Difference, Listed, Word};
use super::objects::Objects;
use super::{Bases, class};
use crate::engine::Limits;
use crate::engine::facts::{
    ByteOrigin, ChangeStatus, ChangedFile, FileLook, ObjectId, PathClass, SideSet, SourceFile,
    SourceLanguage,
};
use crate::exit::HarnessError;

/// A file of today and what the first look found.
#[derive(Debug)]
pub(super) struct Head {
    pub(super) listed: Listed,
    pub(super) look: FileLook,
    /// What it says about its origin.
    pub(super) mark: Mark,
}

/// The parts of a `SourceSet` that this module makes.
#[derive(Debug)]
pub(super) struct Joined {
    pub(super) files: Vec<SourceFile>,
    pub(super) changed: Vec<ChangedFile>,
    /// Files that Git LFS holds and that are too large to compare. They have the right size.
    pub(super) unsure: Vec<Arc<Path>>,
}

/// A file at one base that can differ from today's.
#[derive(Clone, Debug)]
struct Old {
    /// Today's file, as a position in the list.
    head: Option<usize>,
    path: Arc<Path>,
    id: ObjectId,
    base: usize,
    status: ChangeStatus,
}

/// Joins `heads`, sorted by path, with the differences to each base.
pub(super) fn join(
    root: &Path,
    heads: Vec<Head>,
    differences: &[Vec<Difference>],
    objects: &mut Objects,
) -> Result<Joined, HarnessError> {
    let mut join = Join::new(root, heads, differences.len());
    let mut old = Vec::new();
    for (base, found) in differences.iter().enumerate() {
        join.collect(base, found, &mut old);
    }
    // Equal versions of several bases come together, and so do all versions of one file.
    old.sort_by(|a, b| a.key().cmp(&b.key()).then(a.base.cmp(&b.base)));
    for group in old.chunk_by(|a, b| a.key() == b.key()) {
        join.compare(group, objects)?;
    }
    if !differences.is_empty() {
        join.add_new();
    }
    Ok(join.finish())
}

/// The join of files that have no old side.
pub(super) fn only_heads(root: &Path, heads: Vec<Head>) -> Joined {
    Join::new(root, heads, 0).finish()
}

impl Old {
    fn key(&self) -> (usize, &Path, ObjectId) {
        (self.head.unwrap_or(usize::MAX), &self.path, self.id)
    }
}

/// What the join knows of one file of today.
#[derive(Clone, Debug, Default)]
struct State {
    /// The bases on which this version does not stand.
    differs: Bases,
    /// Its class at the first base that has another version of it. A base where it is own code
    /// goes first.
    old_class: Option<(usize, PathClass)>,
    /// The first base has another version of it.
    has_first: bool,
    /// What Git says of it beside the first base, and its old path.
    status: Option<(ChangeStatus, Option<Arc<Path>>)>,
}

/// The bytes of the file of today that was read last.
#[derive(Debug, Default)]
struct Today {
    of: Option<usize>,
    text: Vec<u8>,
    is_read: bool,
}

#[derive(Debug)]
struct Join<'a> {
    root: &'a Path,
    heads: Vec<Head>,
    states: Vec<State>,
    bases: usize,
    /// The old versions with the place of their file of today, and an equal one once for each of
    /// those.
    versions: Vec<(SourceFile, ObjectId, Option<usize>)>,
    changed: Vec<ChangedFile>,
    unsure: Vec<Arc<Path>>,
    today: Today,
    old_text: Vec<u8>,
}

impl<'a> Join<'a> {
    fn new(root: &'a Path, heads: Vec<Head>, bases: usize) -> Self {
        Self {
            root,
            states: vec![State::default(); heads.len()],
            heads,
            bases,
            versions: Vec::new(),
            changed: Vec::new(),
            unsure: Vec::new(),
            today: Today::default(),
            old_text: Vec::new(),
        }
    }

    /// Notes which files can differ from `base`, and their versions there.
    fn collect(&mut self, base: usize, differences: &[Difference], old: &mut Vec<Old>) {
        let mut is_named = vec![false; self.heads.len()];
        for one in differences {
            let found = self
                .heads
                .binary_search_by(|head| head.listed.path.cmp(&one.path));
            let head = found.ok();
            if let Some(head) = head {
                is_named[head] = true;
                self.states[head].differs.add(base);
                if base == 0 {
                    self.states[head].status = Some((one.status, one.old_path.clone()));
                }
            }
            // The source of a copy still stands at its own place.
            let id = one.old.filter(|_| one.status != ChangeStatus::Copied);
            if let Some(id) = id {
                let path = one.old_path.as_ref().unwrap_or(&one.path);
                old.push(Old {
                    head,
                    path: Arc::clone(path),
                    id,
                    base,
                    status: one.status,
                });
            } else if head.is_none() && base == 0 && one.status == ChangeStatus::Deleted {
                // A link that is gone. It had no text of its own.
                self.changed
                    .push(changed(&one.path, None, one.status, Lines::default()));
            }
        }
        for (place, head) in self.heads.iter().enumerate() {
            let listed = &head.listed;
            if is_named[place] {
                continue;
            }
            match listed.id {
                None => self.states[place].differs.add(base),
                // Git says nothing sure about its edits, so its text is compared here.
                Some(id) if listed.word != Word::Good && !listed.link => {
                    self.states[place].differs.add(base);
                    old.push(Old {
                        head: Some(place),
                        path: Arc::clone(&listed.path),
                        id,
                        base,
                        status: ChangeStatus::Modified,
                    });
                }
                Some(_) => {}
            }
        }
    }

    /// Compares one old version, which can stand on several bases, with today's file.
    fn compare(&mut self, group: &[Old], objects: &mut Objects) -> Result<(), HarnessError> {
        let Some(old) = group.first() else {
            return Ok(());
        };
        let found = objects.file(old.id, &mut self.old_text)?;
        let is_whole = found.is_some_and(|found| found.size == self.old_text.len() as u64);
        if let Some(head) = old.head {
            self.read_today(head);
        }
        let old_text = is_whole.then_some(self.old_text.as_slice());
        let new_text = self.today.is_read.then_some(self.today.text.as_slice());
        let new_text = new_text.filter(|_| old.head.is_some());
        let lines = match (old_text, new_text) {
            (Some(a), Some(b)) if lines::is_text(a) && lines::is_text(b) => lines::compare(a, b),
            (Some(a), Some(b)) if a == b => None,
            (Some(a), b) if self.can_be_pointed_at(old, a, b) => None,
            _ => Some(Lines {
                added: old.head.map_or_else(Vec::new, |_| lines::all(new_text)),
                removed: lines::all(old_text),
            }),
        };
        let head = old
            .head
            .map(|place| (place, Arc::clone(&self.heads[place].listed.path)));
        let is_moved = head.as_ref().is_some_and(|(_, path)| *path != old.path);
        if let (Some((_, path)), None, None) = (&head, &lines, new_text) {
            self.unsure.push(Arc::clone(path));
        }
        if let (Some((place, _)), None, false) = (&head, &lines, is_moved) {
            // Only its mode or its line ends differ, or it is hidden and nobody edited it.
            for same in group {
                self.states[*place].differs.remove(same.base);
            }
            return Ok(());
        }
        let language = SourceLanguage::of(&old.path);
        let mark = old_text
            .filter(|_| language.is_some())
            .map_or(Mark::None, class::mark_of);
        let version = SourceFile {
            path: Arc::clone(&old.path),
            language,
            class: class::of(&old.path, mark),
            new_class: None,
            hidden: false,
            side: group.iter().fold(SideSet::default(), |side, one| {
                side.with(SideSet::base(one.base))
            }),
            origin: ByteOrigin::Git(old.id),
            // When the clone does not hold it, today's size is the best guess.
            size: found.map_or_else(
                || {
                    old.head
                        .map_or(0, |place| disk::size(self.heads[place].look))
                },
                |found| found.size,
            ),
            look: FileLook::Unknown,
        };
        let place = head.as_ref().map(|(place, _)| *place);
        if let Some(place) = place {
            let state = &mut self.states[place];
            let rank = |(base, class): (usize, PathClass)| (!class.may_get_finding(), base);
            let own = (old.base, version.class);
            if state.old_class.is_none_or(|known| rank(own) < rank(known)) {
                state.old_class = Some(own);
            }
            state.has_first |= old.base == 0;
        }
        self.versions.push((version, old.id, place));
        // The groups are sorted by base, so the first base can only stand in front.
        if old.base == 0 {
            let (path, status) = match &head {
                None => (&old.path, ChangeStatus::Deleted),
                // It left the index and still stands there.
                Some((_, path)) if old.status == ChangeStatus::Deleted => {
                    (path, ChangeStatus::Modified)
                }
                Some((_, path)) => (path, old.status),
            };
            let old_path = is_moved.then(|| Arc::clone(&old.path));
            self.changed
                .push(changed(path, old_path, status, lines.unwrap_or_default()));
        }
        Ok(())
    }

    /// Whether `pointer` is what Git LFS holds in the place of today's file: its size and hash are
    /// right. For a file above the limit the size alone counts, and then it is unsure.
    fn can_be_pointed_at(&self, old: &Old, pointer: &[u8], today: Option<&[u8]>) -> bool {
        let Some(head) = old.head.and_then(|place| self.heads.get(place)) else {
            return false;
        };
        let size = disk::size(head.look);
        head.listed.word == Word::Converted
            && lines::is_pointer(pointer)
            && lines::pointed(pointer, b"size ") == Some(size.to_string().as_bytes())
            && today.map_or(size > Limits::FILE_BYTES as u64, |today| {
                let hash = crate::sha256::hex(today);
                lines::pointed(pointer, b"oid sha256:") == Some(hash.as_bytes())
            })
    }

    /// The files that the first base does not have.
    fn add_new(&mut self) {
        for place in 0..self.heads.len() {
            let state = &self.states[place];
            if !state.differs.has(0) || state.has_first {
                continue;
            }
            let (status, old_path) = state.status.clone().unwrap_or((ChangeStatus::Added, None));
            self.read_today(place);
            let text = self.today.is_read.then_some(self.today.text.as_slice());
            let lines = Lines {
                added: lines::all(text),
                removed: Vec::new(),
            };
            let path = &self.heads[place].listed.path;
            self.changed.push(changed(path, old_path, status, lines));
        }
    }

    fn read_today(&mut self, place: usize) {
        if self.today.of == Some(place) {
            return;
        }
        let head = &self.heads[place];
        let path: PathBuf = self.root.join(&head.listed.path);
        self.today.of = Some(place);
        self.today.is_read = disk::read(&path, head.look, &mut self.today.text).is_ok();
    }

    fn finish(mut self) -> Joined {
        let bases = self.bases;
        let heads = self.heads.iter().zip(&self.states);
        let heads = heads.map(|(head, state)| today(head, state, bases));
        let mut files: Vec<SourceFile> = heads.collect();
        // What stood in a file before it became own code is old, so its old version counts too.
        for (version, _, place) in &mut self.versions {
            let head = place.and_then(|place| files.get(place));
            if let Some(head) = head.filter(|_| !version.class.may_get_finding()) {
                version.class = head.class;
            }
        }
        // Two files of today can come from one old version. It is own code when one of them is.
        self.versions.sort_by(|(a, a_id, _), (b, b_id, _)| {
            let key = |file: &SourceFile| !file.class.may_get_finding();
            (&a.path, a_id, key(a)).cmp(&(&b.path, b_id, key(b)))
        });
        self.versions
            .dedup_by(|(next, next_id, _), (kept, kept_id, _)| {
                let is_same = next.path == kept.path && next_id == kept_id;
                if is_same {
                    kept.side = kept.side.with(next.side);
                }
                is_same
            });
        files.extend(self.versions.into_iter().map(|(version, ..)| version));
        files.sort_by(|a, b| a.path.cmp(&b.path).then_with(|| rank(a).cmp(&rank(b))));
        self.changed.sort_by(|a, b| a.path.cmp(&b.path));
        // A file can differ from each base in another way.
        self.unsure.sort_unstable();
        self.unsure.dedup();
        Joined {
            files,
            changed: self.changed,
            unsure: self.unsure,
        }
    }
}

/// The entry of a file of today.
fn today(head: &Head, state: &State, bases: usize) -> SourceFile {
    let path = &head.listed.path;
    let own = class::of(path, head.mark);
    let same: Vec<usize> = (0..bases)
        .filter(|base| !state.differs.has(*base))
        .collect();
    // The text of a new file cannot say what it is: the change would take it out of view.
    let before = state
        .old_class
        .map_or_else(|| class::of_path(path), |(_, class)| class);
    // One that a program wrote before and people write now is theirs from here on.
    let is_kept = bases == 0 || !same.is_empty();
    let class = if is_kept || (own.may_get_finding() && !before.may_get_finding()) {
        own
    } else {
        before
    };
    SourceFile {
        path: Arc::clone(path),
        language: SourceLanguage::of(path),
        class,
        new_class: (own != class).then_some(own),
        hidden: head.listed.word != Word::Good,
        side: same
            .into_iter()
            .fold(SideSet::HEAD, |side, base| side.with(SideSet::base(base))),
        origin: ByteOrigin::Disk,
        size: disk::size(head.look),
        look: head.look,
    }
}

/// The first side of a version: 0 for the head, then the bases in their order.
fn rank(file: &SourceFile) -> usize {
    let bases = (0..4).map(SideSet::base);
    let mut sides = std::iter::once(SideSet::HEAD).chain(bases);
    sides
        .position(|side| file.side.has(side))
        .unwrap_or(usize::MAX)
}

fn changed(
    path: &Arc<Path>,
    old_path: Option<Arc<Path>>,
    status: ChangeStatus,
    lines: Lines,
) -> ChangedFile {
    ChangedFile {
        path: Arc::clone(path),
        old_path,
        status,
        added: lines.added,
        removed: lines.removed,
    }
}
