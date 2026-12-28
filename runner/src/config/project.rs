//! Reads `harness/project.toml`. A missing identity uses the public template defaults.
//! The default for `[paths] scratch` is `target` if no project file exists or the root
//! holds a `Cargo.toml`. Otherwise the default is `.harness/out`.
//!
//! The keys that feed a trust decision (`[commits]`, which the core `commits` check reads) are
//! read from the merge-base copy of the file, as `protected.toml` is; see
//! [`Project::load_trusted`].

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::exit::HarnessError;

mod extra;
pub use extra::{Ci, CiJob, Forge, Owner, TestList};

pub(crate) mod pins;
pub mod trusted;
pub(crate) mod unused;

/// The path of the file under the root.
pub const FILE: &str = "harness/project.toml";

/// The only variable that permits unpinned tools on a local run.
pub const ALLOW_UNPINNED: &str = "HARNESS_ALLOW_UNPINNED_TOOLS";

/// The defaults, for callers with no checkout to read, such as tests.
pub static DEFAULTS: std::sync::LazyLock<Project> = std::sync::LazyLock::new(Project::default);

/// The whole parsed `harness/project.toml`, with defaults for every missing key.
#[expect(
    clippy::struct_field_names,
    reason = "each field is the TOML table of the same name, `[project]` among them"
)]
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Project {
    /// Optional file version; 1 when given.
    pub version: Option<u32>,
    /// `[project]`.
    pub project: Identity,
    /// `[paths]`.
    pub paths: Paths,
    /// `[workspace]`.
    pub workspace: Workspace,
    /// `[[unit]]`: the units of a monorepo, and the packages of the `globs` provider.
    #[serde(rename = "unit")]
    pub units: Vec<Unit>,
    /// `[agents]`.
    pub agents: Agents,
    /// `[docs]`.
    pub docs: Docs,
    /// `[commits]`.
    pub commits: Commits,
    /// `[scope]`.
    pub scope: ScopeInputs,
    /// `[duplicates]`.
    pub duplicates: Duplicates,
    /// `[git]`.
    pub git: Git,
    /// `[harness]`.
    pub harness: HarnessCrate,
    /// `[doctor]`.
    pub doctor: Doctor,
    /// `[repo]`.
    pub repo: Repo,
    /// `[owner]`.
    pub owner: Owner,
    /// `[forge]`.
    pub forge: Forge,
    /// `[ci]`.
    pub ci: Ci,
    /// `[[test_list]]`: the test list commands of the `test-lists` check.
    pub test_list: Vec<TestList>,
}

/// `[project]`: the name, the packs and the runner.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Identity {
    /// The project name.
    pub name: String,
    /// The runner version the project pins. With an empty `[harness] crate_dir`, `doctor`
    /// reports a binary of another version and `verify --ci` refuses it.
    pub runner_version: Option<String>,
    /// One sentence that says what the project is.
    pub description: String,
    /// The command agents type to run the harness, as hints print it.
    pub runner: String,
    /// The language packs `init` and `upgrade` merge.
    pub packs: Vec<String>,
    /// The project licence expression (LIC-01).
    pub license: String,
}

impl Default for Identity {
    fn default() -> Self {
        Self {
            name: "example".to_owned(),
            runner_version: None,
            description: String::new(),
            runner: "harness".to_owned(),
            packs: Vec::new(),
            license: String::new(),
        }
    }
}

/// `[paths]`: where the harness keeps its scratch output.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Paths {
    /// The scratch folder of records and merge-base builds. `None` picks `target` in a
    /// cargo workspace, else `.harness/out`.
    pub scratch: Option<String>,
}

/// `[workspace]`: the layout and the version control system.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Workspace {
    /// The layout of the project.
    pub layout: Layout,
    /// The version control system. `None` means: git when the root is in a git checkout.
    pub vcs: Option<Vcs>,
    /// The default branch; `sync` renders it into the deny rules and the workflow.
    pub default_branch: Option<String>,
    /// A command `workon` runs in each new worktree, as a program and its arguments with no
    /// shell, such as a step that copies dependency builds. Empty means none (**Proposed**).
    pub workon_setup: Vec<String>,
}

/// The project layout (design D-4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Layout {
    /// A folder, often with no version control.
    Folder,
    /// One repository.
    #[default]
    Repo,
    /// One repository of several units.
    Monorepo,
    /// A folder of repositories.
    MultiRepo,
}

/// The version control system.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Vcs {
    /// git.
    Git,
    /// None: changed files come from the snapshot of the last green run.
    None,
}

/// One `[[unit]]` row.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unit {
    /// The unit name, which `{packages}` renders.
    pub name: String,
    /// The unit folder, relative to the root; a glob of its files with `**`, such as
    /// `services/api/**` or `libs/*/core/**`; or a folder glob without `**`, such as
    /// `services/*`, which names one package per matching folder (see
    /// [`crate::verify::packages`]). `{path}` renders the folder part before the first glob
    /// character.
    pub path: String,
    /// The language packs of the unit (design D-4); `init` and `upgrade` read them.
    #[serde(default)]
    pub packs: Vec<String>,
}

impl Unit {
    /// True when `path` holds a glob character.
    #[must_use]
    pub fn is_glob(&self) -> bool {
        self.path.contains(['*', '?'])
    }

    /// True when `path` is a folder glob: a glob without `**`, such as `services/*`. Each
    /// folder it matches is one package, named after the folder's last part.
    #[must_use]
    pub fn is_folder_glob(&self) -> bool {
        self.is_glob() && !self.path.contains("**")
    }

    /// The unit folder: the path, or the folder part of a glob before its first glob part.
    #[must_use]
    pub fn dir(&self) -> PathBuf {
        let literal: Vec<&str> = self
            .path
            .trim_end_matches('/')
            .split('/')
            .take_while(|part| !part.contains(['*', '?']))
            .collect();
        PathBuf::from(literal.join("/"))
    }

    /// True when the file `path`, relative to the root, belongs to the unit: it lies under the
    /// unit folder, matches the file glob, or lies under a folder the folder glob matches.
    #[must_use]
    pub fn owns(&self, path: &Path) -> bool {
        if self.is_folder_glob() {
            self.folder_of(path).is_some()
        } else if self.is_glob() {
            let text = crate::walk::path_text(path);
            crate::walk::glob_matches(&self.path, &text)
        } else {
            path.starts_with(self.path.trim_end_matches('/'))
        }
    }

    /// For a folder glob, the folder the glob matches that holds the file `path`; `None` for
    /// any other unit or a file outside every matching folder.
    #[must_use]
    pub fn folder_of(&self, path: &Path) -> Option<PathBuf> {
        if !self.is_folder_glob() {
            return None;
        }
        let glob = self.path.trim_end_matches('/');
        let text = crate::walk::path_text(path);
        let parts: Vec<&str> = text.split('/').collect();
        let mut prefix = String::new();
        // Only a strict prefix is a folder; the file itself is never a package.
        for part in parts.iter().take(parts.len().saturating_sub(1)) {
            if !prefix.is_empty() {
                prefix.push('/');
            }
            prefix.push_str(part);
            if crate::walk::glob_matches(glob, &prefix) {
                return Some(PathBuf::from(prefix));
            }
        }
        None
    }
}

/// One `##` section of the root agent map.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Section {
    /// The heading text.
    pub name: String,
    /// True when the section must be there.
    #[serde(default = "yes")]
    pub required: bool,
}

const fn yes() -> bool {
    true
}

/// `[agents]`: the agent map files and their limits.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Agents {
    /// The root agent map.
    pub root_map: String,
    /// The Claude file that imports the root map.
    pub claude_file: String,
    /// The first line of the Claude file.
    pub claude_import: String,
    /// The line limit of the root map and of the Claude file; 0 is none.
    pub max_lines: usize,
    /// The line limit of the `## Safety` section; 0 is none.
    pub max_safety_lines: usize,
    /// The line limit of every other agent map; 0 is none.
    pub max_nested_lines: usize,
    /// The `##` sections of the root map; each `required` one must be there.
    pub sections: Vec<Section>,
    /// The agents `sync` writes settings for: `claude`, `codex`.
    pub tools: Vec<String>,
    /// The agent-facing files; when set it replaces `[docs] agent_files`.
    pub agent_files: Option<Vec<String>>,
    /// The project's own deny rules, which `sync` adds to those of the policy in
    /// `.claude/settings.json`.
    pub own_deny: Vec<String>,
    /// The project's own ask rules, which `sync` adds in the same way.
    pub own_ask: Vec<String>,
}

impl Default for Agents {
    fn default() -> Self {
        Self {
            root_map: "AGENTS.md".to_owned(),
            claude_file: "CLAUDE.md".to_owned(),
            claude_import: "@AGENTS.md".to_owned(),
            max_lines: 0,
            max_safety_lines: 0,
            max_nested_lines: 0,
            sections: Vec::new(),
            tools: strings(&["claude", "codex"]),
            agent_files: None,
            own_deny: Vec::new(),
            own_ask: Vec::new(),
        }
    }
}

/// `[docs]`: the doc scope of `links`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Docs {
    /// The agent-facing files, which `agents-md` and `links` share.
    pub agent_files: Vec<String>,
    /// The doc globs `links` reads besides the agent files.
    pub link_scope: Vec<String>,
    /// The file extensions that make a backticked code span read as a repository path.
    pub path_extensions: Vec<String>,
    /// RES-02: months until a research note is due a recheck.
    pub research_recheck_months: u32,
    /// SEC-06: days a new dependency release waits.
    pub dependency_cooldown_days: u32,
}

impl Default for Docs {
    fn default() -> Self {
        Self {
            agent_files: strings(&[
                "**/AGENTS.md",
                "CLAUDE.md",
                ".agents/skills/**/*.md",
                ".claude/rules/**/*.md",
            ]),
            link_scope: strings(&[
                "docs/*.md",
                "docs/standards/**/*.md",
                "docs/runbooks/**/*.md",
                "docs/product/**/*.md",
                "docs/architecture/**/*.md",
                "docs/decisions/**/*.md",
                "docs/plans/**/*.md",
            ]),
            path_extensions: strings(&[".md", ".toml", ".rs", ".json", ".yml", ".yaml", ".sh"]),
            research_recheck_months: 6,
            dependency_cooldown_days: 7,
        }
    }
}

/// `[commits]`: the commit message policy (GIT-01, GIT-02, QM-91).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Commits {
    /// The longest header.
    pub max_header: usize,
    /// The commit types.
    pub types: Vec<String>,
    /// The trailers whose value has the word floor.
    pub checked_trailers: Vec<String>,
    /// The surface IDs an `Api-change:` value may name instead of a sentence.
    pub api_surfaces: Vec<String>,
    /// The folders a `Design:` path value may start with.
    pub design_folders: Vec<String>,
    /// The fewest words of a checked trailer value.
    pub trailer_min_words: usize,
    /// The values that say nothing on their own.
    pub trailer_blocklist: Vec<String>,
    /// The code paths a non-code commit type must not change.
    pub code_globs: Vec<String>,
    /// The commit types that must not change [`Self::code_globs`].
    pub non_code_types: Vec<String>,
    /// The trailer that discloses a weakened test.
    pub test_change_trailer: String,
    /// The trailer a commit that changes a harness path carries (ruling R-11), with a rule ID
    /// or a file as its value.
    pub harness_change_trailer: String,
    /// The harness paths: a commit that changes one needs [`Self::harness_change_trailer`].
    /// Empty, the default, turns the rule off.
    pub harness_change_globs: Vec<String>,
    /// The commit scopes; documentation for agents.
    pub scopes: Vec<String>,
}

impl Default for Commits {
    fn default() -> Self {
        Self {
            max_header: 72,
            types: strings(&[
                "feat", "fix", "chore", "docs", "refactor", "test", "perf", "ci", "build", "style",
                "revert",
            ]),
            checked_trailers: strings(&[
                "Test-change",
                "Fails-first",
                "Large-change",
                "Api-change",
                "No-test",
                "Urgent",
                "Design",
            ]),
            api_surfaces: strings(&[
                "cli",
                "envelope",
                "exit-codes",
                "error-codes",
                "config",
                "state",
                "api",
                "mcp",
                "sdk",
                "crates",
                "targets",
                "telemetry",
            ]),
            design_folders: strings(&["docs/plans/", "docs/decisions/"]),
            trailer_min_words: crate::trailers::MIN_WORDS,
            trailer_blocklist: strings(crate::trailers::BLOCKLIST),
            code_globs: strings(&["crates/*/src/**"]),
            non_code_types: strings(&["docs", "chore"]),
            test_change_trailer: "Test-change".to_owned(),
            harness_change_trailer: "Harness-change".to_owned(),
            harness_change_globs: Vec::new(),
            scopes: Vec::new(),
        }
    }
}

/// `[scope]`: which changed paths mark which packages.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ScopeInputs {
    /// Paths outside every package that mark every package.
    pub build_inputs: Vec<String>,
    /// Paths outside every package that mark only [`Self::harness_packages`].
    pub harness_inputs: Vec<String>,
    /// The packages whose tests read [`Self::harness_inputs`].
    pub harness_packages: Vec<String>,
}

impl Default for ScopeInputs {
    fn default() -> Self {
        Self {
            build_inputs: strings(crate::verify::crates::BUILD_INPUTS),
            harness_inputs: strings(crate::verify::crates::HARNESS_TEST_INPUTS),
            harness_packages: strings(crate::verify::crates::HARNESS_CRATES),
        }
    }
}

/// `[duplicates]`: the limits of the `duplicates` check (QM-22, R-385). A copy is a finding from
/// both limits on.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Duplicates {
    /// The fewest tokens of a copy.
    pub min_tokens: usize,
    /// The fewest lines of a copy.
    pub min_lines: u32,
    /// Globs of files the check does not compare, such as generated code with no marker.
    pub skip: Vec<String>,
}

impl Default for Duplicates {
    fn default() -> Self {
        Self {
            min_tokens: 60,
            min_lines: 5,
            skip: Vec::new(),
        }
    }
}

/// `[git]`: the hooks folder of an earlier version, which generated git hooks.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Git {
    /// The tracked folder `core.hooksPath` must not name; `doctor` warns when it does.
    pub hooks_path: String,
}

impl Default for Git {
    fn default() -> Self {
        Self {
            hooks_path: ".githooks".to_owned(),
        }
    }
}

/// `[harness]`: the harness crate inside the project, for the CI merge-base build. The first
/// project builds
/// its `xtask` member; a project that installs the `harness` binary has no such crate.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct HarnessCrate {
    /// The package name.
    #[serde(rename = "crate")]
    pub crate_name: String,
    /// The crate folder, relative to the root.
    pub crate_dir: String,
    /// The git URL of the template repo whose runner a project with no harness crate installs,
    /// at the tag `v<[project] runner_version>` (S13). Empty: CI cannot install a pinned
    /// runner, so its install step fails with the fix.
    pub template_repo: String,
    /// The binary the merge-base build runs. Empty (the default): the package name, as
    /// the first project's `xtask` has it. The template repo builds the package `harness-runner`,
    /// whose
    /// binary is `harness`.
    pub binary: String,
    /// The commit of `template_repo` that CI installs the runner from (40 or 64 hex digits).
    /// Set, it wins over the tag `v<[project] runner_version>`, which the template repo can
    /// move; empty, CI installs the tag.
    pub runner_rev: String,
}

impl Default for HarnessCrate {
    fn default() -> Self {
        Self {
            crate_name: "xtask".to_owned(),
            crate_dir: "xtask".to_owned(),
            template_repo: String::new(),
            binary: String::new(),
            runner_rev: String::new(),
        }
    }
}

impl HarnessCrate {
    /// The binary the merge-base build runs: [`HarnessCrate::binary`], else the package name.
    #[must_use]
    pub fn binary_name(&self) -> &str {
        let binary = self.binary.trim();
        if binary.is_empty() {
            &self.crate_name
        } else {
            binary
        }
    }

    /// The folder of the crate, with no slash at either end; empty when the project
    /// installs the runner.
    #[must_use]
    pub fn dir(&self) -> &str {
        self.crate_dir.trim_matches('/')
    }
}

/// `[doctor]`: the toolchain probes.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Doctor {
    /// Each probe is an argv whose first line of output `doctor` prints.
    pub probes: Vec<Vec<String>>,
}

impl Default for Doctor {
    fn default() -> Self {
        Self {
            probes: vec![strings(&["rustc", "--version"])],
        }
    }
}

/// The package provider (design D-5, xtask report 7b item 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Packages {
    /// `cargo metadata` members.
    Cargo,
    /// The `[[unit]]` rows.
    Globs,
    /// No packages: `changed-units` steps always skip, `{packages}` renders nothing.
    None,
}

/// `[repo]`: the package provider and the step environment.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Repo {
    /// The package provider. `None` picks `globs` in a monorepo with `[[unit]]` rows, else
    /// `cargo` when the root holds a `Cargo.toml`, else `none`.
    pub packages: Option<Packages>,
    /// How `{packages}` renders one package; `{name}` and `{path}` expand. `None` gives
    /// `["-p", "{name}"]` for cargo and `["{path}"]` otherwise.
    pub package_arg: Option<Vec<String>>,
    /// The time that one run gets, in seconds. `None` gives one hour.
    pub run_limit_s: Option<u32>,
    /// Variables a step keeps from the parent environment, on top of the built-in list.
    pub env_passthrough: Vec<String>,
    /// In a monorepo, run a `{packages}` step once with every changed unit, as other layouts
    /// do, instead of once per unit. One cargo command then builds the shared dependencies
    /// once (**Proposed**, R-332). False (the default) keeps one row per unit.
    pub one_run_per_step: bool,
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

impl Project {
    /// The packs of `[project]` and of every unit, sorted, each once. They decide which pack
    /// rules of the policy apply.
    #[must_use]
    pub fn all_packs(&self) -> Vec<String> {
        let mut packs = self.project.packs.clone();
        for unit in &self.units {
            packs.extend(unit.packs.iter().cloned());
        }
        packs.sort();
        packs.dedup();
        packs
    }

    /// `[workspace] default_branch`, else `main`.
    #[must_use]
    pub fn default_branch(&self) -> &str {
        self.workspace.default_branch.as_deref().unwrap_or("main")
    }

    /// Reads `harness/project.toml` under `root`. A missing file gives the defaults.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Config`] when the file exists and is unreadable or invalid, and
    /// when [`crate::vcs::check_root`] refuses the root: `[workspace] vcs = "none"` at a root
    /// that holds `.git` (the key is read from the head copy, so honouring it in a git checkout
    /// would let a branch turn every history check, `protected-diff` among them, into `SKIP`),
    /// or a root inside another checkout that tracks it (ruling R-32).
    pub fn load(root: &Path) -> Result<Self, HarnessError> {
        Ok(Self::load_present(root)?.map_or_default(|(project, _)| project))
    }

    /// Validate a project file and return the VCS that the root check found.
    /// A caller that also accepts a gates file alone must check that root separately.
    pub(crate) fn load_present(root: &Path) -> Result<Option<(Self, Vcs)>, HarnessError> {
        let path = root.join(FILE);
        if !path.is_file() {
            return Ok(None);
        }
        let project = Self::parse(&crate::config::read(&path)?, &path)?;
        project.check_inside(&path)?;
        let vcs = crate::vcs::check_root(root, project.workspace.vcs)?;
        Ok(Some((project, vcs)))
    }

    /// Stops when a path or name that the harness reads or writes by leaves the project. Only the
    /// checked-out file counts: an older value at the merge base must not stop the branch that
    /// repairs it.
    pub(super) fn check_inside(&self, path: &Path) -> Result<(), HarnessError> {
        let agents = &self.agents;
        let inside =
            |value: &&String| crate::scaffold::lock::is_inside(value.trim_start_matches("./"));
        let unit = self.units.iter().map(|unit| &unit.name);
        let unit = unit
            .filter(|name| !crate::own_paths::stays_below(name))
            .map(|name| ("[[unit]] name", name));
        let bad = self
            .paths
            .scratch
            .iter()
            .map(|scratch| ("[paths] scratch", scratch))
            .chain([
                ("[agents] root_map", &agents.root_map),
                ("[agents] claude_file", &agents.claude_file),
            ])
            .filter(|(_, value)| !inside(value))
            .chain(unit)
            .next();
        let Some((key, value)) = bad else {
            return self.check_workflow(path);
        };
        Err(HarnessError::Config {
            path: path.to_path_buf(),
            line: None,
            message: format!("`{key}` is `{value}`; use a relative path in the project"),
        })
    }

    /// The file as it is, else without the settings that nothing reads any more.
    fn read_older(text: &str, path: &Path) -> Result<Self, HarnessError> {
        crate::config::parse_toml(text, path).or_else(|error| {
            let mut file: toml::Table = crate::config::parse_toml(text, path)?;
            if unused::take(&mut file).is_empty() {
                return Err(error);
            }
            file.try_into()
                .map_err(|fault: toml::de::Error| HarnessError::Config {
                    path: path.to_path_buf(),
                    line: None,
                    // The table has no lines. The text names the key: "... in `quality.max_lines`".
                    message: fault.to_string().trim().replace('\n', " "),
                })
        })
    }

    /// Parses the text of a project file.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Config`] for a TOML fault, an unknown key or a bad value.
    pub fn parse(text: &str, path: &Path) -> Result<Self, HarnessError> {
        let mut project = Self::read_older(text, path)?;
        let max = super::gates::MAX_RUN_LIMIT_S;
        if !(1..=max).contains(&project.run_limit_s()) {
            return Err(HarnessError::Config {
                path: path.to_path_buf(),
                line: None,
                message: format!("repo.run_limit_s must be 1 to {max} seconds"),
            });
        }
        // Fewer tokens than this match in all code, so the check would list the whole project.
        if project.duplicates.min_tokens < 20 {
            return Err(HarnessError::Config {
                path: path.to_path_buf(),
                line: None,
                message: "duplicates.min_tokens must be at least 20".to_owned(),
            });
        }
        if let Err(message) = project
            .ci
            .check_jobs(&project.forge.required_job)
            .and_then(|()| project.ci.check_text())
        {
            return Err(HarnessError::Config {
                path: path.to_path_buf(),
                line: None,
                message,
            });
        }
        if let Some(files) = project.agents.agent_files.clone() {
            project.docs.agent_files = files;
        }
        if let Some(version) = project.version
            && version != 1
        {
            return Err(HarnessError::Config {
                path: path.to_path_buf(),
                line: None,
                message: "`version` must be 1".to_owned(),
            });
        }
        Ok(project)
    }

    /// Checks each value that `sync` writes into the workflow and that no other check covers, so
    /// that none can add a line to it. `Ci::check_text` covers the setup lines, and `sync` itself
    /// the pins of the runner, the cache keys and `template_repo`.
    pub(super) fn check_workflow(&self, path: &Path) -> Result<(), HarnessError> {
        let (ci, forge) = (&self.ci, &self.forge);
        let is_line = |value: &str| !value.chars().any(pins::breaks_line);
        let is_job = |value: &str| {
            let is_plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
            value.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                && value.chars().all(is_plain)
        };
        let is_branch = |value: &str| {
            let ends = |c: char| c.is_whitespace() || "[]{},:&*!|>'\"%`\\".contains(c);
            is_line(value) && !value.chars().any(ends)
        };
        let toolchain = "a version such as `1.100.0`, or `stable`, `beta` or `nightly`, also with a \
                         day, such as `nightly-2026-12-01`";
        let mut values = vec![
            (
                "[ci] rust_toolchain",
                &ci.rust_toolchain,
                pins::is_toolchain(&ci.rust_toolchain),
                toolchain,
            ),
            (
                "[ci] install_harness",
                &ci.install_harness,
                is_line(&ci.install_harness),
                "one line",
            ),
            (
                "[project] runner",
                &self.project.runner,
                is_line(&self.project.runner),
                "one line",
            ),
            (
                "[forge] required_job",
                &forge.required_job,
                is_job(&forge.required_job),
                "letters, digits and `-_`, with a letter first",
            ),
        ];
        let labels = forge.ci_runner.iter();
        values.extend(labels.map(|label| {
            let key = "[forge] ci_runner";
            (key, label, is_line(label), "one line per label")
        }));
        if let Some(branch) = &self.workspace.default_branch {
            let key = "[workspace] default_branch";
            values.push((
                key,
                branch,
                is_branch(branch),
                "a branch name without spaces and brackets",
            ));
        }
        let Some((key, value, _, allowed)) = values.into_iter().find(|(_, _, good, _)| !good)
        else {
            return Ok(());
        };
        Err(HarnessError::Config {
            path: path.to_path_buf(),
            line: None,
            message: format!(
                "`{key}` value {value:?} could change the workflow text\nhelp: use only {allowed}"
            ),
        })
    }

    /// The copy whose trust-bearing keys judge a change: the merge base's file when there is a
    /// merge base, so a branch cannot loosen the policy that grades it; the defaults when the
    /// merge base has no file; `head` when there is no merge base.
    ///
    /// # Errors
    ///
    /// Returns the git error, and [`HarnessError::Config`] when the merge-base copy is invalid.
    pub fn load_trusted(
        root: &Path,
        merge_base: Option<&str>,
        head: &Self,
    ) -> Result<Self, HarnessError> {
        let Some(base) = merge_base else {
            return Ok(head.clone());
        };
        match crate::git::show(root, base, FILE)? {
            Some(text) => Self::parse(&text, &PathBuf::from(format!("{base}:{FILE}"))),
            None => Ok(Self::default()),
        }
    }

    /// The time that one run gets. A change can set it for itself: it judges nothing.
    #[must_use]
    pub fn run_limit_s(&self) -> u32 {
        self.repo.run_limit_s.unwrap_or(super::gates::RUN_LIMIT_S)
    }

    /// The scratch folder under `root`, as [`Paths::scratch`] says.
    #[must_use]
    pub fn scratch(&self, root: &Path) -> PathBuf {
        match &self.paths.scratch {
            Some(folder) => root.join(folder),
            None => default_scratch(root),
        }
    }

    /// The package provider, as [`Repo::packages`] says.
    #[must_use]
    pub fn packages(&self, root: &Path) -> Packages {
        self.repo.packages.unwrap_or_else(|| {
            if self.workspace.layout == Layout::Monorepo && !self.units.is_empty() {
                Packages::Globs
            } else if root.join("Cargo.toml").is_file() {
                Packages::Cargo
            } else {
                Packages::None
            }
        })
    }

    /// The argv of one package in `{packages}`, as [`Repo::package_arg`] says.
    #[must_use]
    pub fn package_arg(&self, root: &Path) -> Vec<String> {
        self.repo.package_arg.clone().unwrap_or_else(|| {
            if self.packages(root) == Packages::Cargo {
                strings(&["-p", "{name}"])
            } else {
                strings(&["{path}"])
            }
        })
    }
}

/// The scratch folder with no `[paths] scratch`: `target` in a cargo workspace, else
/// `.harness/out`.
#[must_use]
pub fn default_scratch(root: &Path) -> PathBuf {
    if root.join("Cargo.toml").is_file() {
        root.join("target")
    } else {
        root.join(".harness").join("out")
    }
}

/// The scratch folder of the checkout at `root`. With no `harness/project.toml` it is
/// `target`, as the first project's xtask had it. A project file that cannot be read gives the
/// default;
/// `verify` loads the file strictly first, so its fault is reported there.
#[must_use]
pub fn scratch_of(root: &Path) -> PathBuf {
    if !root.join(FILE).is_file() {
        return root.join("target");
    }
    Project::load(root).map_or_else(|_| default_scratch(root), |project| project.scratch(root))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    #[test]
    fn a_run_gets_one_hour_or_what_the_project_sets() {
        let path = Path::new(FILE);
        let limit = |text: &str| Project::parse(text, path).map(|project| project.run_limit_s());
        assert_eq!(limit("").unwrap(), 3600);
        assert_eq!(limit("[repo]\nrun_limit_s = 7200\n").unwrap(), 7200);
        // The tight limit of older versions counts no more.
        assert_eq!(limit("[repo]\nfast_deadline_s = 480\n").unwrap(), 3600);
        for bound in [0, 21_601] {
            let err = limit(&format!("[repo]\nrun_limit_s = {bound}\n")).unwrap_err();
            assert!(err.to_string().contains("run_limit_s"), "{err}");
        }
    }

    /// R-333 lets a branch's `[ci] setup`, `gh_version`, `rust_components` and `schedule`
    /// render the workflow, and `sync` writes them into it as plain text. A value that could
    /// add a line or close a quote there, and so add a key, a step or a trigger, is refused.
    #[test]
    fn a_ci_value_that_could_change_the_workflow_text_is_refused() {
        let path = Path::new(FILE);
        for bad in [
            "setup = [\"true\\n    container: evil/image\"]",
            "setup = [\"true\\r      - uses: evil/act@v1\"]",
            "setup = [\"true\\u0085      - uses: evil/act@v1\"]",
            "setup = [\"true\\u2028      - uses: evil/act@v1\"]",
            "setup = [\"true\\u0009x\"]",
            "gh_version = \"2.0\\\"\\n  push:\"",
            "rust_components = [\"clippy\\n      - uses: evil/act@v1\"]",
            "schedule = [\"17 3 * * *\\\"\\n  push:\\n    branches: ['**']\"]",
            "schedule = [\"17 3 * * * #\"]",
        ] {
            let text = format!("[ci]\n{bad}\n");
            match Project::parse(&text, path) {
                Err(HarnessError::Config { message, .. }) => {
                    assert!(message.contains("[ci]"), "{bad}: {message}");
                }
                other => panic!("{bad}: {other:?}"),
            }
        }
        let good = "[ci]\nsetup = [\"cargo clippy --workspace -- -D warnings # lint\"]\n\
                    gh_version = \"2.63.2\"\nrust_components = [\"clippy\", \"rustfmt\", \"llvm-tools-preview\"]\n\
                    schedule = [\"17 3 * * 1-5\", \"0 */6 * * MON\"]\n";
        Project::parse(good, path).unwrap();
    }

    /// `sync` writes `setup_fast` and `setup_full` lines into the workflow as `setup` lines
    /// are, so the same characters that a YAML reader folds or refuses are refused there, and
    /// the message names the key that holds them.
    #[test]
    fn a_tier_setup_line_that_could_change_the_workflow_text_is_refused() {
        let path = Path::new(FILE);
        for (key, bad) in [
            // The reported forms: a NEL and a line separator.
            ("setup_fast", "true\\u0085      - uses: evil/act@v1"),
            ("setup_full", "true\\u2028      - uses: evil/act@v1"),
            // Written another way: DEL, a C1 control, a paragraph separator, a raw newline.
            ("setup_fast", "true\\u007f"),
            ("setup_full", "true\\u009b"),
            ("setup_fast", "true\\u2029x"),
            ("setup_full", "true\\n    container: evil/image"),
        ] {
            let text = format!("[ci]\n{key} = [\"echo ok\", \"{bad}\"]\n");
            match Project::parse(&text, path) {
                Err(HarnessError::Config { message, .. }) => {
                    assert!(
                        message.contains(&format!("`[ci] {key}`")),
                        "{bad}: {message}"
                    );
                }
                other => panic!("{key} {bad}: {other:?}"),
            }
        }
        let good = "[ci]\nsetup_fast = [\"cargo test --no-run # warm: build\"]\n\
                    setup_full = [\"echo 'full: only'\"]\n";
        Project::parse(good, path).unwrap();
    }

    #[test]
    fn missing_file_uses_the_public_identity() {
        let fixture = Fixture::new("project_missing_file");
        let project = Project::load(fixture.root()).unwrap();
        assert_eq!(project, Project::default());
        assert_eq!(project.project.name, "example");
        assert_eq!(project.commits.max_header, 72);
        assert_eq!(project.agents.max_lines, 0);
        assert_eq!(project.scope.harness_packages, ["xtask"]);
    }

    /// A project keeps its own `project.toml`, so an older one with a setting that nothing reads
    /// loads. Its other faults still stop it.
    #[test]
    fn an_older_file_with_unused_settings_loads() {
        let fixture = Fixture::new("project_unused_settings");
        let old = "[hooks]\nlint_limit_s = 60\ntest_commands = [\"cargo test\"]\n\
             [[hooks.format]]\nglob = \"**/*.rs\"\nprogram = \"rustfmt\"\n\
             [paths]\nkeep_runs = 5\n[docs]\nplans = \"plans\"\n";
        fixture.write(FILE, old);
        assert_eq!(Project::load(fixture.root()).unwrap(), Project::default());
        let names = ["hooks", "paths.keep_runs", "docs.plans"];
        assert_eq!(unused::of(fixture.root()), names);
        fixture.write(FILE, &format!("{old}plan = 1\n"));
        let error = Project::load(fixture.root()).unwrap_err();
        assert!(error.to_string().contains("`plan`"), "{error}");
        fixture.write(FILE, &format!("{old}[agents]\nmax_lines = \"100\"\n"));
        let wrong = Project::load(fixture.root()).unwrap_err();
        assert!(wrong.to_string().contains("agents.max_lines"), "{wrong}");
    }

    #[test]
    fn no_vcs_setting_is_refused_in_a_git_checkout() {
        let fixture = Fixture::new("project_no_vcs_in_git");
        fixture.write(FILE, "[workspace]\nvcs = \"none\"\n");
        assert_eq!(
            Project::load(fixture.root()).unwrap().workspace.vcs,
            Some(Vcs::None)
        );
        fixture.git_init();
        let error = Project::load(fixture.root()).unwrap_err();
        assert!(error.to_string().contains("in a git checkout"), "{error}");
    }

    #[test]
    fn explicit_identity_overrides_the_defaults() {
        let text = include_str!("../../tests/data/project.roundtrip.toml");
        let mut project = Project::parse(text, Path::new(FILE)).unwrap();
        assert_eq!(project.version, Some(1));
        assert_eq!(project.project.runner, "cargo xtask");
        project.version = None;
        let mut expected = Project::default();
        let source: toml::Value = toml::from_str(text).unwrap();
        expected.project.name = source["project"]["name"].as_str().unwrap().to_owned();
        expected.project.runner = "cargo xtask".to_owned();
        // A file that sets the limits and the sections of the map keeps them.
        expected.agents.max_lines = 100;
        expected.agents.max_safety_lines = 20;
        expected.agents.max_nested_lines = 40;
        expected.agents.sections = project.agents.sections.clone();
        assert_eq!(expected.agents.sections.len(), 6);
        // R-352: a file that pins `link_scope` keeps its own list, the pre-R-352 default.
        expected.docs.link_scope = strings(&[
            "docs/standards/**/*.md",
            "docs/runbooks/**/*.md",
            "docs/product/**/*.md",
            "docs/architecture/**/*.md",
            "docs/superpowers/**/*.md",
        ]);
        assert_eq!(project, expected);
    }

    #[test]
    fn template_file_parses() {
        let text = include_str!("../../../template/harness/project.toml");
        let project = Project::parse(text, Path::new(FILE)).unwrap();
        assert_eq!(project.project.runner, "harness");
        assert_eq!(project.project.name, Identity::default().name);
        assert_eq!(project.workspace.default_branch.as_deref(), Some("main"));
        assert_eq!(project.owner.login, "owner-login");
        assert_eq!(project.docs.agent_files[0], "**/AGENTS.md");
    }

    /// The reference of the guide gives every key, each with its built-in default.
    #[test]
    fn the_guide_lists_every_key_with_its_default() {
        let guide = include_str!("../../../docs/guide/project-settings.md");
        let block = guide.split("```toml\n").nth(1).unwrap();
        let block = block.split("```").next().unwrap();
        let default = Project::default();
        assert_eq!(Project::parse(block, Path::new(FILE)).unwrap(), default);
        for line in format!("{default:#?}").lines() {
            if let Some((field, _)) = line.trim().split_once(": ") {
                let key = match field {
                    "units" => "unit",
                    "crate_name" => "crate",
                    same => same,
                };
                let listed = [format!("{key} = "), format!("{key}]")];
                assert!(listed.iter().any(|text| guide.contains(text)), "{key}");
            }
        }
    }

    /// No trailer is required unless the project lists paths, as this repository does.
    #[test]
    fn harness_change_is_off_by_default() {
        let empty = Project::parse("[commits]\nmax_header = 72\n", Path::new(FILE)).unwrap();
        assert_eq!(empty.commits.harness_change_globs, Vec::<String>::new());
        let own = include_str!("../../../harness/project.toml");
        let own = Project::parse(own, Path::new(FILE)).unwrap();
        let runner = "runner/**".to_owned();
        assert!(own.commits.harness_change_globs.contains(&runner));
    }

    /// R-352: the built-in `link_scope` equals the list a new project gets, and both hold the
    /// flat files of `docs/`.
    #[test]
    fn link_scope_default_is_the_template_list() {
        let text = include_str!("../../../template/harness/project.toml");
        let project = Project::parse(text, Path::new(FILE)).unwrap();
        assert_eq!(project.docs.link_scope, Docs::default().link_scope);
        assert!(project.docs.link_scope.contains(&"docs/*.md".to_owned()));
    }

    #[test]
    fn the_scratch_folder_is_in_the_project() {
        let fixture = Fixture::new("project_scratch_folder");
        for (folder, good) in [
            (".harness/out", true),
            ("./out", true),
            ("/outside", false),
            ("../x", false),
            ("./../x", false),
            ("./", false),
        ] {
            fixture.write(FILE, &format!("[paths]\nscratch = \"{folder}\"\n"));
            assert_eq!(Project::load(fixture.root()).is_ok(), good, "{folder}");
        }
    }

    /// A unit name is a part of record and log names, and the harness reads the agent maps.
    #[test]
    fn names_and_agent_maps_stay_in_the_project() {
        let fixture = Fixture::new("project_names_inside");
        for (text, good) in [
            ("[[unit]]\nname = \"@acme/web\"\npath = \"web\"\n", true),
            ("[[unit]]\nname = \"core::api\"\npath = \"web\"\n", true),
            ("[[unit]]\nname = \"x/../../new\"\npath = \"web\"\n", false),
            ("[[unit]]\nname = \"/new\"\npath = \"web\"\n", false),
            ("[agents]\nroot_map = \"docs/map.md\"\n", true),
            ("[agents]\nroot_map = \"../map.md\"\n", false),
            ("[agents]\nclaude_file = \"/map.md\"\n", false),
        ] {
            fixture.write(FILE, text);
            assert_eq!(Project::load(fixture.root()).is_ok(), good, "{text}");
        }
    }

    /// A line break in a value that `sync` writes into the workflow would add a step to it.
    #[test]
    fn no_value_can_add_a_line_to_the_workflow() {
        let fixture = Fixture::new("project_workflow_values");
        for (table, key, good) in [
            ("ci", "rust_toolchain", "1.100.0"),
            ("ci", "rust_toolchain", "nightly-2026-12-01"),
            ("ci", "install_harness", "make install # own"),
            ("project", "runner", "cargo xtask"),
            ("forge", "required_job", "all_checks-1"),
            ("forge", "ci_runner", "${{ vars.RUNNER }}"),
            ("workspace", "default_branch", "release/1.x"),
        ] {
            let load = |value: &str| {
                let value = toml::Value::from(value);
                let value = if key == "ci_runner" {
                    format!("[{value}]")
                } else {
                    value.to_string()
                };
                fixture.write(FILE, &format!("[{table}]\n{key} = {value}\n"));
                Project::load(fixture.root())
            };
            assert!(load(good).is_ok(), "{key}");
            for end in ["\"\n      - run: evil\n", "\u{2028}x", "\r- run: evil"] {
                let error = load(&format!("{good}{end}")).unwrap_err().to_string();
                assert!(error.contains(key), "{error}");
            }
        }
    }

    #[test]
    fn partial_file_keeps_the_other_defaults() {
        let text = "[commits]\nmax_header = 50\n[workspace]\nvcs = \"none\"\nlayout = \"folder\"\n";
        let project = Project::parse(text, Path::new(FILE)).unwrap();
        assert_eq!(project.commits.max_header, 50);
        assert_eq!(project.commits.types, Commits::default().types);
        assert_eq!(project.workspace.vcs, Some(Vcs::None));
        assert_eq!(project.workspace.layout, Layout::Folder);
    }

    #[test]
    fn unknown_key_is_a_config_error() {
        let error = Project::parse("[commits]\nmax_headr = 50\n", Path::new(FILE)).unwrap_err();
        assert!(
            matches!(error, HarnessError::Config { line: Some(2), .. }),
            "{error:?}"
        );
    }

    #[test]
    fn scratch_and_provider_follow_cargo() {
        let fixture = Fixture::new("project_scratch_cargo");
        let project = Project::default();
        assert_eq!(
            project.scratch(fixture.root()),
            fixture.root().join(".harness/out")
        );
        assert_eq!(project.packages(fixture.root()), Packages::None);
        assert_eq!(project.package_arg(fixture.root()), ["{path}"]);
        fixture.write("Cargo.toml", "[workspace]\n");
        assert_eq!(
            project.scratch(fixture.root()),
            fixture.root().join("target")
        );
        assert_eq!(project.packages(fixture.root()), Packages::Cargo);
        assert_eq!(project.package_arg(fixture.root()), ["-p", "{name}"]);
    }
}
