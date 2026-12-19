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
/// nothing; a harness with no project file leaves the messages as written. A project file
/// that does not load, such as one with a key from a newer runner, still names its runner
/// when its `[project] runner` reads as a string, and else `harness`.
pub fn init_from(start: &Path) {
    let Some(root) = crate::repo::harness_root(start) else {
        set("harness");
        return;
    };
    let path = root.join(crate::config::project::FILE);
    if !path.is_file() {
        return;
    }
    match crate::config::project::Project::load(&root) {
        Ok(project) => set(&project.project.runner),
        Err(_) => set(&raw_runner(&path).unwrap_or_else(|| "harness".to_owned())),
    }
}

/// `[project] runner` of the TOML file at `path`, read without the project's key checks.
fn raw_runner(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let table: toml::Table = toml::from_str(&text).ok()?;
    let runner = table.get("project")?.get("runner")?.as_str()?.trim();
    (!runner.is_empty()).then(|| runner.to_owned())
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
    fn an_unreadable_project_file_still_names_its_runner() {
        let fixture = crate::fixture::Fixture::new("runner_name_raw");
        fixture.write(
            crate::config::project::FILE,
            "version = 1\n[project]\nrunner = \"harness\"\n[ci]\nunknown = 1\n",
        );
        let path = fixture.root().join(crate::config::project::FILE);
        crate::config::project::Project::load(fixture.root()).unwrap_err();
        assert_eq!(raw_runner(&path).as_deref(), Some("harness"));
        fixture.write(
            crate::config::project::FILE,
            "version = 1\n[ci]\nunknown = 1\n",
        );
        assert_eq!(raw_runner(&path), None);
    }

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
