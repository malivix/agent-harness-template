//! `CODEOWNERS` from the protected groups and the critical list of `harness/policy.toml`, with
//! the compiled-in critical floor: one line per path, naming `[owner] login`, inside a managed block. A path with no `/` but a
//! leading `*` matches at any depth; any other path is anchored at the root.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::{HASH_END, HASH_START, Inputs, Output, replace_block};
use crate::checks::protected_diff::core_globs;
use crate::exit::HarnessError;
use crate::github::CodeOwners;

/// The rendered file at the first `[forge] codeowners` path.
///
/// # Errors
///
/// Returns the error of [`Inputs::current`].
pub fn render(inputs: &Inputs<'_>) -> Result<Output, HarnessError> {
    render_for(inputs, &inputs.project.harness.crate_dir)
}

/// The first `[forge] codeowners` path.
pub(super) fn path(project: &crate::config::project::Project) -> String {
    let first = project.forge.codeowners.first().cloned();
    first.unwrap_or_else(|| ".github/CODEOWNERS".to_owned())
}

pub(super) fn render_for(inputs: &Inputs<'_>, crate_dir: &str) -> Result<Output, HarnessError> {
    let path = path(inputs.project);
    let current = inputs.current(&path)?;
    // A line with no owner leaves its path unowned.
    let owner = inputs
        .project
        .owner
        .login()
        .map_or_else(String::new, |login| format!(" @{login}"));
    let packs = inputs.packs();
    let mut lines = vec![
        HASH_START.to_owned(),
        "# Written by `harness sync` from harness/policy.toml [[protected]] and [critical]."
            .to_owned(),
    ];
    let mut seen = BTreeSet::new();
    let groups = inputs.policy.protected.iter().filter(|group| {
        group
            .pack
            .as_ref()
            .is_none_or(|pack| packs.iter().any(|have| have == pack))
    });
    for group in groups {
        lines.push(format!("# {}: {}", group.id, group.reason));
        for glob in &group.paths {
            let pattern = anchor(glob);
            if seen.insert(pattern.clone()) {
                lines.push(format!("{pattern}{owner}"));
            }
        }
    }
    let critical = critical_paths(inputs, crate_dir);
    if !critical.is_empty() {
        lines.push("# critical paths for review".to_owned());
        for glob in critical {
            let pattern = anchor(&glob);
            if seen.insert(pattern.clone()) {
                lines.push(format!("{pattern}{owner}"));
            }
        }
    }
    lines.push(HASH_END.to_owned());
    let block = format!("{}\n", lines.join("\n"));
    // The last matching line wins, so a new block goes below the project's own lines.
    let own = current
        .as_deref()
        .filter(|text| !text.contains(HASH_START) && !text.trim().is_empty());
    let text = own.map_or_else(
        || replace_block(current.as_deref(), &block, HASH_START, HASH_END),
        |own| format!("{}\n\n{block}", own.trim_end()),
    );
    Ok(Output {
        text,
        path,
        whole: false,
    })
}

/// Names each line below the managed block that takes a protected path away from the owner: the last
/// line that fits decides. `None` without such a line. `outputs` has the file as sync writes it, with
/// the lines of the project around the block.
///
/// # Errors
///
/// Returns the error of Git for the list of files.
pub(crate) fn taken_away(root: &Path, outputs: &[Output]) -> Result<Option<String>, HarnessError> {
    let mut files = outputs.iter();
    let output = files.find(|output| Path::new(&output.path).ends_with("CODEOWNERS"));
    let parts = output.and_then(|output| {
        let (_, rest) = output.text.split_once(HASH_START)?;
        let (block, below) = rest.split_once(HASH_END)?;
        Some((&output.path, block, below))
    });
    let Some((file, block, below)) = parts else {
        return Ok(None);
    };
    let rules = below
        .lines()
        .map(|line| (line.trim(), CodeOwners::parse(line)));
    let own: Vec<(&str, CodeOwners)> = rules.filter(|(_, rule)| !rule.is_empty()).collect();
    // Most projects have none, and then nothing is listed.
    if own.is_empty() {
        return Ok(None);
    }
    let managed = CodeOwners::parse(block);
    let mut taken: Vec<(Vec<PathBuf>, String)> = vec![(Vec::new(), String::new()); own.len()];
    for path in protected_paths(root, block)? {
        // A folder stands for each file in it.
        let is_folder = path.as_os_str().as_encoded_bytes().ends_with(b"/");
        let probe = if is_folder {
            path.join("x")
        } else {
            path.clone()
        };
        let Some(owner) = managed.owners_of(&probe).into_iter().next() else {
            continue;
        };
        let last = own.iter().rposition(|(_, rule)| rule.names(&probe));
        let keeps = |at: usize| {
            let owners = own[at].1.owners_of(&probe);
            owners.iter().any(|name| name.eq_ignore_ascii_case(&owner))
        };
        if let Some(at) = last.filter(|&at| !keeps(at)) {
            taken[at].0.push(path);
            taken[at].1 = owner;
        }
    }
    let mut lines = Vec::new();
    for ((line, _), (paths, owner)) in own.iter().zip(&taken) {
        let Some(first) = paths.first() else { continue };
        let more = match paths.len() {
            1 => String::new(),
            all => format!(" and {} more", all - 1),
        };
        let first = first.display();
        lines.push(format!(
            "`{line}` in {file} takes {first}{more} from @{owner}"
        ));
    }
    if lines.is_empty() {
        return Ok(None);
    }
    let it = if lines.len() == 1 { "it" } else { "them" };
    Ok(Some(format!(
        "{}: the last line that fits decides. Move {it} above the block of `harness sync`",
        lines.join("; ")
    )))
}

/// The files of the project, and each path that `block` names: it is protected before a file is
/// there. A folder ends with `/`.
fn protected_paths(root: &Path, block: &str) -> Result<BTreeSet<PathBuf>, HarnessError> {
    let mut paths = if root.join(".git").exists() {
        crate::git::tracked_files(root)?
    } else {
        BTreeSet::new()
    };
    let patterns = block.lines().filter_map(|line| line.strip_prefix('/'));
    let patterns = patterns.filter_map(|line| line.split_whitespace().next());
    let plain = patterns.map(|pattern| pattern.trim_end_matches("**"));
    paths.extend(plain.filter(|path| !path.contains('*')).map(PathBuf::from));
    Ok(paths)
}

/// The Cargo files of [`core_globs`]. A project with neither the rust pack nor a harness crate
/// has none to own.
const CARGO: &[&str] = &["Cargo.toml", "Cargo.lock", ".cargo/config.toml"];

/// The `[critical] paths` of the policy, then each core path of `protected-diff` the table
/// lacks ([`core_globs`]: the compiled-in floor and the build inputs). A deleted or shortened
/// table still leaves their owners, so `protected-diff` can find an owner to approve each
/// critical change.
fn critical_paths(inputs: &Inputs<'_>, crate_dir: &str) -> Vec<String> {
    let mut paths = table_paths(inputs.policy.critical.as_ref());
    // Every core path `protected-diff` reads, the policy's `[core] paths` among them, so each
    // one has an owner who can approve it.
    let extra = table_paths(inputs.policy.core.as_ref());
    let cargo = !crate_dir.is_empty() || inputs.packs().iter().any(|pack| pack == "rust");
    for glob in core_globs(crate_dir, &extra) {
        let wanted = cargo || extra.contains(&glob) || !CARGO.contains(&glob.as_str());
        if wanted && !paths.contains(&glob) {
            paths.push(glob);
        }
    }
    paths
}

/// The string items of a policy table's `paths` array; none when the table or key is missing.
fn table_paths(table: Option<&toml::Table>) -> Vec<String> {
    table
        .and_then(|table| table.get("paths"))
        .and_then(toml::Value::as_array)
        .map_or_else(Vec::new, |items| {
            items
                .iter()
                .filter_map(toml::Value::as_str)
                .map(str::to_owned)
                .collect()
        })
}

/// The CODEOWNERS pattern of a policy glob.
fn anchor(glob: &str) -> String {
    if glob.starts_with('*') || glob.starts_with('/') {
        glob.to_owned()
    } else {
        format!("/{glob}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_paths_are_anchored_and_star_paths_float() {
        assert_eq!(anchor("AGENTS.md"), "/AGENTS.md");
        assert_eq!(anchor("**/tests/**"), "**/tests/**");
        assert_eq!(anchor("*.snap"), "*.snap");
        assert_eq!(anchor("harness/**"), "/harness/**");
    }

    /// With one account, a code-owner rule on tests or on Cargo files the project lacks would
    /// stop every merge.
    #[test]
    fn a_project_without_rust_owns_no_tests_and_no_cargo_files() {
        let raw = toml::Table::new();
        let text = include_str!("../../../template/harness/policy.toml");
        let policy = crate::policy::Policy::parse(text, std::path::Path::new("p")).unwrap();
        let rendered = |packs: &[&str]| {
            let mut project = crate::config::project::Project::default();
            project.harness.crate_dir = String::new();
            project.project.packs = packs.iter().map(|pack| (*pack).to_owned()).collect();
            let inputs = Inputs {
                root: std::path::Path::new("."),
                project: &project,
                raw: &raw,
                policy: &policy,
                git: true,
            };
            render(&inputs).unwrap().text
        };
        let core = rendered(&["core"]);
        assert!(!core.contains("argo"), "{core}");
        assert!(!core.contains("tests/"), "{core}");
        assert!(!core.contains("*.snap"), "{core}");
        assert!(core.contains("/harness/**"), "{core}");
    }

    /// The compiled-in critical floor gets an owner even when the policy has no `[critical]`
    /// table, so `protected-diff` always has someone who can approve a critical change.
    #[test]
    fn the_critical_floor_has_an_owner_without_a_critical_table() {
        let mut project = crate::config::project::Project::default();
        project.owner.login = "me".to_owned();
        let raw = toml::Table::new();
        let mut table: toml::Table = include_str!("../../../template/harness/policy.toml")
            .parse()
            .unwrap();
        table.remove("critical");
        let text = toml::to_string(&table).unwrap();
        let policy = crate::policy::Policy::parse(&text, std::path::Path::new("p")).unwrap();
        let inputs = Inputs {
            root: std::path::Path::new("."),
            project: &project,
            raw: &raw,
            policy: &policy,
            git: true,
        };
        let rendered = render(&inputs).unwrap().text;
        assert!(!rendered.contains("never below T3"));
        for path in [
            "/harness/quality.toml",
            "/harness/tools.toml",
            "/.githooks/**",
            "/CODEOWNERS",
            "/.github/workflows/**",
            "/Cargo.lock",
        ] {
            assert!(
                rendered
                    .lines()
                    .any(|line| line.starts_with(&format!("{path} @"))),
                "{path} in {rendered}"
            );
        }
    }

    /// Every core path `protected-diff` reads has an owner: the policy's `[core] paths` and
    /// the harness crate's core files under `[harness] crate_dir`, as the template repo's
    /// own `runner/` has them.
    #[test]
    fn core_paths_of_the_policy_and_the_crate_have_an_owner() {
        let mut project = crate::config::project::Project::default();
        project.owner.login = "me".to_owned();
        project.harness.crate_dir = "runner".to_owned();
        let raw = toml::Table::new();
        let text = format!(
            "{}\n[core]\npaths = [\"packs/**\", \"template/harness/**\"]\n",
            include_str!("../../../template/harness/policy.toml")
        );
        let policy = crate::policy::Policy::parse(&text, std::path::Path::new("p")).unwrap();
        let inputs = Inputs {
            root: std::path::Path::new("."),
            project: &project,
            raw: &raw,
            policy: &policy,
            git: true,
        };
        let rendered = render(&inputs).unwrap().text;
        for path in [
            "/packs/**",
            "/template/harness/**",
            "/runner/src/verify/**",
            "/runner/Cargo.toml",
        ] {
            assert!(
                rendered
                    .lines()
                    .any(|line| line.starts_with(&format!("{path} @"))),
                "{path} in {rendered}"
            );
        }
    }
}
