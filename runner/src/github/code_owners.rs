//! The `CodeOwners` type of the `github` module, in its own file (CODE-13).

use std::path::{Component, Path};

/// The rules of a `.github/CODEOWNERS` file, read as GitHub reads them.
///
/// The last rule whose pattern matches a path names its owners. A pattern follows the
/// gitignore form that GitHub documents:
///
/// - A leading `/`, or a `/` inside the pattern, anchors it at the root. Otherwise it matches
///   at any depth.
/// - A trailing `/` matches every file under a folder of that name.
/// - `*` matches within one path part, and `**` matches any number of parts.
/// - A pattern also matches the files under a folder it names, unless its last part holds a
///   `*`. So `docs/*` owns `docs/a.md` and not `docs/b/c.md`, as GitHub documents.
///
/// Patterns match without regard to case, as the protected paths do. A `#` that starts a line
/// or follows white space starts a comment. Owners are user logins:
/// a team `@org/team` and an email address are left out, because a review names a user. A
/// path that no rule matches has no owner.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CodeOwners {
    rules: Vec<OwnerRule>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct OwnerRule {
    parts: Vec<String>,
    folder_only: bool,
    owners: Vec<String>,
}

impl CodeOwners {
    /// The rules of a `CODEOWNERS` text, in file order.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        Self {
            rules: text.lines().filter_map(rule).collect(),
        }
    }

    /// True without a rule.
    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// True when a rule matches `path`, also one that names no owner.
    #[must_use]
    pub(crate) fn names(&self, path: &Path) -> bool {
        self.rule_of(path).is_some()
    }

    /// The user logins that own `path`, a path relative to the root: those of the last rule
    /// that matches it. Empty when no rule matches, or when the path is not UTF-8.
    #[must_use]
    pub fn owners_of(&self, path: &Path) -> Vec<String> {
        self.rule_of(path)
            .map_or_else(Vec::new, |rule| rule.owners.clone())
    }

    fn rule_of(&self, path: &Path) -> Option<&OwnerRule> {
        let owned = parts_of(path)?;
        let folded: Vec<String> = owned.iter().map(|part| part.to_lowercase()).collect();
        let parts: Vec<&str> = folded.iter().map(String::as_str).collect();
        self.rules.iter().rev().find(|rule| rule.matches(&parts))
    }
}

impl OwnerRule {
    fn matches(&self, path: &[&str]) -> bool {
        let folders = 1..path.len();
        if self.folder_only {
            return folders
                .into_iter()
                .any(|end| parts_match(&self.parts, &path[..end]));
        }
        let last_wild = self.parts.last().is_some_and(|part| part.contains('*'));
        parts_match(&self.parts, path)
            || (!last_wild
                && folders
                    .into_iter()
                    .any(|end| parts_match(&self.parts, &path[..end])))
    }
}

/// The rule of one line, or `None` for a blank or comment line.
fn rule(line: &str) -> Option<OwnerRule> {
    let mut words = without_comment(line).split_whitespace();
    let pattern = words.next()?;
    let owners = words
        .filter_map(|owner| owner.strip_prefix('@'))
        .filter(|login| !login.is_empty() && !login.contains('/'))
        .map(str::to_owned)
        .collect();
    let folder_only = pattern.ends_with('/');
    let trimmed = pattern.trim_end_matches('/');
    let anchored = trimmed.starts_with('/') || trimmed.trim_start_matches('/').contains('/');
    let mut parts: Vec<String> = Vec::new();
    if !anchored {
        parts.push("**".to_owned());
    }
    parts.extend(
        trimmed
            .trim_start_matches('/')
            .split('/')
            .filter(|part| !part.is_empty())
            .map(str::to_lowercase),
    );
    Some(OwnerRule {
        parts,
        folder_only,
        owners,
    })
}

/// The line up to a `#` that starts it or follows white space.
fn without_comment(line: &str) -> &str {
    let mut previous = ' ';
    for (index, character) in line.char_indices() {
        if character == '#' && previous.is_whitespace() {
            return &line[..index];
        }
        previous = character;
    }
    line
}

/// The normal parts of a relative path, or `None` when one is not UTF-8 or not normal.
fn parts_of(path: &Path) -> Option<Vec<&str>> {
    path.components()
        .map(|component| match component {
            Component::Normal(part) => part.to_str(),
            Component::Prefix(_)
            | Component::RootDir
            | Component::CurDir
            | Component::ParentDir => None,
        })
        .collect()
}

/// True when the pattern parts match the path parts. `**` matches any number of parts.
fn parts_match(pattern: &[String], path: &[&str]) -> bool {
    match pattern.split_first() {
        None => path.is_empty(),
        Some((first, rest)) if first == "**" => {
            (0..=path.len()).any(|skip| parts_match(rest, &path[skip..]))
        }
        Some((first, rest)) => path
            .split_first()
            .is_some_and(|(part, tail)| part_match(first, part) && parts_match(rest, tail)),
    }
}

/// True when one pattern part, where `*` matches any run of characters, matches one path part.
fn part_match(pattern: &str, part: &str) -> bool {
    let mut pieces = pattern.split('*');
    let first = pieces.next().unwrap_or_default();
    let Some(mut rest) = part.strip_prefix(first) else {
        return false;
    };
    let pieces: Vec<&str> = pieces.collect();
    let Some((last, middle)) = pieces.split_last() else {
        return rest.is_empty();
    };
    for piece in middle {
        match rest.find(piece) {
            Some(at) => rest = &rest[at + piece.len()..],
            None => return false,
        }
    }
    rest.len() >= last.len() && rest.ends_with(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owners(text: &str, path: &str) -> Vec<String> {
        CodeOwners::parse(text).owners_of(Path::new(path))
    }

    #[test]
    fn last_matching_rule_wins() {
        let text = "* @owner\n/crates/foo/ @second\n";
        assert_eq!(owners(text, "harness/gates.toml"), ["owner"]);
        assert_eq!(owners(text, "crates/foo/src/lib.rs"), ["second"]);
        assert_eq!(owners(text, "crates/bar/src/lib.rs"), ["owner"]);
    }

    #[test]
    fn uncovered_path_has_no_owner() {
        let text = "/harness/ @owner\n";
        assert_eq!(owners(text, "crates/a/src/lib.rs"), Vec::<String>::new());
        assert_eq!(owners("", "harness/gates.toml"), Vec::<String>::new());
    }

    #[test]
    fn reads_github_pattern_forms() {
        let text = "*.js @js\ndocs/* @docs\napps/ @apps\n**/logs @logs\n/build/logs/ @build\n\
                    /scripts/ @scripts\n/apps/github\n";
        assert_eq!(owners(text, "src/a.js"), ["js"]);
        assert_eq!(owners(text, "docs/a.md"), ["docs"]);
        assert_eq!(owners(text, "docs/b/c.md"), Vec::<String>::new());
        assert_eq!(owners(text, "x/apps/y.rs"), ["apps"]);
        assert_eq!(owners(text, "deep/nested/logs/a.txt"), ["logs"]);
        assert_eq!(owners(text, "build/logs/a.txt"), ["build"]);
        assert_eq!(owners(text, "scripts/run.sh"), ["scripts"]);
        assert_eq!(owners(text, "x/scripts/run.sh"), Vec::<String>::new());
        assert_eq!(owners(text, "apps/github/a.rs"), Vec::<String>::new());
    }

    #[test]
    fn owner_lookup_ignores_case() {
        let text = "/harness/ @owner\n*.MD @docs\n";
        assert_eq!(owners(text, "Harness/gates.toml"), ["owner"]);
        assert_eq!(owners(text, "HARNESS/x/y.toml"), ["owner"]);
        assert_eq!(owners(text, "notes.md"), ["docs"]);
    }

    #[test]
    fn reads_user_owners_only() {
        let text = "# owners\n* @malivix @example-org/core dev@example.com # note\n\
                    /odd#name @other\n";
        assert_eq!(owners(text, "a.rs"), ["malivix"]);
        assert_eq!(owners(text, "odd#name"), ["other"]);
    }
}
