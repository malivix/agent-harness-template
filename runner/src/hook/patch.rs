//! Reads the file paths of a Codex `apply_patch` body, so the format hook finds the edited files.

use std::path::PathBuf;

/// The lines that name a file in a patch body.
const MARKERS: [&str; 4] = [
    "*** Add File:",
    "*** Update File:",
    "*** Delete File:",
    "*** Move to:",
];

/// Reads the file paths from the `*** Add File:`, `*** Update File:`, `*** Delete File:` and
/// `*** Move to:` lines of a patch body, in order.
///
/// Leading blanks and the case of a marker are ignored, since a lenient patch reader may
/// accept either. Each path is trimmed, and a marker with no path is skipped.
#[must_use]
pub(crate) fn patch_paths(patch_body: &str) -> Vec<PathBuf> {
    patch_body
        .lines()
        .filter_map(|line| strip_marker(line.trim_start()))
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .collect()
}

/// The text after a marker at the start of the line. Blanks around the stars and before the
/// colon are ignored, and so is ASCII case, so `***Add File :` counts as `*** Add File:`.
fn strip_marker(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("***")?.trim_start();
    let (name, path) = rest.split_once(':')?;
    let name = name.trim_end();
    MARKERS
        .iter()
        .filter_map(|marker| marker.strip_prefix("*** ")?.strip_suffix(':'))
        .any(|marker| marker.eq_ignore_ascii_case(name))
        .then_some(path)
}
