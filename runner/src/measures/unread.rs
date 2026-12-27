//! The `Unread` type.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::View;
use super::changed::is_changed;
use super::meaning::is_same_at;
use crate::counted;
use crate::engine::Project;
use crate::engine::answer::{Gap, Reason};
use crate::engine::facts::{FileId, SideSet, SourceFile};

/// A part of one side that no reader understood, with its text. A name that does not stand in the
/// text cannot be used or made there.
#[derive(Debug)]
pub(super) struct Unread<'a> {
    pub(super) file: &'a SourceFile,
    pub(super) gap: Gap,
    /// `None` when it is no plain text, too large or could not be had.
    text: Option<String>,
}

impl<'a> Unread<'a> {
    /// Those in the files for which `counts` holds. A link that the change left alone is none: its
    /// target stands in the list itself or outside of the project.
    pub(super) fn of(
        view: &View<'a>,
        (project, side): (&'a Project, SideSet),
        counts: impl Fn(&SourceFile) -> bool,
    ) -> Result<Vec<Self>, Reason> {
        let mut whole: BTreeMap<FileId, &Gap> = BTreeMap::new();
        whole.extend(view.unread_files().iter().map(|(file, gap)| (*file, gap)));
        let mut all = Vec::new();
        for (id, file) in view.sources().numbered() {
            if !file.side.has(side)
                || file.language.is_none()
                || (file.look.is_link() && !is_changed(file))
                || !counts(file)
            {
                continue;
            }
            let gaps = match (whole.get(&id), project.record(id)) {
                (Some(gap), _) => vec![(*gap).clone()],
                (None, Some(record)) => record.gaps.to_vec(),
                (None, None) => vec![Gap::file(&file.path, Reason::PartUnread)],
            };
            if gaps.is_empty() {
                continue;
            }
            // A large text must not take the steps of the whole unit. Without it each name counts.
            let steps = file.size / 8;
            let is_small = steps <= view.work().left() / 8 && !file.look.is_link();
            let steps = if is_small { steps } else { 0 };
            view.work().draw(1 + gaps.len() as u64 + steps)?;
            let text = is_small.then(|| text_of(view, file)).flatten();
            let lines: Vec<&str> = text.iter().flat_map(|text| text.split('\n')).collect();
            // Parts that lie over each other must not take more than the text has.
            let mut left = 2 * text.as_ref().map_or(0, String::len);
            for gap in gaps {
                let part = match gap.lines {
                    None => text.clone(),
                    Some(own) => {
                        let first = (own.first as usize).saturating_sub(1);
                        lines
                            .get(first..own.last as usize)
                            .map(|own| own.join("\n"))
                    }
                };
                let part = part.filter(|part| part.len() <= left);
                left -= part.as_ref().map_or(0, String::len);
                all.push(Self {
                    file,
                    gap,
                    text: part,
                });
            }
        }
        Ok(all)
    }

    /// True when the same part stood unread at this merge base.
    pub(super) fn was_at(&self, at: usize) -> bool {
        is_same_at(self.file, at)
    }

    /// False when `name` does not stand there.
    pub(super) fn may_name(&self, name: &str) -> bool {
        counted::add(self.size());
        self.text.as_ref().is_none_or(|text| text.contains(name))
    }

    /// True when nobody has the text, so that it can hold every name.
    pub(super) fn is_dark(&self) -> bool {
        self.text.is_none()
    }

    /// How many bytes it has.
    pub(super) fn size(&self) -> u64 {
        self.text.as_ref().map_or(0, String::len) as u64
    }

    /// Its words. `None` when nobody knows them.
    pub(super) fn words(&self) -> Option<impl Iterator<Item = &str>> {
        counted::add(self.size());
        self.text.as_deref().map(words_of)
    }
}

/// Parts that were not read, by the words in them. So a question costs one look, however many
/// parts and findings there are.
#[derive(Debug, Default)]
pub(super) struct Hidden<'a> {
    pub(super) parts: Vec<Unread<'a>>,
    /// The parts with each word, rising.
    by_word: HashMap<String, Vec<usize>>,
}

impl<'a> Hidden<'a> {
    pub(super) fn new(view: &View<'a>, parts: Vec<Unread<'a>>) -> Result<Self, Reason> {
        let mut by_word: HashMap<String, Vec<usize>> = HashMap::new();
        for (at, part) in parts.iter().enumerate() {
            view.work().draw(1 + part.size() / 8)?;
            let words: BTreeSet<&str> = part.words().into_iter().flatten().collect();
            for word in words {
                by_word.entry(word.to_owned()).or_default().push(at);
            }
        }
        Ok(Self { parts, by_word })
    }

    /// A part that nobody has the text of.
    pub(super) fn dark(&self) -> Option<&Unread<'a>> {
        self.parts.iter().find(|part| part.is_dark())
    }

    /// A part that can hold `name`: it has each word of it, or nobody has its text.
    pub(super) fn naming(&self, name: &str) -> Option<&Unread<'a>> {
        let words =
            words_of(name).map(|word| self.by_word.get(word).map_or(&[][..], Vec::as_slice));
        let words: Vec<&[usize]> = words.collect();
        let rarest = words.iter().min_by_key(|parts| parts.len());
        let mut all = rarest.into_iter().copied().flatten();
        let found = all.find(|at| words.iter().all(|parts| parts.binary_search(at).is_ok()));
        found
            .and_then(|&at| self.parts.get(at))
            .or_else(|| self.dark())
    }
}

fn words_of(text: &str) -> impl Iterator<Item = &str> {
    let is_part = |sign: char| sign.is_alphanumeric() || matches!(sign, '_' | '$');
    let words = text.split(move |sign| !is_part(sign));
    words.filter(|word| !word.is_empty())
}

/// The text of a file, when its lines are those that a reader counts.
fn text_of(view: &View<'_>, file: &SourceFile) -> Option<String> {
    let mut bytes = Vec::new();
    view.bytes().read(file, &mut bytes).ok()?;
    let text = String::from_utf8(bytes).ok()?;
    let has_odd_break = text
        .replace("\r\n", "\n")
        .contains(['\0', '\r', '\u{2028}', '\u{2029}']);
    (!has_odd_break).then_some(text)
}
