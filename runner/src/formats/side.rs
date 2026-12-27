//! Reads the formats of one side.

mod aliases;
mod inherit;

use std::path::Path;
use std::str;

use super::import_settings::is_script_config;
use super::{FormatFile, FormatKind, Formats};
use crate::engine::answer::{Gap, Reason};
use crate::engine::facts::{FactGroup, SideSet, SourceFile, SourceSet};
use crate::engine::{ByteSource, Work, in_runs};

/// Reads the files of `set` on `side` that have a reader here and that a fact of `work` needs, on
/// up to `threads` threads. A file that cannot be read is a gap, and the others still count. In the end it joins what one file
/// takes from another: a crate from its workspace, and a `tsconfig.json` from the one that it
/// extends.
///
/// When `work` ends, every file of the side is a gap.
#[must_use]
pub fn read_side(
    set: &SourceSet,
    side: SideSet,
    bytes: &dyn ByteSource,
    work: &Work,
    threads: usize,
) -> Formats {
    let own = || set.files.iter().filter(|file| file.side.has(side));
    let needs = Needs {
        work,
        has_script_config: own().any(|file| is_script_config(&file.path)),
    };
    let files: Vec<&SourceFile> = own().filter(|file| needs.has(&file.path)).collect();
    let runs = in_runs(
        (threads, files.len()),
        work,
        Vec::new,
        |run, buffer, part| {
            let mut formats = Formats::default();
            for file in &files[run] {
                if let Err(reason) = add(&mut formats, file, bytes, buffer, part) {
                    formats.gaps.push(Gap::file(&file.path, reason));
                }
            }
            part.stopped().map_or(Ok(formats), Err)
        },
    );
    let mut formats = Formats::default();
    match runs {
        Ok(runs) => runs.into_iter().for_each(|run| formats.append(run)),
        Err(reason) => {
            let left = files.iter().map(|file| Gap::file(&file.path, reason));
            formats.gaps.extend(left);
        }
    }
    inherit::inherit(&mut formats);
    aliases::add(&mut formats);
    formats
}

/// Says which files the facts of the due rows need.
struct Needs<'a> {
    work: &'a Work,
    /// The side has a `tsconfig.json`, which can extend a file with any name.
    has_script_config: bool,
}

impl Needs<'_> {
    fn has(&self, path: &Path) -> bool {
        let Some(kind) = FormatKind::of(path) else {
            return false;
        };
        let has = |group| self.work.has(group);
        // Imports ask what the manifests name, and the names for folders in `tsconfig.json`.
        let has_imports = has(FactGroup::Imports) || has(FactGroup::Links);
        match kind {
            FormatKind::Document => has(FactGroup::Documents),
            // `setup.cfg` is both.
            FormatKind::Manifest => {
                has_imports || has(FactGroup::Formats) || has(FactGroup::Settings)
            }
            FormatKind::Setting => {
                let is_json = path.extension().is_some_and(|ending| ending == "json");
                has(FactGroup::Formats)
                    || has(FactGroup::Settings)
                    || (has_imports && self.has_script_config && is_json)
            }
            FormatKind::Lock
            | FormatKind::Yaml
            | FormatKind::Sql
            | FormatKind::Contract
            | FormatKind::Hcl
            | FormatKind::Style => has(FactGroup::Formats),
        }
    }
}

fn add(
    formats: &mut Formats,
    file: &SourceFile,
    bytes: &dyn ByteSource,
    buffer: &mut Vec<u8>,
    work: &Work,
) -> Result<(), Reason> {
    // After the end of the work no file is fetched any more.
    if let Some(reason) = work.stopped() {
        return Err(reason);
    }
    bytes.read(file, buffer)?;
    let text = str::from_utf8(buffer).map_err(|_error| Reason::NotText)?;
    let path = &file.path;
    formats.read(&FormatFile { path, text }, work);
    Ok(())
}

#[cfg(test)]
mod tests;
