//! The `uses` key of a gate step: whether the project uses what the step runs, such as a
//! linter's config file or a script of `package.json`.
//!
//! An entry is a file glob in the step's folder (`eslint.config.*`), or `<file>#<key>`: a
//! dotted key that a JSON or TOML file sets (`package.json#scripts.lint`,
//! `pyproject.toml#tool.mypy`). With `=<text>` the key must hold that text, and a last part `*`
//! is any key there (`package.json#scripts.*=prettier`). The step runs when one plain entry holds. An entry that starts
//! with `!` names what another step of the pack covers: when it holds, this step is not planned.

use std::path::Path;

use crate::config::gates::Step;
use crate::exit::HarnessError;
use crate::git;

/// Why a step that the project does not use is left out.
pub const NOT_SET_UP: &str = "not set up in this project";

/// How the reason starts for a step that ran before the change and that the change stops for good,
/// although the step is still in the file.
pub const SWITCHED_OFF: &str = "this change switches it off";

/// Whether the project uses a step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Uses {
    /// It does, or the step has no `uses` key.
    Yes,
    /// It does not; the text is the reason the row prints.
    No(String),
    /// Another step covers it.
    Covered,
}

/// Whether the project at `root` uses `step`.
#[must_use]
pub fn uses(root: &Path, step: &Step) -> Uses {
    let folder = step
        .dir
        .as_ref()
        .map_or_else(|| root.to_path_buf(), |dir| root.join(dir));
    let holds = |entry: &str| match entry.split_once('#') {
        Some((file, key)) => {
            std::fs::read_to_string(folder.join(file)).is_ok_and(|text| has_key(file, &text, key))
        }
        None => std::fs::read_dir(&folder).is_ok_and(|entries| {
            entries.flatten().any(|found| {
                found.path().is_file() && is_named(entry, &found.file_name().to_string_lossy())
            })
        }),
    };
    let (not, plain): (Vec<&str>, Vec<&str>) = step
        .uses
        .iter()
        .map(String::as_str)
        .partition(|entry| entry.starts_with('!'));
    if not.iter().any(|entry| holds(entry.trim_start_matches('!'))) {
        return Uses::Covered;
    }
    if plain.is_empty() || plain.iter().any(|entry| holds(entry)) {
        return Uses::Yes;
    }
    Uses::No(format!(
        "{NOT_SET_UP}; to turn it on, add {}",
        plain.join(" or ")
    ))
}

/// The entries of `uses` that held in the folder `dir` at the commit `base`, joined with
/// `and`; `None` when none did, when another step covered it there, or when `base` is no
/// commit, as in a first run. For a step that the working tree has nothing for.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run.
pub fn lost(
    root: &Path,
    base: &str,
    dir: Option<&str>,
    uses: &[String],
) -> Result<Option<String>, HarnessError> {
    if uses.is_empty() || git::commit_of(root, base)?.is_none() {
        return Ok(None);
    }
    let dir = dir.map_or("", |dir| dir.trim_matches('/'));
    let folder = Path::new(if dir == "." { "" } else { dir });
    let files = git::files_at(root, base)?;
    let mut held = Vec::new();
    for entry in uses {
        let name = entry.trim_start_matches('!');
        let holds = match name.split_once('#') {
            Some((file, key)) => {
                let path = crate::walk::path_text(&folder.join(file));
                git::show(root, base, &path)?.is_some_and(|text| has_key(file, &text, key))
            }
            None => files.iter().any(|path| {
                path.parent() == Some(folder)
                    && path
                        .file_name()
                        .is_some_and(|found| is_named(name, &found.to_string_lossy()))
            }),
        };
        if holds && name.len() < entry.len() {
            return Ok(None);
        }
        if holds {
            held.push(crate::walk::path_text(&folder.join(name)));
        }
    }
    Ok((!held.is_empty()).then(|| held.join(" and ")))
}

/// True when the glob `entry` matches the file name `name`.
fn is_named(entry: &str, name: &str) -> bool {
    crate::walk::glob_matches(entry, name)
}

/// True when the JSON or TOML `text` of `file` sets the dotted `key`, and not to an empty list
/// or a script that does nothing. JSON may hold comments, as `tsconfig.json` does.
fn has_key(file: &str, text: &str, key: &str) -> bool {
    let json: Option<serde_json::Value> = if Path::new(file)
        .extension()
        .is_some_and(|extension| extension == "json")
    {
        serde_json::from_str(text)
            .or_else(|_| serde_json::from_str(&plain_json(text)))
            .ok()
    } else {
        toml::from_str(text).ok()
    };
    let (path, holds) = key
        .split_once('=')
        .map_or((key, None), |(before, after)| (before, Some(after)));
    let is_set = |value: &serde_json::Value| {
        !value.as_array().is_some_and(Vec::is_empty)
            && !value.as_str().is_some_and(is_no_op)
            && holds.is_none_or(|holds| value.as_str().is_some_and(|found| found.contains(holds)))
    };
    let at = |dotted: &str| {
        json.as_ref()
            .and_then(|value| value.pointer(&format!("/{}", dotted.replace('.', "/"))))
    };
    match path.strip_suffix(".*") {
        Some(parent) => at(parent)
            .and_then(serde_json::Value::as_object)
            .is_some_and(|table| table.values().any(is_set)),
        None => at(path).is_some_and(is_set),
    }
}

/// The JSON `text` with no comment and no comma before a closing bracket.
fn plain_json(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(next) = rest.chars().next() {
        let length = if next == '"' {
            string_length(rest)
        } else if rest.starts_with("//") {
            rest = rest.find('\n').map_or("", |end| rest.split_at(end).1);
            continue;
        } else if rest.starts_with("/*") {
            rest = rest.split_once("*/").map_or("", |(_, after)| after);
            continue;
        } else {
            next.len_utf8()
        };
        if matches!(next, '}' | ']') {
            let kept = out.trim_end();
            out.truncate(kept.strip_suffix(',').unwrap_or(kept).len());
        }
        let (taken, after) = rest.split_at(length);
        out.push_str(taken);
        rest = after;
    }
    out
}

/// The bytes of the JSON string that `text` starts with, its quotes included.
fn string_length(text: &str) -> usize {
    let mut escaped = false;
    for (at, found) in text.char_indices().skip(1) {
        match found {
            '"' if !escaped => return at.saturating_add(1),
            '\\' => escaped = !escaped,
            _ => escaped = false,
        }
    }
    text.len()
}

/// True for a script that plainly checks nothing: an empty one, npm's `test` placeholder, a
/// lone `true`, `:`, `exit 0` or `echo`, and one that ends by hiding its failure. Any other
/// script is taken at its word.
fn is_no_op(script: &str) -> bool {
    let script = script.trim();
    let chained = script.contains(['&', '|', ';']);
    ["", "true", ":", "exit 0"].contains(&script)
        || (!chained && (script == "echo" || script.starts_with("echo ")))
        || script.contains("no test specified")
        || ["true", ":", "exit 0"].iter().any(|end| {
            script.ends_with(&format!("|| {end}")) || script.ends_with(&format!("; {end}"))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::gates::GatesFile;
    use crate::fixture::Fixture;

    fn step(uses: &str) -> Step {
        let text = format!(
            "version = 1\n[repo]\ndefault_branch = \"main\"\n[[fast]]\nid = \"s\"\n\
             program = \"p\"\ntimeout_s = 9\ndir = \"app\"\nuses = {uses}\n"
        );
        GatesFile::from_toml(&text).unwrap().fast.pop().unwrap()
    }

    #[test]
    fn a_step_runs_when_its_file_or_key_is_there() {
        let fixture = Fixture::new("uses_file_or_key");
        fixture.write("app/eslint.config.mjs", "");
        fixture.write("app/package.json", r#"{"scripts":{"lint":"x"}}"#);
        fixture.write("app/pyproject.toml", "[tool.mypy]\n");
        for uses_text in [
            "[]",
            "['eslint.config.*']",
            "['nope', 'package.json#scripts.lint']",
            "['pyproject.toml#tool.mypy']",
            "['!nope']",
        ] {
            assert_eq!(
                uses(fixture.root(), &step(uses_text)),
                Uses::Yes,
                "{uses_text}"
            );
        }
        let Uses::No(reason) = uses(
            fixture.root(),
            &step("['tsconfig.json', 'package.json#scripts.test']"),
        ) else {
            panic!("the step has nothing to run");
        };
        assert!(
            reason.contains("tsconfig.json or package.json#scripts.test"),
            "{reason}"
        );
        assert_eq!(
            uses(
                fixture.root(),
                &step("['eslint.config.*', '!package.json#scripts.lint']")
            ),
            Uses::Covered
        );
    }

    /// `tsconfig.json` may hold comments and commas that JSON does not.
    #[test]
    fn a_key_of_a_commented_file_holds() {
        let text = "{\n  // a \"note\" /*\n  \"files\": [], /* x */ \"a\": \"// \\\" ,]\",\n  \
                    \"references\": [{ \"path\": \"./app\" },],\n}\n";
        assert!(has_key("tsconfig.json", text, "references"));
        assert!(has_key("tsconfig.json", text, "a=// \" ,]"));
        assert!(!has_key("tsconfig.json", text, "files"));
        assert!(!has_key("tsconfig.json", "{ /* ", "files"));
    }

    #[test]
    fn a_key_may_have_to_hold_a_text() {
        let text = r#"{"scripts":{"fix":"prettier --write .","lint":"eslint ."}}"#;
        assert!(has_key("package.json", text, "scripts.*=prettier"));
        assert!(has_key("package.json", text, "scripts.lint=eslint"));
        assert!(!has_key("package.json", text, "scripts.*=biome"));
        assert!(!has_key("package.json", text, "scripts.lint=prettier"));
    }

    /// A broken file and npm's own `exit 1` placeholder set nothing.
    #[test]
    fn a_placeholder_script_or_a_broken_file_is_not_use() {
        let fixture = Fixture::new("uses_placeholder");
        for text in [
            r#"{"scripts":{"test":"echo \"Error: no test specified\" && exit 1"}}"#,
            "{",
        ] {
            fixture.write("app/package.json", text);
            let found = uses(fixture.root(), &step("['package.json#scripts.test']"));
            assert!(matches!(found, Uses::No(_)), "{text}: {found:?}");
        }
    }
}
