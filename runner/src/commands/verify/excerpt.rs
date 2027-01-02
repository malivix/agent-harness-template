//! Source for local diagnostics. Read the checkout that supplied the result
//! while a staged copy still exists. Excerpts do not enter the saved records.

use std::io::Read;
use std::path::Path;
use std::sync::LazyLock;

use super::{Inputs, RunInput, per_unit};
use crate::checks::secrets::SecretReader;
use crate::config::gates::{Action, Step};
use crate::message::{Place, RUN_LINES, RunText};

/// Reading a file is optional, even when a tool claims a very large line number.
const MAX_BYTES: usize = 512 * 1024;

fn supports(step: &Step) -> bool {
    match &step.action {
        Action::Check(check) => check == "links",
        Action::Program { .. } => {
            matches!(step.parse.parser_of(&step.id), "clippy" | "sarif" | "lines")
                || step.parse.pattern.is_some()
        }
    }
}

pub(super) fn attach(text: &mut RunText, run: &RunInput<'_>, inputs: &Inputs) {
    let mut tracked = None;
    let problems = text.blocks.iter_mut().flat_map(|block| &mut block.problems);
    for problem in problems.take(RUN_LINES) {
        let Some(place) = &problem.place else {
            continue;
        };
        let Some(check) = problem.check.as_deref() else {
            continue;
        };
        let planned = run
            .planned
            .iter()
            .find(|p| p.step.id == per_unit::base(check));
        if place.line.is_none()
            || problem.source.is_some()
            || !planned.is_some_and(|p| supports(&p.step))
        {
            continue;
        }
        let path = Path::new(&place.path);
        let known = match &inputs.snapshot {
            Some(snapshot) => snapshot.files.contains_key(&place.path),
            None => {
                inputs.changed.iter().any(|file| file == path)
                    || tracked
                        .get_or_insert_with(|| {
                            crate::git::tracked_files(run.root).unwrap_or_default()
                        })
                        .contains(path)
            }
        };
        if known {
            problem.source = source(run.root, place);
        }
    }
}

fn source(root: &Path, place: &Place) -> Option<String> {
    static READER: LazyLock<Option<SecretReader>> = LazyLock::new(|| SecretReader::new().ok());
    let index = usize::try_from(place.line?.checked_sub(1)?).ok()?;
    let path = crate::scaffold::lock::checked_file(root, &place.path).ok()?;
    let mut parents = path.ancestors().skip(1).take_while(|dir| *dir != root);
    if parents.any(Path::is_symlink) || !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let file = std::fs::File::open(&path).ok()?;
    let mut bytes = Vec::new();
    let limit = u64::try_from(MAX_BYTES).ok()?;
    let count = file.take(limit + 1).read_to_end(&mut bytes).ok()?;
    if count > MAX_BYTES || bytes.contains(&0) || !READER.as_ref()?.read(&path, &bytes).is_empty() {
        return None;
    }
    let line = std::str::from_utf8(&bytes).ok()?.lines().nth(index)?;
    if !crate::message::fits_source(line) {
        return None;
    }
    if let Some((first, last)) = place.columns {
        let length = u32::try_from(line.chars().count()).ok()?;
        if first == 0 || last < first || first > length + 1 {
            return None;
        }
    }
    Some(line.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    #[test]
    fn only_a_regular_source_line_in_the_checkout_can_be_shown() {
        let folder = Fixture::new("source_excerpt");
        folder.write("src/demo.rs", "one\ntwo\n");
        folder.write(".env", "example\n");
        folder.write("binary", "a\0b");
        let read =
            |file: &str, line| source(folder.root(), &Place::new(Path::new(file), Some(line)));
        assert_eq!(read("src/demo.rs", 2).as_deref(), Some("two"));
        for file in [
            ".env",
            "binary",
            "src/../src/demo.rs",
            ".git/config",
            "/etc/hosts",
        ] {
            assert_eq!(read(file, 1), None, "{file}");
        }
        assert_eq!(read("src/demo.rs", 0), None);
        assert_eq!(read("src/demo.rs", 3), None);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("src", folder.root().join("linked")).unwrap();
            assert_eq!(read("linked/demo.rs", 1), None);
        }
    }
}
