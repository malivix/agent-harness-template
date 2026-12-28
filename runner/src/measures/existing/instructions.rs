//! The row `agent-instruction-length`: the lines of the files that an agent reads in each session.

use std::path::Path;

use super::old_file::OldFile;
use super::{file_at, settings, text_now, whole_file};
use crate::checks::agents_md::{safety_section, safety_too_long, too_long};
use crate::engine::answer::{Finding, Gap, LineRange, Place, Reason};
use crate::engine::facts::{SideSet, SourceFile};
use crate::markdown;
use crate::measures::{Answers, MeasureId, View};
use crate::walk;

pub(super) const ROW: MeasureId = MeasureId("agent-instruction-length");

/// The limits of this row where the project sets none.
const FILE_LINES: usize = 100;
const SAFETY_LINES: usize = 20;
const NESTED_LINES: usize = 40;

const fn or_own(set: usize, own: usize) -> usize {
    if set == 0 { own } else { set }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    let config = settings(view)?.agents;
    let root_map = Path::new(&config.root_map);
    let claude = Path::new(&config.claude_file);
    let is_nested = |file: &&SourceFile| {
        file.side.has(SideSet::HEAD)
            && file.class.may_get_finding()
            && file.path.ends_with("AGENTS.md")
            && ![root_map, claude].contains(&&*file.path)
            && !is_of_other_project(&view.sources().root, &file.path)
    };
    let of_root = [root_map, claude].map(|path| {
        (
            file_at(view, path, SideSet::HEAD),
            or_own(config.max_lines, FILE_LINES),
        )
    });
    let of_root = of_root
        .into_iter()
        .filter_map(|(file, limit)| Some((file?, limit)));
    let nested = view.sources().files.iter().filter(is_nested);
    let nested = nested.map(|file| (file, or_own(config.max_nested_lines, NESTED_LINES)));
    for (file, limit) in of_root.chain(nested) {
        let Some(text) = read(view, file, out) else {
            continue;
        };
        let lines = markdown::lines(&text).len();
        let mut found = vec![(whole_file(&file.path), Part::File, lines, limit)];
        if &*file.path == root_map
            && let Some((line, length)) = safety(&text)
        {
            let place = Place::lines(&file.path, LineRange::one(line));
            found.push((
                place,
                Part::Safety,
                length,
                or_own(config.max_safety_lines, SAFETY_LINES),
            ));
        }
        for (place, part, count, most) in found.into_iter().filter(|(.., now, most)| now > most) {
            // One that was too long and got longer is worse.
            let was_so = |_: &Path, old: &[u8]| part.length(&String::from_utf8_lossy(old)) >= count;
            let old = OldFile::all(view, &file.path);
            let mut finding = Finding::new(place, part.says(count, most));
            finding.at_base = old.iter().map(|old| old.has(was_so)).collect();
            out.finding(ROW, finding);
        }
    }
    Ok(())
}

/// What has a limit of its own.
#[derive(Clone, Copy)]
enum Part {
    File,
    Safety,
}

impl Part {
    fn length(self, text: &str) -> usize {
        match self {
            Self::File => markdown::lines(text).len(),
            Self::Safety => safety(text).map_or(0, |(_, length)| length),
        }
    }

    /// In the words of the check `agents-md`, so that a run says it once.
    fn says(self, count: usize, limit: usize) -> String {
        match self {
            Self::File => too_long(count, limit),
            Self::Safety => safety_too_long(count, limit),
        }
    }
}

/// The line and the length of the section Safety.
fn safety(text: &str) -> Option<(u32, usize)> {
    safety_section(&markdown::lines(text))
}

/// True below a folder with a harness of its own, which the check `agents-md` leaves out too.
fn is_of_other_project(root: &Path, path: &Path) -> bool {
    let folders = path.ancestors().skip(1);
    let mut below_root = folders.filter(|folder| !folder.as_os_str().is_empty());
    below_root.any(|folder| walk::is_project(&root.join(folder)))
}

/// The text of a file that is there. One that cannot be read leaves the row open and does not hide
/// the others.
fn read(view: &View<'_>, file: &SourceFile, out: &mut Answers<'_>) -> Option<String> {
    let text = text_now(view, file).and_then(|bytes| {
        let text = bytes.map(String::from_utf8).transpose();
        text.map_err(|_error| Gap::file(&file.path, Reason::NotText))
    });
    match text {
        Ok(text) => {
            out.looked(ROW, u64::from(text.is_some()));
            text
        }
        Err(gap) => {
            out.unknown(ROW, gap);
            None
        }
    }
}
