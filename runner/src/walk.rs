//! Walks the checkout for files that match globs.
//!
//! The walker uses std only. It never follows a symlink: a symlinked file or folder is left
//! out. It skips the folders named in [`SKIPPED`], as paths from the root, and the `target/`
//! beside a `Cargo.toml`, so `src/target/` inside a crate is walked.

use std::path::{Path, PathBuf};

use crate::exit::HarnessError;

/// Folders the walker never enters, as paths from the root. `.claude/worktrees` holds the
/// checkouts of Claude Code's isolated subagents, each a full copy of the repository.
pub const SKIPPED: &[&str] = &[
    "target",
    ".git",
    ".harness",
    ".artifacts",
    ".worktrees",
    ".claude/worktrees",
];

/// Folder names the walker never enters at any depth: package-manager installs and
/// interpreter caches of the language packs, which hold other projects' files.
pub const SKIPPED_NAMES: &[&str] = &["node_modules", ".venv", "__pycache__"];

/// The files under `root` whose path, relative to `root` with `/` between parts, matches one
/// of `globs`. The paths come back relative to `root` and sorted. No glob matches nothing.
///
/// A glob supports `*` (any run of characters inside one part), `?` (one character inside one
/// part), `**` as a whole part and literal text. A `**` matches any number of parts, none
/// included, except at the end of a glob, where it needs at least one, so `docs/**` does not
/// match `docs`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when a folder cannot be read.
pub fn files(root: &Path, globs: &[&str]) -> Result<Vec<PathBuf>, HarnessError> {
    let patterns: Vec<Vec<&str>> = globs.iter().map(|glob| glob.split('/').collect()).collect();
    let mut found = Vec::new();
    let mut pending = vec![PathBuf::new()];
    while let Some(relative) = pending.pop() {
        let folder = root.join(&relative);
        let entries = std::fs::read_dir(&folder).map_err(|error| unreadable(&folder, &error))?;
        for entry in entries {
            let entry = entry.map_err(|error| unreadable(&folder, &error))?;
            let kind = entry
                .file_type()
                .map_err(|error| unreadable(&entry.path(), &error))?;
            let name = entry.file_name();
            let path = relative.join(&name);
            let skipped = SKIPPED.iter().any(|skip| path == Path::new(skip))
                || SKIPPED_NAMES.iter().any(|skip| name == *skip)
                || (name == "target" && folder.join("Cargo.toml").is_file())
                || (kind.is_dir() && is_cache(&folder.join(&name)))
                || (kind.is_dir() && is_project(&folder.join(&name)));
            if kind.is_dir() && !skipped {
                pending.push(path);
            } else if kind.is_file() && matches_any(&patterns, &path) {
                found.push(path);
            }
        }
    }
    found.sort();
    Ok(found)
}

/// The file that marks a cache folder (<https://bford.info/cachedir/>). Cargo writes it into
/// every `target/`, so a crate's build folder below the root, such as `runner/target/` in a
/// monorepo, is skipped like the root `target/`.
pub const CACHE_TAG: &str = "CACHEDIR.TAG";

/// True when `folder` holds a [`CACHE_TAG`] file.
#[must_use]
pub fn is_cache(folder: &Path) -> bool {
    folder.join(CACHE_TAG).is_file()
}

/// True when `folder` is the root of another project: it holds its own
/// `harness/project.toml`, such as a repo of a multi-repo folder, a test fixture, or the
/// `template/` folder of the template repo. Its files belong to that project's checks.
#[must_use]
pub fn is_project(folder: &Path) -> bool {
    folder.join("harness").join("project.toml").is_file()
}

fn unreadable(path: &Path, error: &std::io::Error) -> HarnessError {
    HarnessError::Environment {
        what: format!("cannot read {}: {error}", path.display()),
        install: "check the folder permissions".to_owned(),
    }
}

/// Use forward slashes for native separators. On Unix a backslash belongs to
/// the file name. Keep it inside that component when matching a glob.
pub(crate) fn path_text(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text.into_owned()
    }
}

fn matches_any(patterns: &[Vec<&str>], path: &Path) -> bool {
    let text = path_text(path);
    let parts: Vec<&str> = text.split('/').collect();
    patterns.iter().any(|pattern| match_parts(pattern, &parts))
}

/// True when `path` matches the glob `glob`, both with `/` between parts.
///
/// ```
/// use harness_runner::walk::glob_matches;
///
/// assert!(glob_matches("docs/**", "docs/plans/a.md"));
/// assert!(!glob_matches("docs/**", "docs"));
/// ```
#[must_use]
pub fn glob_matches(glob: &str, path: &str) -> bool {
    let pattern: Vec<&str> = glob.split('/').collect();
    let parts: Vec<&str> = path.split('/').collect();
    match_parts(&pattern, &parts)
}

/// True when a glob of `globs` matches `path` and no `!` glob excludes it.
///
/// ```
/// use harness_runner::walk::selects;
///
/// let globs = ["**".to_owned(), "!**/*.md".to_owned()];
/// assert!(selects(&globs, "src/a.py"));
/// assert!(!selects(&globs, "README.md"));
/// ```
#[must_use]
pub fn selects(globs: &[String], path: &str) -> bool {
    let excluded = |glob: &String| {
        glob.strip_prefix('!')
            .is_some_and(|glob| glob_matches(glob, path))
    };
    globs.iter().any(|glob| glob_matches(glob, path)) && !globs.iter().any(excluded)
}

fn match_parts(pattern: &[&str], parts: &[&str]) -> bool {
    match pattern.split_first() {
        None => parts.is_empty(),
        Some((&"**", [])) => !parts.is_empty(),
        Some((&"**", rest)) => (0..=parts.len()).any(|skip| {
            parts
                .get(skip..)
                .is_some_and(|tail| match_parts(rest, tail))
        }),
        Some((first, rest)) => parts.split_first().is_some_and(|(part, tail)| {
            match_part(first.as_bytes(), part.as_bytes()) && match_parts(rest, tail)
        }),
    }
}

/// Matches one part. `*` takes any run of bytes and `?` one character.
fn match_part(pattern: &[u8], text: &[u8]) -> bool {
    match pattern.split_first() {
        None => text.is_empty(),
        Some((b'*', rest)) => {
            (0..=text.len()).any(|skip| text.get(skip..).is_some_and(|tail| match_part(rest, tail)))
        }
        Some((b'?', rest)) => {
            let width = text.first().map_or(0, |byte| utf8_width(*byte));
            width > 0 && text.get(width..).is_some_and(|tail| match_part(rest, tail))
        }
        Some((byte, rest)) => text
            .split_first()
            .is_some_and(|(first, tail)| first == byte && match_part(rest, tail)),
    }
}

/// The byte length of the UTF-8 character that starts with `byte`.
fn utf8_width(byte: u8) -> usize {
    match byte {
        0xF0..=0xFF => 4,
        0xE0..=0xEF => 3,
        0xC0..=0xDF => 2,
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    #[cfg(unix)]
    #[test]
    fn only_a_native_separator_starts_a_new_path_component() {
        let fixture = Fixture::new("literal_unix_backslash");
        fixture.write(r"one\two", "flat");
        fixture.write("one/two", "nested");
        assert_eq!(
            files(fixture.root(), &["one?two"]).unwrap(),
            [PathBuf::from(r"one\two")]
        );
        assert_eq!(
            files(fixture.root(), &["one/*"]).unwrap(),
            [PathBuf::from("one/two")]
        );
    }

    /// A build folder below the root, tagged as a cache, is not walked.
    #[test]
    fn a_tagged_cache_folder_is_skipped() {
        let fixture = crate::fixture::Fixture::new("walk_skips_tagged_cache");
        fixture.write("unit/AGENTS.md", "# a\n");
        fixture.write(
            "unit/target/CACHEDIR.TAG",
            "Signature: 8a477f597d28d172789f06886806bc55\n",
        );
        fixture.write("unit/target/debug/AGENTS.md", "# b\n");
        fixture.write("unit/out/AGENTS.md", "# c\n");
        let found = files(fixture.root(), &["**/AGENTS.md"]).unwrap();
        assert_eq!(
            found,
            [
                PathBuf::from("unit/AGENTS.md"),
                PathBuf::from("unit/out/AGENTS.md")
            ]
        );
    }

    /// With a build folder elsewhere, Cargo writes no tag into it, and old test files stay there.
    #[test]
    fn the_build_folder_of_a_crate_is_skipped_without_a_tag() {
        let fixture = Fixture::new("walk_skips_crate_target");
        for path in ["unit/target/old", "unit/src/target", "docs/target"] {
            fixture.write(&format!("{path}/AGENTS.md"), "# a\n");
        }
        fixture.write("unit/Cargo.toml", "[package]\n");
        let found = files(fixture.root(), &["**/AGENTS.md"]).unwrap();
        assert_eq!(
            found,
            [
                PathBuf::from("docs/target/AGENTS.md"),
                PathBuf::from("unit/src/target/AGENTS.md")
            ]
        );
    }

    /// A folder with its own `harness/project.toml` is another project, so it is not walked.
    #[test]
    fn a_nested_project_is_skipped() {
        let fixture = crate::fixture::Fixture::new("walk_skips_nested_project");
        fixture.write("AGENTS.md", "# root\n");
        fixture.write("template/AGENTS.md", "# other\n");
        fixture.write("template/harness/project.toml", "version = 1\n");
        fixture.write("docs/AGENTS.md", "# nested\n");
        let found = files(fixture.root(), &["**/AGENTS.md"]).unwrap();
        assert_eq!(
            found,
            [PathBuf::from("AGENTS.md"), PathBuf::from("docs/AGENTS.md")]
        );
    }

    #[test]
    fn star_stays_inside_one_part() {
        assert!(glob_matches("*.rs", "lib.rs"));
        assert!(glob_matches("src/*.rs", "src/lib.rs"));
        assert!(!glob_matches("*.rs", "src/lib.rs"));
        assert!(glob_matches("a*b*c", "aXbYc"));
        assert!(!glob_matches("a*b", "aXc"));
    }

    #[test]
    fn double_star_spans_parts() {
        assert!(glob_matches("**/*.rs", "lib.rs"));
        assert!(glob_matches("**/*.rs", "crates/a/src/lib.rs"));
        assert!(glob_matches("docs/**", "docs/a/b.md"));
        assert!(glob_matches("docs/**/b.md", "docs/b.md"));
        assert!(!glob_matches("docs/**/b.md", "src/b.md"));
    }

    #[test]
    fn trailing_double_star_needs_one_part() {
        assert!(!glob_matches("docs/**", "docs"));
        assert!(glob_matches("docs/**", "docs/a.md"));
        assert!(glob_matches("docs/**", "docs/a/b.md"));
        assert!(glob_matches("**", "a.md"));
    }

    #[test]
    fn question_mark_takes_one_character() {
        assert!(glob_matches("a?.md", "ab.md"));
        assert!(glob_matches("a?.md", "aé.md"));
        assert!(!glob_matches("a?.md", "a.md"));
        assert!(!glob_matches("a?.md", "abc.md"));
        assert!(!glob_matches("a?b", "a/b"));
    }

    #[test]
    fn literal_parts_match_exactly() {
        assert!(glob_matches("Cargo.toml", "Cargo.toml"));
        assert!(!glob_matches("Cargo.toml", "xtask/Cargo.toml"));
        assert!(!glob_matches("Cargo.toml", "Cargo.tom"));
    }

    #[test]
    fn walks_matching_files_in_order() {
        let fixture = Fixture::new("walks_sorted_and_skips_folders");
        for path in [
            "b.md",
            "a.md",
            "docs/c.md",
            "docs/c.txt",
            "target/d.md",
            ".git/f.md",
            ".harness/g.md",
            ".artifacts/h.md",
            ".worktrees/i.md",
            ".claude/worktrees/agent-1/AGENTS.md",
        ] {
            fixture.write(path, "x\n");
        }
        let found = files(fixture.root(), &["**/*.md"]).unwrap();
        assert_eq!(
            found,
            [
                PathBuf::from("a.md"),
                PathBuf::from("b.md"),
                PathBuf::from("docs/c.md")
            ]
        );
        assert_eq!(files(fixture.root(), &[]).unwrap(), Vec::<PathBuf>::new());
    }

    #[test]
    fn skips_only_the_folders_at_the_root() {
        let fixture = Fixture::new("skips_only_the_folders_at_the_root");
        for path in [
            "target/a.md",
            ".git/b.md",
            "crates/x/src/target/c.md",
            "crates/x/.git/d.md",
            ".claude/worktrees/a/e.md",
            ".claude/rules/f.md",
            "crates/x/.claude/worktrees/g.md",
        ] {
            fixture.write(path, "x\n");
        }
        let found = files(fixture.root(), &["**/*.md"]).unwrap();
        assert_eq!(
            found,
            [
                PathBuf::from(".claude/rules/f.md"),
                PathBuf::from("crates/x/.claude/worktrees/g.md"),
                PathBuf::from("crates/x/.git/d.md"),
                PathBuf::from("crates/x/src/target/c.md")
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn never_follows_a_symlink() {
        let fixture = Fixture::new("never_follows_a_symlink");
        fixture.write("real/a.md", "x\n");
        std::os::unix::fs::symlink(fixture.root().join("real"), fixture.root().join("link"))
            .unwrap();
        std::os::unix::fs::symlink(
            fixture.root().join("real/a.md"),
            fixture.root().join("b.md"),
        )
        .unwrap();
        let found = files(fixture.root(), &["**/*.md"]).unwrap();
        assert_eq!(found, [PathBuf::from("real/a.md")]);
    }
}
