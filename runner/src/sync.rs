//! `harness sync` renders the generated files of design D-2 from `harness/project.toml` and
//! `harness/policy.toml`:
//!
//! - the managed section of `AGENTS.md`, filled from `harness/templates/AGENTS.md.in`
//!   (ruling R-13: placeholders are filled in the template's text; the block is never rebuilt);
//! - `CLAUDE.md` (its first line), `.claude/settings.json` (`permissions.allow`, `ask`, `deny`
//!   and the harness hook entries; every other key and hook stays);
//! - `.codex/config.toml` (a managed block of top-level keys), `.codex/hooks.json` (harness hook
//!   entries) and `.codex/rules/project.rules` (a managed block of prefix rules);
//! - with git: `.githooks/pre-commit` and `commit-msg`; with git and a forge: `CODEOWNERS`
//!   (a managed block) and the CI workflows (whole files).
//!
//! Each renderer takes the file's current text, so content outside the managed parts stays.
//! `--check` renders and compares, and the `generated-drift` check runs the same compare.

use std::path::{Path, PathBuf};

use crate::config::project::{FILE as PROJECT_FILE, Project};
use crate::exit::HarnessError;
use crate::policy::Policy;

pub mod agents_md;
pub mod ci;
pub mod codeowners;
pub mod codex;
pub mod hooks;
pub mod settings;

/// The template text of the `AGENTS.md` managed section, installed by `init`.
pub const AGENTS_TEMPLATE: &str = "harness/templates/AGENTS.md.in";

/// The start marker of a managed block in a file with `#` comments.
pub const HASH_START: &str = "# harness:managed:start";
/// The end marker of a managed block in a file with `#` comments.
pub const HASH_END: &str = "# harness:managed:end";

/// One generated file: its path under the root and the text `sync` writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    /// The path, relative to the root, with `/` between parts.
    pub path: String,
    /// The full text.
    pub text: String,
    /// True for a file that must be executable.
    pub executable: bool,
}

/// What the renderers read.
#[derive(Debug)]
pub struct Inputs<'a> {
    /// The project root.
    pub root: &'a Path,
    /// `harness/project.toml`.
    pub project: &'a Project,
    /// The same file as a raw table, for the placeholders.
    pub raw: &'a toml::Table,
    /// `harness/policy.toml`.
    pub policy: &'a Policy,
    /// True when the project uses git.
    pub git: bool,
}

impl Inputs<'_> {
    /// The default branch.
    #[must_use]
    pub fn default_branch(&self) -> &str {
        self.project
            .workspace
            .default_branch
            .as_deref()
            .unwrap_or("main")
    }

    /// The packs the project lists, with `core`.
    #[must_use]
    pub fn packs(&self) -> Vec<String> {
        let mut packs = self.project.project.packs.clone();
        for unit in &self.project.units {
            packs.extend(unit.packs.iter().cloned());
        }
        packs.sort();
        packs.dedup();
        packs
    }

    /// The current text of `path`, or `None`.
    #[must_use]
    pub fn current(&self, path: &str) -> Option<String> {
        std::fs::read_to_string(self.root.join(path)).ok()
    }

    /// True when `sync` writes the files of `agent`.
    #[must_use]
    pub fn has_agent(&self, agent: &str) -> bool {
        self.project.agents.tools.iter().any(|name| name == agent)
    }
}

/// Every generated file of the project at `root`, rendered against its current text.
///
/// # Errors
///
/// Returns [`HarnessError::Config`] for a missing or invalid `project.toml` or
/// `policy.toml`, or a placeholder the project file lacks.
pub fn render(root: &Path) -> Result<Vec<Output>, HarnessError> {
    let path = root.join(PROJECT_FILE);
    let text = crate::config::read(&path)?;
    let project = Project::parse(&text, &path)?;
    let raw: toml::Table = crate::config::parse_toml(&text, &path)?;
    let policy = Policy::load(root)?;
    let git = crate::vcs::is_git(root, &project);
    let inputs = Inputs {
        root,
        project: &project,
        raw: &raw,
        policy: &policy,
        git,
    };
    render_with(&inputs)
}

/// [`render`] from loaded inputs.
///
/// # Errors
///
/// Returns [`HarnessError::Config`] for a placeholder the project file lacks.
pub fn render_with(inputs: &Inputs<'_>) -> Result<Vec<Output>, HarnessError> {
    let mut out = Vec::new();
    out.extend(agents_md::render(inputs)?);
    if inputs.has_agent("claude") {
        out.push(settings::render(inputs)?);
    }
    if inputs.has_agent("codex") {
        out.extend(codex::render(inputs)?);
    }
    if inputs.git {
        out.extend(hooks::git_hooks(inputs));
        if inputs.project.forge.kind == "github" {
            out.push(codeowners::render(inputs));
            out.extend(ci::render(inputs));
        }
    }
    Ok(out)
}

/// The paths among `outputs` whose file differs from the rendered text, or is missing.
#[must_use]
pub fn drift(root: &Path, outputs: &[Output]) -> Vec<String> {
    outputs
        .iter()
        .filter(|output| {
            std::fs::read_to_string(root.join(&output.path))
                .ok()
                .as_deref()
                != Some(output.text.as_str())
        })
        .map(|output| output.path.clone())
        .collect()
}

/// Writes each output that differs, and sets the executable bit where one is needed.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when a file cannot be written.
pub fn write(root: &Path, outputs: &[Output]) -> Result<Vec<String>, HarnessError> {
    let changed = drift(root, outputs);
    for output in outputs {
        let path = root.join(&output.path);
        if changed.contains(&output.path) {
            write_file(&path, &output.text)?;
        }
        if output.executable {
            make_executable(&path)?;
        }
    }
    Ok(changed)
}

/// Writes `text` to `path`, making its folder first.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when the folder or file cannot be written.
pub fn write_file(path: &Path, text: &str) -> Result<(), HarnessError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| unwritable(parent, &error))?;
    }
    std::fs::write(path, text).map_err(|error| unwritable(path, &error))
}

fn unwritable(path: &Path, error: &std::io::Error) -> HarnessError {
    HarnessError::Environment {
        what: format!("cannot write {}: {error}", path.display()),
        install: "check the folder permissions".to_owned(),
    }
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<(), HarnessError> {
    use std::os::unix::fs::PermissionsExt;
    let meta = std::fs::metadata(path).map_err(|error| unwritable(path, &error))?;
    let mut permissions = meta.permissions();
    if permissions.mode() & 0o111 != 0o111 {
        permissions.set_mode(permissions.mode() | 0o755);
        std::fs::set_permissions(path, permissions).map_err(|error| unwritable(path, &error))?;
    }
    Ok(())
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) -> Result<(), HarnessError> {
    Ok(())
}

/// `text` with each `{{name}}` filled: `runner` is `[project] runner`; any other name is a
/// dotted key path into `raw`, whose value is a string, number or bool.
///
/// # Errors
///
/// Returns [`HarnessError::Config`] naming a placeholder the project file lacks.
pub fn fill(text: &str, raw: &toml::Table, runner: &str) -> Result<String, HarnessError> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        out.push_str(rest.get(..start).unwrap_or_default());
        let after = rest.get(start + 2..).unwrap_or_default();
        let Some(end) = after.find("}}") else {
            out.push_str(rest.get(start..).unwrap_or_default());
            return Ok(out);
        };
        let name = after.get(..end).unwrap_or_default().trim();
        out.push_str(&lookup(name, raw, runner)?);
        rest = after.get(end + 2..).unwrap_or_default();
    }
    out.push_str(rest);
    Ok(out)
}

fn lookup(name: &str, raw: &toml::Table, runner: &str) -> Result<String, HarnessError> {
    if name == "runner" {
        return Ok(runner.to_owned());
    }
    let mut value: Option<&toml::Value> = None;
    let mut table = Some(raw);
    for part in name.split('.') {
        value = table.and_then(|current| current.get(part));
        table = value.and_then(toml::Value::as_table);
    }
    match value {
        Some(toml::Value::String(text)) => Ok(text.clone()),
        Some(toml::Value::Integer(number)) => Ok(number.to_string()),
        Some(toml::Value::Boolean(flag)) => Ok(flag.to_string()),
        _ => Err(HarnessError::Config {
            path: PathBuf::from(PROJECT_FILE),
            line: None,
            message: format!(
                "placeholder `{{{{{name}}}}}` names no string, number or bool in the project file"
            ),
        }),
    }
}

/// `current` with the block between `start` and `end` (marker lines included) replaced by
/// `block`, which holds its own markers. With no markers in `current`, `block` goes first and
/// `current` follows it; with no `current`, the result is `block`.
#[must_use]
pub fn replace_block(current: Option<&str>, block: &str, start: &str, end: &str) -> String {
    let Some(current) = current else {
        return block.to_owned();
    };
    let found = current.find(start).and_then(|begin| {
        current
            .get(begin..)
            .and_then(|tail| tail.find(end))
            .map(|offset| (begin, begin + offset + end.len()))
    });
    match found {
        Some((begin, stop)) => {
            let stop = if current.get(stop..stop + 1) == Some("\n") {
                stop + 1
            } else {
                stop
            };
            format!(
                "{}{block}{}",
                current.get(..begin).unwrap_or_default(),
                current.get(stop..).unwrap_or_default()
            )
        }
        None if current.trim().is_empty() => block.to_owned(),
        None => format!("{block}\n{current}"),
    }
}

/// The hook command of `name`, in the form harness.md section 5.1 gives: run from the main
/// checkout with git, from the hook's folder without.
#[must_use]
pub fn hook_command(inputs: &Inputs<'_>, name: &str) -> String {
    let runner = &inputs.project.project.runner;
    if inputs.git {
        format!(
            "cd \"$(git rev-parse --path-format=absolute --git-common-dir)/..\" && {runner} hook {name}"
        )
    } else {
        format!("{runner} hook {name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_reads_dotted_keys_and_the_runner() {
        let raw: toml::Table =
            toml::from_str("[project]\nname = \"demo\"\n[workspace]\ndefault_branch = \"trunk\"\n")
                .unwrap();
        assert_eq!(
            fill(
                "# {{project.name}} on `{{workspace.default_branch}}`: {{runner}} verify",
                &raw,
                "harness"
            )
            .unwrap(),
            "# demo on `trunk`: harness verify"
        );
        fill("{{project.missing}}", &raw, "h").unwrap_err();
    }

    #[test]
    fn replace_block_keeps_the_text_outside_the_markers() {
        let block = "# harness:managed:start\nnew\n# harness:managed:end\n";
        let current = "top\n# harness:managed:start\nold\n# harness:managed:end\nmine\n";
        assert_eq!(
            replace_block(Some(current), block, HASH_START, HASH_END),
            "top\n# harness:managed:start\nnew\n# harness:managed:end\nmine\n"
        );
        assert_eq!(
            replace_block(Some("mine\n"), block, HASH_START, HASH_END),
            format!("{block}\nmine\n")
        );
        assert_eq!(replace_block(None, block, HASH_START, HASH_END), block);
    }
}
