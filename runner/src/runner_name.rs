//! The command name that hints print. Messages are written with nexo's `cargo xtask`; the
//! output module swaps it for `[project] runner` of the project the run started in, so every
//! fix line names the command the project's agents type. A harness with no
//! `harness/project.toml` keeps the text as it is, which keeps the nexo round trip
//! byte-identical. Outside any project the name is `harness`.

use std::path::Path;
use std::sync::OnceLock;

/// The name the messages are written with.
pub const WRITTEN: &str = "cargo xtask";

static NAME: OnceLock<String> = OnceLock::new();

/// Sets the runner name from the project file found at or above `start`. A later call changes
/// nothing; a harness with no project file, or a bad one, leaves the messages as written.
pub fn init_from(start: &Path) {
    let Some(root) = crate::repo::harness_root(start) else {
        set("harness");
        return;
    };
    if !root.join(crate::config::project::FILE).is_file() {
        return;
    }
    if let Ok(project) = crate::config::project::Project::load(&root) {
        set(&project.project.runner);
    }
}

/// Sets the runner name; the first call wins.
pub fn set(name: &str) {
    let _ignored = NAME.set(name.to_owned());
}

/// `text` with every [`WRITTEN`] replaced by the runner name, when one is set.
#[must_use]
pub fn rename(text: &str) -> std::borrow::Cow<'_, str> {
    match NAME.get() {
        Some(name) if name != WRITTEN && text.contains(WRITTEN) => {
            std::borrow::Cow::Owned(text.replace(WRITTEN, name))
        }
        _ => std::borrow::Cow::Borrowed(text),
    }
}

/// `text` with [`WRITTEN`] replaced by `name`; for callers that know the project.
#[must_use]
pub fn rename_to(text: &str, name: &str) -> String {
    text.replace(WRITTEN, name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rename_to_swaps_every_written_name() {
        assert_eq!(
            rename_to(
                "fix: cargo xtask tools install; then cargo xtask doctor",
                "harness"
            ),
            "fix: harness tools install; then harness doctor"
        );
        assert_eq!(rename_to("no hint here", "harness"), "no hint here");
    }
}
