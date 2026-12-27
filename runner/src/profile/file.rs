//! Writes `profile.json` and `profile.md`.

use std::fs::File;
use std::io::{self, BufWriter, Write as _};
use std::path::Path;

use super::{Results, json, page, view};
use crate::exit::HarnessError;

/// Writes both files into `folder`. The Markdown file has at most 200 lines and the JSON file has
/// everything.
///
/// # Errors
///
/// When a file cannot be written, or the catalog does not have a row of `results`.
pub fn write_profile(results: Results<'_>, folder: &Path) -> Result<(), HarnessError> {
    let catalog = results.catalog;
    let rows = view::rows(results.judged, catalog)?;
    let file = folder.join("profile.json");
    let written = File::create(&file).and_then(|file| {
        let mut out = BufWriter::new(file);
        json::write(&rows, catalog, &mut out)?;
        out.flush()
    });
    written.map_err(|error| cannot_write(&file, &error))?;
    let short = folder.join("profile.md");
    let page = page::lines(&rows, results).join("\n") + "\n";
    std::fs::write(&short, page).map_err(|error| cannot_write(&short, &error))
}

fn cannot_write(file: &Path, error: &io::Error) -> HarnessError {
    HarnessError::Environment {
        what: format!("cannot write {}: {error}", file.display()),
        install: "check the free space and the rights of the folder".to_owned(),
    }
}
